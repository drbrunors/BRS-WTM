//! Offline presentation catalog. Process names, paths and configuration values
//! never go through this lookup. Formatted values are inserted in one pass.
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Language {
    #[default]
    System,
    English,
    Turkish,
    German,
    French,
    Spanish,
    // Variant names are stored in the registry: append, never rename.
    ChineseSimplified,
    ChineseTraditional,
    Hindi,
    Bengali,
    Portuguese,
    Russian,
    Indonesian,
    Japanese,
    Marathi,
    Vietnamese,
    Telugu,
    Swahili,
    Filipino,
    Tamil,
    Korean,
    Italian,
    Gujarati,
    Kannada,
    Polish,
    Ukrainian,
    Dutch,
    Punjabi,
}

/// Languages by catalog index; English (0) is the source text.
const BY_INDEX: [Language; 2] = [Language::English, Language::Portuguese];
const LOCALE_FILES: [(&str, &str); 1] = [("pt-BR", include_str!("../locales/pt-BR.json"))];
const FIRST_LOCALE_FILE: usize = 1;

impl Language {
    /// Picker order.
    pub const ALL: [Self; 3] = [Self::System, Self::Portuguese, Self::English];
    pub fn name(self) -> &'static str {
        match self {
            Self::System => tr("Windows language"),
            Self::English => "English",
            Self::Portuguese => "Português (Brasil)",
            _ => "Português (Brasil)",
        }
    }
    fn index(self) -> u8 {
        let resolved = if self == Self::System {
            system_language()
        } else {
            self
        };
        match resolved {
            Self::English => 0,
            _ => 1,
        }
    }
    /// Every language with a catalog, English first.
    #[cfg(test)]
    pub const TRANSLATED: [Self; 2] = BY_INDEX;
    /// The language text is shown in now, with the Windows choice resolved.
    pub fn current() -> Self {
        BY_INDEX[index()]
    }
    /// Whether the language writes a decimal comma (12,5) rather than a
    /// point (12.5).
    pub fn decimal_comma(self) -> bool {
        !matches!(self.resolved(), Self::English)
    }
    fn resolved(self) -> Self {
        if self == Self::System {
            system_language()
        } else if self == Self::English {
            Self::English
        } else {
            Self::Portuguese
        }
    }
    /// Short language tag, e.g. for naming review captures and in
    /// diagnostic reports.
    pub fn code(self) -> &'static str {
        match self.index() {
            0 => "en",
            _ => "pt-BR",
        }
    }
    pub fn from_tag(tag: &str) -> Self {
        let tag = tag.to_ascii_lowercase();
        let primary = tag.split(['-', '_']).next().unwrap_or("");
        match primary {
            "en" => Self::English,
            _ => Self::Portuguese,
        }
    }
}

