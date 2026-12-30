//! Dedicated sensor worker. No hardware call runs on the governor or IPC
//! threads. Fan control was removed: this hub only reads sensors.

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};
use wtm_core::hardware::{HardwareReader, HardwareReport};

use crate::events::EventLog;
use wtm_ipc::EventLevel;

const SETTLE: u8 = 3;
const READ_AGAIN: Duration = Duration::from_millis(1500);

enum Message {
    Read,
    Stop(Sender<()>),
}

#[derive(Clone, Debug)]
struct Worker {
    sender: Sender<Message>,
    state: Arc<WorkerState>,
}

#[derive(Debug, Default)]
struct WorkerState {
    report: RwLock<HardwareReport>,
}

#[derive(Debug)]
pub struct HardwareHub {
    worker: Mutex<Option<Worker>>,
    last_request: Mutex<Instant>,
    events: OnceLock<EventLog>,
}

impl Default for HardwareHub {
    fn default() -> Self {
        Self {
            worker: Mutex::new(None),
            last_request: Mutex::new(Instant::now()),
            events: OnceLock::new(),
        }
    }
}

#[derive(Debug, Default)]
struct Track {
    settled: Option<bool>,
    pending: Option<(bool, u8)>,
}

impl Track {
    fn observe(&mut self, now: bool) -> Option<(Option<bool>, bool)> {
        if self.settled == Some(now) {
            self.pending = None;
            return None;
        }
        let count = match self.pending {
            Some((state, count)) if state == now => count + 1,
            _ => 1,
        };
        if count < SETTLE {
            self.pending = Some((now, count));
            return None;
        }
        self.pending = None;
        let before = self.settled.replace(now);
        Some((before, now))
    }
}

fn log(events: Option<&EventLog>, lines: Vec<(EventLevel, String)>) {
    if let Some(events) = events {
        for (level, message) in lines {
            events.push(level, None, message);
        }
    }
}

impl HardwareHub {
    pub fn dry_run(&self, _dry: bool) {}

    pub fn log_to(&self, events: EventLog) {
        let _ = self.events.set(events);
    }

    fn worker(&self) -> Worker {
        let mut current = self.worker.lock().unwrap_or_else(PoisonError::into_inner);
        current
            .get_or_insert_with(|| {
                let (tx, rx) = mpsc::channel();
                let worker = Worker {
                    sender: tx,
                    state: Arc::default(),
                };
                let state = worker.state.clone();
                let events = self.events.get().cloned();
                std::thread::spawn(move || {
                    let mut reader = HardwareReader::new(false);
                    let mut reading = Track::default();
                    loop {
                        match rx.recv_timeout(READ_AGAIN) {
                            Ok(Message::Read) | Err(mpsc::RecvTimeoutError::Timeout) => {
                                match reader.sample() {
                                    Ok(report) => {
                                        *state
                                            .report
                                            .write()
                                            .unwrap_or_else(PoisonError::into_inner) = report;
                                        if let Some((Some(false), true)) = reading.observe(true) {
                                            log(
                                                events.as_ref(),
                                                vec![(
                                                    EventLevel::Info,
                                                    "Sensors: readings resumed".into(),
                                                )],
                                            );
                                        }
                                    }
                                    Err(e) => {
                                        if let Some((_, false)) = reading.observe(false) {
                                            log(
                                                events.as_ref(),
                                                vec![(
                                                    EventLevel::Warn,
                                                    format!("Sensors: reading failed: {e}"),
                                                )],
                                            );
                                        }
                                    }
                                }
                            }
                            Ok(Message::Stop(reply)) => {
                                let _ = reply.send(());
                                break;
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                });
                worker
            })
            .clone()
    }

    fn requested(&self) {
        *self
            .last_request
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    pub fn snapshot(&self) -> HardwareReport {
        self.requested();
        let worker = self.worker();
        let _ = worker.sender.send(Message::Read);
        worker
            .state
            .report
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn stop_if_idle(&self, after: Duration) {
        let mut worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner);
        if worker.is_none() {
            return;
        }
        let last = *self
            .last_request
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if last.elapsed() < after {
            return;
        }
        if let Some(retiring) = worker.take() {
            let (reply, _) = mpsc::channel();
            let _ = retiring.sender.send(Message::Stop(reply));
        }
    }

    pub fn stop(&self) {
        if let Some(retiring) = self
            .worker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let (reply, rx) = mpsc::channel();
            let _ = retiring.sender.send(Message::Stop(reply));
            let _ = rx.recv_timeout(Duration::from_secs(5));
        }
    }
}

impl Drop for HardwareHub {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_starts_the_reader() {
        let hub = HardwareHub::default();
        let _ = hub.snapshot();
        hub.stop();
    }
}
