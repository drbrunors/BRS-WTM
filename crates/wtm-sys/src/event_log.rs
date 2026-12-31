//! Application event log entries for the BRSWTM service.

use windows::Win32::System::EventLog::{
    DeregisterEventSource, EVENTLOG_ERROR_TYPE, EVENTLOG_WARNING_TYPE, RegisterEventSourceW,
    ReportEventW,
};
use windows::core::PCWSTR;

const SOURCE: &str = "BRSWTM";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn report(kind: windows::Win32::System::EventLog::REPORT_EVENT_TYPE, message: &str) {
    let source = wide(SOURCE);
    let text = wide(message);
    // SAFETY: the source name is a NUL-terminated UTF-16 buffer that lives
    // for the call. A missing source still accepts the event.
    let Ok(handle) = (unsafe { RegisterEventSourceW(PCWSTR::null(), PCWSTR(source.as_ptr())) })
    else {
        return;
    };
    let strings = [PCWSTR(text.as_ptr())];
    // SAFETY: `handle` comes from RegisterEventSourceW; `strings` points at
    // a live NUL-terminated buffer.
    let _ = unsafe { ReportEventW(handle, kind, 0, 1, None, 0, Some(&strings), None) };
    // SAFETY: `handle` is the source opened above and is not used again.
    let _ = unsafe { DeregisterEventSource(handle) };
}

/// Records an error in the Application log.
pub fn error(message: &str) {
    report(EVENTLOG_ERROR_TYPE, message);
}

/// Records a warning in the Application log.
pub fn warn(message: &str) {
    report(EVENTLOG_WARNING_TYPE, message);
}