const REGISTRY: &str = r"Software\BRSWTM";
static ACTIVE: AtomicU8 = AtomicU8::new(0);
thread_local! { static LOCAL: Cell<Option<u8>> = const { Cell::new(None) }; }
type Catalog = BTreeMap<String, String>;
/// English keys from the Brazilian Portuguese catalog.
fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../locales/pt-BR.json"))
            .expect("validated embedded translation catalog")
    })
}
type LocaleCatalog = HashMap<String, String>;
/// A per-language file, parsed on first use so only the languages
/// actually shown take memory.
fn locale_catalog(index: usize) -> Option<&'static LocaleCatalog> {
    static LOADED: [OnceLock<LocaleCatalog>; LOCALE_FILES.len()] =
        [const { OnceLock::new() }; LOCALE_FILES.len()];
    let slot = index.checked_sub(FIRST_LOCALE_FILE)?;
    let (tag, json) = LOCALE_FILES.get(slot)?;
    Some(LOADED[slot].get_or_init(|| {
        serde_json::from_str(json)
            .unwrap_or_else(|e| panic!("validated embedded locale {tag}: {e}"))
    }))
}
fn system_language() -> Language {
    Language::from_tag(&wtm_core::system_ui_language())
}
pub fn preference() -> Language {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(REGISTRY)
        .ok();
    read_preference(key.as_ref())
}
fn read_preference(key: Option<&winreg::RegKey>) -> Language {
    key.and_then(|k| k.get_value::<String, _>("Language").ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Language::Portuguese)
}
pub fn initialize() {
    activate(preference());
}
pub fn activate(language: Language) {
    ACTIVE.store(language.index(), Ordering::Relaxed);
}
pub fn save(language: Language) -> std::io::Result<()> {
    let (key, _) =
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(REGISTRY)?;
    write_preference(&key, language)?;
    activate(language);
    Ok(())
}
fn write_preference(key: &winreg::RegKey, language: Language) -> std::io::Result<()> {
    key.set_value(
        "Language",
        &serde_json::to_string(&language).expect("language serialization"),
    )
}
/// Render/test scopes restore their previous language even when unwinding.
#[must_use]
pub struct Scope(Option<u8>, std::marker::PhantomData<std::rc::Rc<()>>);
pub fn scope(language: Language) -> Scope {
    Scope(
        LOCAL.with(|c| c.replace(Some(language.index()))),
        std::marker::PhantomData,
    )
}
impl Drop for Scope {
    fn drop(&mut self) {
        LOCAL.with(|c| c.set(self.0));
    }
}
fn index() -> usize {
    LOCAL
        .with(|c| c.get())
        .unwrap_or_else(|| ACTIVE.load(Ordering::Relaxed)) as usize
}
pub fn tr(english: &str) -> &str {
    let i = index();
    if i == 0 {
        return english;
    }
    let text = locale_catalog(i).and_then(|locale| locale.get(english).map(String::as_str));
    text.filter(|s| !s.is_empty()).unwrap_or(english)
}

pub fn debug(value: impl std::fmt::Debug) -> String {
    tr(&format!("{value:?}")).to_owned()
}

/// Old service logs remain unchanged. Recognize complete known message templates
/// only at the presentation boundary; unknown/native diagnostics remain verbatim.
pub fn message(english: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    use std::cell::RefCell;
    use std::collections::HashMap;
    /// Messages kept per thread; the screen shows far fewer at a time.
    const KEPT: usize = 1024;
    // Matching a message against every template takes long enough to show
    // when a frame does it for each visible event, so results are kept for
    // the current language: `None` when the text stays as it is.
    thread_local! {
        static SEEN: RefCell<(usize, HashMap<String, Option<String>>)> =
            RefCell::new((0, HashMap::new()));
    }
    let language = index();
    if language == 0 {
        // The service names priority classes as Windows' API does.
        if english.contains("BelowNormal") || english.contains("AboveNormal") {
            return Cow::Owned(
                english
                    .replace("BelowNormal", "below normal")
                    .replace("AboveNormal", "above normal"),
            );
        }
        return Cow::Borrowed(english);
    }
    let known = SEEN.with(|seen| {
        let seen = seen.borrow();
        (seen.0 == language)
            .then(|| seen.1.get(english).cloned())
            .flatten()
    });
    if let Some(known) = known {
        return known.map_or(Cow::Borrowed(english), Cow::Owned);
    }
    let text = message_at_depth(english, 0);
    SEEN.with(|seen| {
        let mut seen = seen.borrow_mut();
        if seen.0 != language || seen.1.len() >= KEPT {
            *seen = (language, HashMap::new());
        }
        let translated = match &text {
            Cow::Borrowed(t) if std::ptr::eq(*t, english) => None,
            t => Some(t.clone().into_owned()),
        };
        seen.1.insert(english.to_owned(), translated);
    });
    text
}

/// A message whose first line is a known English text and whose further
/// lines are details, such as the folder and account a permission check
/// refused: the first line is translated as [`message`] does, the details
/// stay as they are.
pub fn message_with_detail(english: &str) -> String {
    match english.split_once('\n') {
        Some((head, detail)) => format!("{}\n{detail}", message(head)),
        None => message(english).into_owned(),
    }
}

/// A number with one decimal point and digits on both sides: "12.5",
/// "-0.25"; not "1.2.3", "a.txt" or "5".
fn is_plain_decimal(value: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    value
        .strip_prefix('-')
        .unwrap_or(value)
        .split_once('.')
        .is_some_and(|(whole, part)| digits(whole) && digits(part))
}

