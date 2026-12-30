//! Lets the engine rest: while nobody looks and the computer is calm, every
//! other sample is left out. A sample makes Windows walk every thread of
//! every process, which is most of what the service costs.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use wtm_policy::Config;
use wtm_sys::process::StartProbe;
use wtm_sys::system::{self, CpuTimes};

/// The pace that may be halved. Any other is one the user chose.
const DEFAULT_INTERVAL_MS: u64 = 1000;
/// CPU load, in percent, from which every sample is taken: below where the
/// governor and the rescue begin to count. It is measured every second.
const BUSY_CPU: f32 = 85.0;
/// Physical memory in use, in percent, from which every sample is taken.
const BUSY_MEMORY: u32 = 80;
/// Clients asking for the process list at least this often show it live. A
/// window in the tray asks every five seconds or less often.
const LIVE_VIEW: Duration = Duration::from_millis(2500);

/// When clients asked for the process list.
#[derive(Debug, Default)]
pub struct Viewers(Mutex<Option<(Instant, Option<Duration>)>>);

impl Viewers {
    pub fn asked(&self, now: Instant) {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // IPC workers can acquire the lock out of timestamp order. Keep
        // the latest request and its gap to the second latest.
        *last = Some(match *last {
            None => (now, None),
            Some((at, _)) if now >= at => (now, Some(now - at)),
            Some((at, gap)) => (at, Some(gap.map_or(at - now, |d| d.min(at - now)))),
        });
    }

    /// Whether a client keeps asking.
    fn live(&self, now: Instant) -> bool {
        let last = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        last.is_some_and(|(at, since)| {
            now.saturating_duration_since(at) < LIVE_VIEW && since.is_some_and(|s| s < LIVE_VIEW)
        })
    }
}

/// What decides whether a sample may be left out.
#[derive(Debug, Clone, Copy)]
struct Moment {
    viewed: bool,
    /// None until it was measured twice.
    cpu: Option<f32>,
    memory: Option<u32>,
}

impl Moment {
    fn calm(self) -> bool {
        !self.viewed
            && self.cpu.is_some_and(|c| c < BUSY_CPU)
            && self.memory.is_some_and(|m| m < BUSY_MEMORY)
    }
}

/// Whether the settings allow resting at all.
fn allowed(config: &Config) -> bool {
    config.sample_interval_ms == DEFAULT_INTERVAL_MS && config.kill.is_empty()
}

/// Whether something acts on a new process called `name`. Rules without a
/// condition have a watcher of their own. What a limited app starts is in its
/// job from the start.
fn acts_on_start_of(config: &Config, name: &str) -> bool {
    // These match by path or command line too.
    !(config.pins.is_empty()
        && config.separate.is_empty()
        && config.reserve_cores.is_empty()
        && config.while_running.is_empty())
        || config.rules.iter().any(|r| r.when.is_some())
        || config
            .limits
            .iter()
            .any(|l| wtm_policy::glob_match(&l.name, name))
}

#[derive(Debug, Default)]
pub struct Pace {
    rested: bool,
    cpu: Option<CpuTimes>,
    starts: StartProbe,
}

impl Pace {
    /// Whether the sample due now may be left out; never two in a row.
    /// `holding` is set while a rescue is under way.
    pub fn rest(&mut self, config: &Config, viewers: &Viewers, holding: bool) -> bool {
        if holding || !allowed(config) {
            self.rested = false;
            self.cpu = None;
            return false;
        }
        let now = system::cpu_times().ok();
        let before = std::mem::replace(&mut self.cpu, now);
        let moment = Moment {
            viewed: viewers.live(Instant::now()),
            cpu: before
                .zip(now)
                .map(|(before, now)| system::cpu_percent(before, now)),
            memory: system::memory_status().ok().map(|m| m.load_percent),
        };
        self.decide(moment, |starts| {
            starts.started_where(|name| acts_on_start_of(config, name))
        })
    }

