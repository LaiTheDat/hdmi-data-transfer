//! User interface languages. English text is the key; other languages live in their own table.
//!
//! Everything below the UI reports errors in English. The UI translates them when it shows them.
mod vi;

use gpui_kit::SharedString;
use std::fmt::Display;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

static VIETNAMESE: AtomicBool = AtomicBool::new(false);
const LANG_VIETNAMESE: u16 = 0x2A;

/// Uses the language from the settings, otherwise the language of Windows.
pub fn apply() {
    let vi = match crate::settings::get().language.as_deref() {
        Some(l) => l == "vi",
        None => unsafe { GetUserDefaultUILanguage() & 0x3FF == LANG_VIETNAMESE },
    };
    VIETNAMESE.store(vi, Relaxed);
}

fn find(text: &str) -> Option<&'static str> { vi::TEXT.iter().find(|t| t.0 == text).map(|t| t.1) }

/// Translates a whole text, or the part before ": " when the rest is a technical detail.
pub fn tr(text: &str) -> SharedString {
    if !VIETNAMESE.load(Relaxed) { return text.to_string().into(); }
    if let Some(t) = find(text) { return t.into(); }
    match text.split_once(": ").and_then(|(head, detail)| Some((find(head)?, detail))) {
        Some((head, detail)) => format!("{head}: {detail}").into(),
        None => text.to_string().into(),
    }
}

/// Translates a template, then fills each `{}` in order. Used through `tr!`.
pub fn fill(template: &str, args: &[&dyn Display]) -> SharedString {
    let t = tr(template);
    let mut parts = t.split("{}");
    let mut out = parts.next().unwrap_or_default().to_string();
    for (i, p) in parts.enumerate() {
        if let Some(a) = args.get(i) { out += &a.to_string(); }
        out += p;
    }
    out.into()
}

macro_rules! tr {
    ($text:literal $(, $arg:expr)* $(,)?) => { $crate::i18n::fill($text, &[$(&$arg as &dyn std::fmt::Display),*]) };
}

/// One decimal, with the decimal separator of the current language.
pub fn decimal(v: f64) -> String {
    let s = format!("{v:.1}");
    if VIETNAMESE.load(Relaxed) { s.replace('.', ",") } else { s }
}

#[cfg(test)]
mod tests {
    use super::{find, vi};

    #[test]
    fn every_text_is_translated() {
        for source in [include_str!("main.rs"), include_str!("claude/view.rs"), include_str!("settings.rs")] {
            for start in ["tr(\"", "tr!(\"", "section(\"", " text(\"", "(text(\""] {
                for rest in source.split(start).skip(1) {
                    let text = rest.split('"').next().unwrap();
                    assert!(find(text).is_some(), "no Vietnamese text for: {text}");
                }
            }
        }
    }

    #[test]
    fn placeholders_match() {
        for (en, vi) in vi::TEXT { assert_eq!(en.matches("{}").count(), vi.matches("{}").count(), "{en}"); }
    }
}
