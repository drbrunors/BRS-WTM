//! System-wide CPU and memory counters.

use std::time::{Duration, Instant};

use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfEntry2, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::{IfOperStatusUp, NET_LUID_LH};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetActiveProcessorCount, GetSystemTimes};

use crate::{Error, Result};

/// `SYSTEM_INFORMATION_CLASS::SystemProcessorPerformanceInformation`.
const PROCESSOR_PERFORMANCE: SYSTEM_INFORMATION_CLASS = SYSTEM_INFORMATION_CLASS(8);

/// `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessorPerformance {
    idle: i64,
    kernel: i64,
    user: i64,
    dpc: i64,
    interrupt: i64,
    interrupt_count: u32,
}

const ALL_PROCESSOR_GROUPS: u16 = 0xFFFF;

/// Cumulative system CPU times in 100 ns units. `kernel` includes `idle`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CpuTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
    /// Time in deferred procedure calls and interrupt service routines;
    /// zero from [`cpu_times`], which does not report them.
    pub dpc: u64,
    pub interrupt: u64,
    /// Interrupts serviced so far.
    pub interrupts: u64,
}

pub fn cpu_times() -> Result<CpuTimes> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: all three pointers reference live, writable FILETIMEs.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user))? };
    Ok(CpuTimes {
        idle: filetime_to_u64(idle),
        kernel: filetime_to_u64(kernel),
        user: filetime_to_u64(user),
        ..Default::default()
    })
}

/// The load between two readings, in percent.
pub fn cpu_percent(prev: CpuTimes, now: CpuTimes) -> f32 {
    let idle = now.idle.saturating_sub(prev.idle);
    // Kernel time includes idle time.
    let total = now
        .kernel
        .saturating_sub(prev.kernel)
        .saturating_add(now.user.saturating_sub(prev.user));
    if total == 0 {
        return 0.0;
    }
    ((total.saturating_sub(idle)) as f64 / total as f64 * 100.0) as f32
}

/// Cumulative times of each logical processor of the calling thread's
/// processor group (all of them on machines with up to 64).
pub fn per_cpu_times() -> Result<Vec<CpuTimes>> {
    // On the stack: called every sample, and a group has at most 64.
    let mut buf = [ProcessorPerformance::default(); 64];
    let mut len = 0u32;
    // SAFETY: `buf` is writable for its whole byte size; `len` receives the
    // number of bytes written.
    let status = unsafe {
        NtQuerySystemInformation(
            PROCESSOR_PERFORMANCE,
            buf.as_mut_ptr().cast(),
            size_of_val(&buf) as u32,
            &mut len,
        )
    };
    if status.is_err() {
        return Err(Error::Nt {
            call: "NtQuerySystemInformation",
            status: status.0 as u32,
        });
    }
    let n = (len as usize / size_of::<ProcessorPerformance>()).min(buf.len());
    Ok(buf[..n]
        .iter()
        .map(|p| CpuTimes {
            idle: p.idle as u64,
            kernel: p.kernel as u64,
            user: p.user as u64,
            dpc: p.dpc as u64,
            interrupt: p.interrupt as u64,
            interrupts: u64::from(p.interrupt_count),
        })
        .collect())
}

/// Bytes received and sent so far by the physical network adapters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetCounters {
    pub received: u64,
    pub sent: u64,
}

/// A physical network adapter that is up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetAdapter {
    pub luid: u64,
    /// The interface's name, such as "Wi-Fi" or "Ethernet".
    pub alias: String,
    /// The hardware, such as "Intel(R) Wi-Fi 6E AX211 160MHz".
    pub description: String,
    /// IANA interface type: 6 Ethernet, 71 Wi-Fi, 243 and 244 mobile.
    pub if_type: u32,
    /// Link speed in bits per second, of the faster direction.
    pub link_speed: u64,
    pub counters: NetCounters,
}

/// Most adapters reported; more are ignored.
const MAX_ADAPTERS: usize = 32;