/// Templates whose value at the given index is itself English text from the
/// service, such as a reason or a limit's description, never a name or path.
const NESTED: [(&str, usize); 19] = [
    ("Cooling {0}: {1} applied", 1),
    ("Cooling {0}: {1} rejected: {2}", 1),
    ("{0}: CPUs {1} handed back to {2} apps", 0),
    ("{0}: every core given back to {1} apps", 0),
    ("limits lifted ({0})", 0),
    ("limits could not be lifted: {0} ({1})", 1),
    ("limiting {0}: {1}", 1),
    ("dry-run: would limit {0} ({1} processes): {2}", 2),
    ("{0} cores ({1})", 1),
    ("{0} GB ({1})", 1),
    ("{0} cores, {1} GB ({2})", 2),
    ("lifted the {0} limit ({1})", 1),
    // System Toolkit risk reasons.
    ("Startup entry: {0}", 0),
    ("Service ({0}): {1}", 1),
    ("Scheduled task ({0}): {1}", 1),
    ("Double-extension executable {0}", 0),
    ("Script file {0}", 0),
    ("Unsigned executable {0}", 0),
    ("DNS updated to {0}.", 0),
];

fn message_at_depth(english: &str, depth: usize) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    if index() == 0 {
        return Cow::Borrowed(english);
    }
    let exact = tr(english);
    if exact != english {
        return Cow::Borrowed(exact);
    }
    if english.len() > 16384 {
        return Cow::Borrowed(english);
    }
    static PATTERNS: OnceLock<Vec<&'static str>> = OnceLock::new();
    let patterns = PATTERNS.get_or_init(|| {
        let mut keys: Vec<_> = catalog()
            .keys()
            .filter(|k| {
                k.contains("{0}")
                    && (k.chars().filter(char::is_ascii_alphabetic).count() >= 4
                        || k.starts_with("Rule:"))
            })
            .map(String::as_str)
            .collect();
        keys.sort_by_key(|k| {
            std::cmp::Reverse((k.chars().filter(char::is_ascii_alphabetic).count(), k.len()))
        });
        keys
    });
    for key in patterns {
        if let Some(mut values) = captures(key, english) {
            // These fields are actions/reasons, never program names or paths.
            if depth < 2
                && [
                    "Governor:",
                    "Rule:",
                    "MemoryGuard:",
                    "Insight:",
                    "Manual:",
                    "GameMode:",
                    "dry-run:",
                ]
                .iter()
                .any(|p| key.starts_with(p))
            {
                for value in &mut values {
                    *value = message_at_depth(value, depth + 1).into_owned();
                }
            }
            // A reason or a description the service wrote in English.
            if depth < 2
                && let Some(&(_, at)) = NESTED.iter().find(|(k, _)| k == key)
            {
                values[at] = message_at_depth(&values[at], depth + 1).into_owned();
            }
            if ["priority {0}", "I/O priority {0}", "memory priority {0}"].contains(key) {
                values[0] = tr(&values[0]).to_owned();
            }
            // The service writes numbers with a point: "12.5" is "12,5"
            // in Turkish. Versions and addresses have more than one.
            for value in &mut values {
                if is_plain_decimal(value) {
                    *value = decimal(std::mem::take(value));
                }
            }
            return Cow::Owned(format(key, &values));
        }
    }
    Cow::Borrowed(english)
}