    fn decide(
        &mut self,
        moment: Moment,
        something_started: impl FnOnce(&mut StartProbe) -> bool,
    ) -> bool {
        self.rested = !self.rested && moment.calm() && !something_started(&mut self.starts);
        self.rested
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALM: Moment = Moment {
        viewed: false,
        cpu: Some(12.0),
        memory: Some(40),
    };

    #[test]
    fn leaves_out_every_other_sample_while_calm() {
        let mut pace = Pace::default();
        let rests: Vec<bool> = (0..5).map(|_| pace.decide(CALM, |_| false)).collect();
        assert_eq!(rests, [true, false, true, false, true]);
    }

    #[test]
    fn takes_every_sample_when_it_matters() {
        for busy in [
            Moment {
                viewed: true,
                ..CALM
            },
            Moment {
                cpu: Some(BUSY_CPU),
                ..CALM
            },
            Moment { cpu: None, ..CALM },
            Moment {
                cpu: Some(f32::NAN),
                ..CALM
            },
            Moment {
                memory: Some(BUSY_MEMORY),
                ..CALM
            },
            Moment {
                memory: None,
                ..CALM
            },
        ] {
            let mut pace = Pace::default();
            assert!(!pace.decide(busy, |_| false), "{busy:?}");
            assert!(pace.decide(CALM, |_| false), "calm again");
        }
        assert!(!Pace::default().decide(CALM, |_| true), "a new process");
    }

    #[test]
    fn a_client_counts_only_while_it_keeps_asking() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let viewers = Viewers::default();
        assert!(!viewers.live(t0));
        // A window in the tray reads the list now and then.
        for ms in [0, 5_000, 10_000] {
            viewers.asked(at(ms));
            assert!(!viewers.live(at(ms + 1)));
        }
        // An open one every second.
        viewers.asked(at(11_000));
        assert!(viewers.live(at(12_000)));
        assert!(!viewers.live(at(14_000)), "closed");
    }

    #[test]
    fn late_requests_keep_the_two_newest_view_times() {
        let viewers = Viewers::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        viewers.asked(at(1_000));
        viewers.asked(start);
        assert!(viewers.live(at(2_600)));
        viewers.asked(at(3_000));
        viewers.asked(start);
        assert!(viewers.live(at(4_000)));
        assert!(!viewers.live(at(5_500)));
    }

    #[test]
    fn settings_decide_what_may_be_left_out() {
        let config = |text: &str| Config::from_toml(text).unwrap();
        assert!(allowed(&config("")));
        assert!(!allowed(&config("sample_interval_ms = 500")));
        assert!(!allowed(&config("sample_interval_ms = 5000")));
        assert!(!allowed(&config("[[kill]]\nname = \"a.exe\"")));
        assert!(!acts_on_start_of(&config(""), "a.exe"));
        let limited = config("[[limit]]\nname = \"A*.exe\"\ncpu_cores = 1");
        assert!(acts_on_start_of(&limited, "abc.exe"));
        assert!(!acts_on_start_of(&limited, "b.exe"));
        let pinned = config("[[pin]]\nname = \"a\"\nmatch = { name = \"a.exe\" }\ncores = \"0\"");
        assert!(acts_on_start_of(&pinned, "b.exe"), "may match by path");
        // Measured through the real calls: never without a load, never while
        // a rescue holds.
        let mut pace = Pace::default();
        assert!(!pace.rest(&config(""), &Viewers::default(), false));
        assert!(!pace.rest(&config(""), &Viewers::default(), true));
    }

    /// How often this PC would let the engine rest. Run with
    /// `cargo test -p wtm-service --release rests_here -- --ignored --nocapture`;
    /// `WTM_LIMITS` holds the limited names, separated by `;`.
    #[test]
    #[ignore = "timing"]
    fn rests_here() {
        const TICKS: u32 = 60;
        let mut starts = StartProbe::default();
        let mut before = system::cpu_times().unwrap();
        // Rests without and with limits, busy CPU, busy memory, a start.
        let (mut plain, mut limits) = (Pace::default(), Pace::default());
        let mut counts = [0; 5];
        let mut load = 0.0;
        let names = std::env::var("WTM_LIMITS").unwrap_or_default();
        let limited = |n: &str| names.split(';').any(|l| wtm_policy::glob_match(l, n));
        starts.started();
        for _ in 0..TICKS {
            std::thread::sleep(Duration::from_secs(1));
            let now = system::cpu_times().unwrap();
            let moment = Moment {
                viewed: false,
                cpu: Some(system::cpu_percent(before, now)),
                memory: Some(system::memory_status().unwrap().load_percent),
            };
            before = now;
            let started = starts.started_where(limited);
            load += moment.cpu.unwrap();
            for (count, hit) in counts.iter_mut().zip([
                plain.decide(moment, |_| false),
                limits.decide(moment, |_| started),
                moment.cpu.unwrap() >= BUSY_CPU,
                moment.memory.unwrap() >= BUSY_MEMORY,
                started,
            ]) {
                *count += u32::from(hit);
            }
        }
        println!(
            "of {TICKS} samples left out: {} without limits, {} with; seconds with a busy CPU \
             {}, busy memory {}, a limited program starting {}; average load {:.0} %",
            counts[0],
            counts[1],
            counts[2],
            counts[3],
            counts[4],
            load / TICKS as f32
        );
    }
}