fn wide_text(buf: &[u16]) -> String {
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Every physical adapter that is up, with its counters. Adapters come
/// and go (Wi-Fi reconnecting, a cable plugged back in, resume from
/// sleep) and keep their counts meanwhile, so traffic must be taken per
/// adapter (by LUID), never as the difference of two totals.
pub fn net_adapters() -> Result<Vec<NetAdapter>> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: GetIfTable2 allocates the table; it is freed below.
    unsafe { GetIfTable2(&mut table).ok()? };
    let mut adapters = Vec::new();
    // SAFETY: on success `table` points to NumEntries rows.
    unsafe {
        let rows =
            std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        adapters.extend(rows.iter().filter_map(adapter).take(MAX_ADAPTERS));
        FreeMibTable(table.cast());
    }
    Ok(adapters)
}

/// The adapter of one row; None when it is virtual (switches and filters
/// would count traffic twice) or not up.
fn adapter(row: &MIB_IF_ROW2) -> Option<NetAdapter> {
    let hardware = row.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
    // SAFETY: both members of the LUID union are plain integers.
    let luid = unsafe { row.InterfaceLuid.Value };
    (hardware && row.OperStatus == IfOperStatusUp).then(|| NetAdapter {
        luid,
        alias: wide_text(&row.Alias),
        description: wide_text(&row.Description),
        if_type: row.Type,
        link_speed: row.ReceiveLinkSpeed.max(row.TransmitLinkSpeed),
        counters: NetCounters {
            received: row.InOctets,
            sent: row.OutOctets,
        },
    })
}

/// One adapter read again; None when it is gone or down.
fn net_adapter(luid: u64) -> Option<NetAdapter> {
    let mut row = MIB_IF_ROW2 {
        InterfaceLuid: NET_LUID_LH { Value: luid },
        ..Default::default()
    };
    // SAFETY: `row` is valid and names the interface by its LUID.
    unsafe { GetIfEntry2(&mut row).ok().ok()? };
    adapter(&row)
}

/// How long [`NetReader`] may miss an adapter that has come up.
const ADAPTER_LIST_AGE: Duration = Duration::from_secs(5);

/// Reads [`net_adapters`] repeatedly for less. Windows lists dozens of
/// interfaces of which a few are up and physical, so between two lists only
/// those are read.
#[derive(Debug, Default)]
pub struct NetReader {
    listed: Option<Instant>,
    luids: Vec<u64>,
}

impl NetReader {
    pub fn read(&mut self) -> Result<Vec<NetAdapter>> {
        self.read_with(Instant::now(), net_adapters, net_adapter)
    }