fn captures(template: &str, text: &str) -> Option<Vec<String>> {
    let mut rest = text;
    let mut pattern = template;
    let mut values = Vec::new();
    while let Some(open) = pattern.find('{') {
        rest = rest.strip_prefix(&pattern[..open])?;
        let tail = &pattern[open + 1..];
        let close = tail.find('}')?;
        let index = tail[..close].parse::<usize>().ok()?;
        if index != values.len() {
            return None;
        }
        pattern = &tail[close + 1..];
        let literal_end = pattern.find('{').unwrap_or(pattern.len());
        let delimiter = &pattern[..literal_end];
        // Adjacent placeholders cannot be recovered unambiguously from old logs.
        if delimiter.is_empty() && !pattern.is_empty() {
            return None;
        }
        let end = if pattern.is_empty() {
            rest.len()
        } else if literal_end == pattern.len() {
            rest.len()
                .checked_sub(delimiter.len())
                .filter(|_| rest.ends_with(delimiter))?
        } else {
            rest.find(delimiter)?
        };
        values.push(rest[..end].to_owned());
        rest = &rest[end..];
    }
    (rest == pattern).then_some(values)
}
/// `format` with the singular template when `n` is 1 ("1 startup app"),
/// the plural one otherwise. Languages without the distinction translate
/// both alike.
pub fn format_count(one: &str, many: &str, n: usize, values: &[String]) -> String {
    format(if n == 1 { one } else { many }, values)
}

/// A percentage in the window's language: "42%", or "%42" in Turkish,
/// which puts the sign first. `number` is already formatted ("42", "12.5").
pub fn percent(number: impl Into<String>) -> String {
    format("{0}%", &[decimal(number)])
}

/// `text`, a number formatted with a decimal point, as the language shown
/// writes it: 12,5 in Turkish or German. Only a point between two digits
/// changes. Shown text only: config, logs, IPC and copied diagnostics keep
/// the point.
pub fn decimal(text: impl Into<String>) -> String {
    let text = text.into();
    if !Language::current().decimal_comma() || !text.contains('.') {
        return text;
    }
    let chars: Vec<char> = text.chars().collect();
    chars
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let digit = |j: Option<usize>| {
                j.and_then(|j| chars.get(j))
                    .is_some_and(char::is_ascii_digit)
            };
            if c == '.' && digit(i.checked_sub(1)) && digit(Some(i + 1)) {
                ','
            } else {
                c
            }
        })
        .collect()
}

/// A byte count or rate (`wtm_core::format_bytes`) as the language shown
/// writes it: "8,0 GiB" in Turkish.
pub fn bytes(n: f64) -> String {
    decimal(wtm_core::format_bytes(n))
}

/// A length of time (`wtm_core::format_duration`) in the language's units:
/// "1m 15s" in English, "1 dk 15 sn" in Turkish, "21 Std." in German. A
/// zero part is left out ("1 dk"). Two days or more are written in days and
/// hours ("6 gün 23 sa"); a single day stays in hours ("30 sa"), as the
/// catalog's day unit is a plural.
pub fn duration(d: std::time::Duration) -> String {
    if index() == 0 {
        return wtm_core::format_duration(d);
    }
    let s = d.as_secs();
    let seconds = |n: u64| format!("{n}{}", tr(" s"));
    let minutes = |n: u64| format("{0} min", &[n.to_string()]);
    let (whole, rest) = match s {
        0..60 => return seconds(s),
        60..3600 => (
            minutes(s / 60),
            (!s.is_multiple_of(60)).then(|| seconds(s % 60)),
        ),
        3600..172_800 => (
            hours(s / 3600),
            (s % 3600 / 60 > 0).then(|| minutes(s % 3600 / 60)),
        ),
        _ => (
            format!("{}{}", s / 86_400, tr(" days")),
            (s % 86_400 / 3600 > 0).then(|| hours(s % 86_400 / 3600)),
        ),
    };
    match rest {
        Some(rest) => format!("{whole} {rest}"),
        None => whole,
    }
}

/// A number of hours: "24 h", "24 sa", "24 Std.".
pub fn hours(n: u64) -> String {
    format("{0} h", &[n.to_string()])
}

/// A period's button: "24 h", "7 days" or "30 days" in the language shown.
pub fn period(hours_back: u32) -> String {
    match hours_back {
        168 => tr("7 days").to_owned(),
        720 => tr("30 days").to_owned(),
        n => hours(u64::from(n)),
    }
}

/// The text before and after a percentage, from the same "{0}%" template as
/// [`percent`]: Turkish writes %42, so its sign goes before the number.
pub fn percent_affixes() -> (String, String) {
    let text = tr("{0}%");
    match text.split_once("{0}") {
        Some((before, after)) => (before.to_owned(), after.to_owned()),
        None => (String::new(), "%".to_owned()),
    }
}

