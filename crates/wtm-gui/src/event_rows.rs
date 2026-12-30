//! Every source's events in one list, oldest first: the service's log
//! (governor decisions, sensor and cooling changes), actions taken from this
//! window, and the window's container alerts. Shown in Events and as markers
//! on the Performance charts.

use std::borrow::Cow;
use std::hash::Hash;

use wtm_ipc::EventLevel;

use crate::backend::Data;

/// Who recorded an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// The BRS WTM service's event log.
    Service,
    /// An action taken from this window without the service.
    Window,
}

impl Source {
    pub const ALL: [Source; 2] = [Source::Service, Source::Window];

    pub fn label(self) -> &'static str {
        match self {
            Self::Service => crate::i18n::tr("Service"),
            Self::Window => crate::i18n::tr("This window"),
        }
    }

    /// Where the event was recorded, how exact its time is and how long it
    /// is kept.
    pub fn explanation(self) -> &'static str {
        match self {
            Self::Service => crate::i18n::tr(
                "Logged by the BRS WTM service at the time shown, and kept by the service while it runs.",
            ),
            Self::Window => crate::i18n::tr(
                "Done from this window without the service; kept only until the window closes.",
            ),
        }
    }
}

/// One event, whatever recorded it.
#[derive(Debug, Clone)]
pub struct Row<'a> {
    pub source: Source,
    /// Tells rows apart: the service's id, or a hash of a notice.
    pub key: (Source, u64, u64),
    pub unix_ms: u64,
    pub level: EventLevel,
    pub pid: Option<u32>,
    pub name: Option<&'a str>,
    /// As recorded: the service's English text, or a container notice
    /// already in the current language.
    raw: Cow<'a, str>,
}

impl Row<'_> {
    /// The message in the current language. Translated when asked, never
    /// for every row at once.
    pub fn text(&self) -> Cow<'_, str> {
        crate::i18n::message(&self.raw)
    }

    /// The message as recorded.
    pub fn raw(&self) -> &str {
        &self.raw
    }

    /// A sensor or fan cooling change logged by the service.
    pub fn about_sensors(&self) -> bool {
        self.source == Source::Service
            && (self.raw.starts_with("Sensors: ") || self.raw.starts_with("Cooling "))
    }
}

/// All events, oldest first; equal times keep the service's order.
pub fn rows(data: &Data) -> Vec<Row<'_>> {
    let mut rows: Vec<Row<'_>> = data
        .events
        .iter()
        .map(|e| {
            let source = if e.id == 0 {
                Source::Window
            } else {
                Source::Service
            };
            Row {
                source,
                key: (source, e.id, e.unix_ms),
                unix_ms: e.unix_ms,
                level: e.level,
                pid: e.pid,
                name: e.name.as_deref(),
                raw: Cow::Borrowed(e.message.as_str()),
            }
        })
        .collect();
    rows.sort_by_key(|r| r.unix_ms);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use wtm_ipc::Event;

    fn event(id: u64, unix_ms: u64, message: &str) -> Event {
        Event {
            id,
            unix_ms,
            level: EventLevel::Info,
            pid: None,
            name: None,
            message: message.into(),
            notify: false,
        }
    }

    #[test]
    fn every_source_is_merged_by_time() {
        let mut data = Data::default();
        data.events.push_back(event(7, 1_000, "Governor: first"));
        data.events.push_back(event(0, 5_000, "Local: Ended"));
        data.events
            .push_back(event(8, 6_000, "Sensors: readings resumed"));
        let rows = rows(&data);
        let order: Vec<_> = rows.iter().map(|r| (r.source, r.unix_ms)).collect();
        assert_eq!(
            order,
            [
                (Source::Service, 1_000),
                (Source::Window, 5_000),
                (Source::Service, 6_000),
            ]
        );
        assert!(rows[2].about_sensors());
        assert!(!rows[0].about_sensors());
        assert!(rows.iter().all(|r| !r.text().is_empty()));
    }
}