    fn read_with(
        &mut self,
        now: Instant,
        list: impl FnOnce() -> Result<Vec<NetAdapter>>,
        one: impl FnMut(u64) -> Option<NetAdapter>,
    ) -> Result<Vec<NetAdapter>> {
        if self
            .listed
            .is_some_and(|at| now.saturating_duration_since(at) < ADAPTER_LIST_AGE)
            // One that went away: another may have taken its place.
            && let Some(adapters) = self.luids.iter().copied().map(one).collect()
        {
            return Ok(adapters);
        }
        self.listed = None;
        let adapters = list()?;
        self.luids = adapters.iter().map(|a| a.luid).collect();
        self.listed = Some(now);
        Ok(adapters)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MemoryStatus {
    pub load_percent: u32,
    pub total_phys: u64,
    pub avail_phys: u64,
    pub commit_limit: u64,
    pub commit_avail: u64,
}

pub fn memory_status() -> Result<MemoryStatus> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` is a valid MEMORYSTATUSEX with dwLength set.
    unsafe { GlobalMemoryStatusEx(&mut status)? };
    Ok(MemoryStatus {
        load_percent: status.dwMemoryLoad,
        total_phys: status.ullTotalPhys,
        avail_phys: status.ullAvailPhys,
        commit_limit: status.ullTotalPageFile,
        commit_avail: status.ullAvailPageFile,
    })
}

/// Logical processors across all processor groups.
pub fn logical_cpu_count() -> u32 {
    // SAFETY: no pointers involved.
    let n = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) };
    n.max(1)
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_text_stops_at_the_terminator() {
        let mut buf = [0u16; 8];
        for (slot, c) in buf.iter_mut().zip("Wi-Fi".encode_utf16()) {
            *slot = c;
        }
        assert_eq!(wide_text(&buf), "Wi-Fi");
        assert_eq!(wide_text(&[0x41, 0x42]), "AB", "no terminator");
    }

    #[test]
    fn adapters_are_listed_again_when_one_goes_or_the_list_is_old() {
        let a = |luid, received| NetAdapter {
            luid,
            counters: NetCounters { received, sent: 0 },
            ..Default::default()
        };
        let start = Instant::now();
        let mut reader = NetReader::default();
        let unread = |_| -> Option<NetAdapter> { panic!("nothing is known yet") };
        let first = reader.read_with(start, || Ok(vec![a(1, 10), a(2, 20)]), unread);
        assert_eq!(first.unwrap(), [a(1, 10), a(2, 20)]);
        // Only the known ones are read, in their order.
        let unlisted = || -> Result<Vec<NetAdapter>> { panic!("the list is new") };
        let soon = start + Duration::from_secs(1);
        let again = reader.read_with(soon, unlisted, |luid| Some(a(luid, luid * 100)));
        assert_eq!(again.unwrap(), [a(1, 100), a(2, 200)]);
        // One is gone: the list is read at once.
        let gone = reader.read_with(
            soon,
            || Ok(vec![a(3, 7)]),
            |luid| (luid != 2).then(|| a(luid, 0)),
        );
        assert_eq!(gone.unwrap(), [a(3, 7)]);
        // An old list is read again, a failed one is not kept.
        let later = soon + ADAPTER_LIST_AGE;
        let failed = || {
            Err(Error::Nt {
                call: "test",
                status: 1,
            })
        };
        assert!(reader.read_with(later, failed, |l| Some(a(l, 0))).is_err());
        let back = reader.read_with(later, || Ok(vec![a(4, 1)]), |l| Some(a(l, 0)));
        assert_eq!(back.unwrap(), [a(4, 1)]);
    }

    #[test]
    fn an_adapter_read_alone_is_the_listed_one() {
        for listed in net_adapters().unwrap() {
            // It may go down in between.
            if let Some(one) = net_adapter(listed.luid) {
                assert_eq!(
                    (one.luid, &one.alias, &one.description, one.if_type),
                    (
                        listed.luid,
                        &listed.alias,
                        &listed.description,
                        listed.if_type
                    )
                );
                assert!(one.counters.received >= listed.counters.received);
            }
        }
        assert_eq!(net_adapter(u64::MAX), None);
    }

    #[test]
    fn cpu_percent_math() {
        let a = CpuTimes {
            idle: 100,
            kernel: 200,
            user: 100,
            ..Default::default()
        };
        let b = CpuTimes {
            idle: 175,
            kernel: 300,
            user: 200,
            ..Default::default()
        };
        // total = 100 + 100, idle = 75 -> 62.5% busy
        assert_eq!(cpu_percent(a, b), 62.5);
        assert_eq!(cpu_percent(a, a), 0.0);
    }

    #[test]
    fn counters_are_sane() {
        let t = cpu_times().unwrap();
        assert!(t.kernel >= t.idle);
        let m = memory_status().unwrap();
        assert!(m.total_phys > 0 && m.avail_phys <= m.total_phys);
        assert!(logical_cpu_count() >= 1);
        let cores = per_cpu_times().unwrap();
        assert!(!cores.is_empty() && cores.len() as u32 <= logical_cpu_count());
        assert!(cores.iter().all(|c| c.kernel >= c.idle));
        let a = net_adapters().unwrap();
        let b = net_adapters().unwrap();
        assert!(b.len() <= MAX_ADAPTERS);
        for now in &b {
            assert!(!now.alias.is_empty(), "{now:?}");
            if let Some(before) = a.iter().find(|x| x.luid == now.luid) {
                let (x, y) = (before.counters, now.counters);
                assert!(y.received >= x.received && y.sent >= x.sent);
            }
        }
        assert!(cores.iter().all(|c| c.kernel >= c.dpc + c.interrupt));
    }
}