/// A number typed in a field: "2,5" or "2.5".
pub fn parse_decimal(text: &str) -> Option<f64> {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

/// Shows a slider's or number field's decimals with the language's sign,
/// and accepts both signs when one is typed.
pub trait LocalDecimal {
    fn local_decimal(self) -> Self;
}

impl LocalDecimal for eframe::egui::Slider<'_> {
    fn local_decimal(self) -> Self {
        self.custom_formatter(|v, decimals| {
            decimal(eframe::egui::emath::format_with_decimals_in_range(
                v, decimals,
            ))
        })
        .custom_parser(parse_decimal)
    }
}

impl LocalDecimal for eframe::egui::DragValue<'_> {
    fn local_decimal(self) -> Self {
        self.custom_formatter(|v, decimals| {
            decimal(eframe::egui::emath::format_with_decimals_in_range(
                v, decimals,
            ))
        })
        .custom_parser(parse_decimal)
    }
}

/// Puts the percent sign where the language writes it on a slider or a
/// number field.
pub trait PercentAffix {
    fn percent_affix(self) -> Self;
}

impl PercentAffix for eframe::egui::Slider<'_> {
    fn percent_affix(self) -> Self {
        let (before, after) = percent_affixes();
        self.prefix(before).suffix(after)
    }
}

impl PercentAffix for eframe::egui::DragValue<'_> {
    fn percent_affix(self) -> Self {
        let (before, after) = percent_affixes();
        self.prefix(before).suffix(after)
    }
}

pub fn format(english: &str, values: &[String]) -> String {
    let text = tr(english);
    let mut result =
        String::with_capacity(text.len() + values.iter().map(String::len).sum::<usize>());
    let mut rest = text;
    while let Some(i) = rest.find(['{', '}']) {
        result.push_str(&rest[..i]);
        rest = &rest[i..];
        if rest.starts_with("{{") || rest.starts_with("}}") {
            result.push(rest.chars().next().unwrap());
            rest = &rest[2..];
        } else if rest.starts_with('{')
            && let Some(end) = rest.find('}')
            && let Ok(n) = rest[1..end].parse::<usize>()
            && let Some(v) = values.get(n)
        {
            result.push_str(v);
            rest = &rest[end + 1..];
            // A value ending in an abbreviation ("1 Min.") at the end of a
            // sentence takes one full stop, not two.
            if v.ends_with('.')
                && !v.ends_with("..")
                && rest.starts_with('.')
                && !rest.starts_with("..")
            {
                rest = &rest[1..];
            }
        } else {
            result.push(rest.chars().next().unwrap());
            rest = &rest[1..];
        }
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(text: &str) -> Vec<&str> {
        let mut out = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            if rest[open..].starts_with("{{") {
                rest = &rest[open + 2..];
                continue;
            }
            let tail = &rest[open + 1..];
            let end = tail.find('}').expect("unclosed placeholder");
            out.push(&tail[..end]);
            rest = &tail[end + 1..];
        }
        out.sort_unstable();
        out
    }

    #[test]
    fn portuguese_catalog_preserves_placeholders() {
        assert!(!catalog().is_empty());
        for (key, translated) in catalog() {
            assert!(!translated.trim().is_empty(), "empty translation: {key}");
            assert_eq!(
                placeholders(translated),
                placeholders(key),
                "field mismatch: {key} -> {translated}"
            );
        }
    }

    #[test]
    fn lookup_uses_portuguese_and_english() {
        let _scope = scope(Language::Portuguese);
        assert_eq!(
            tr("Settings"),
            catalog()
                .get("Settings")
                .map(String::as_str)
                .unwrap_or("Settings")
        );
        assert_eq!(tr("an unknown future message"), "an unknown future message");
        let _scope = scope(Language::English);
        assert_eq!(tr("Settings"), "Settings");
    }

    #[test]
    fn default_language_is_portuguese() {
        assert_eq!(Language::from_tag("pt-BR"), Language::Portuguese);
        assert_eq!(Language::from_tag("en-US"), Language::English);
        assert_eq!(Language::from_tag("fr"), Language::Portuguese);
    }
}
