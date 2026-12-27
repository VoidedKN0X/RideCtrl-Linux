// SPDX-License-Identifier: GPL-3.0-only
//! Translations: English, Dutch, French and German, following the phone's language
//! (as on Android). The tables come from the Android app's strings, compiled in.

use std::collections::HashMap;
use std::sync::OnceLock;

static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();

fn language() -> &'static str {
    for name in gtk::glib::language_names() {
        let n = name.as_str();
        for l in ["nl", "fr", "de"] {
            if n == l || n.starts_with(&format!("{l}_")) {
                return l;
            }
        }
        if n.starts_with("en") || n == "C" {
            return "en";
        }
    }
    "en"
}

fn table() -> &'static HashMap<&'static str, &'static str> {
    TABLE.get_or_init(|| {
        let src = match language() {
            "nl" => include_str!("../data/i18n/nl.json"),
            "fr" => include_str!("../data/i18n/fr.json"),
            "de" => include_str!("../data/i18n/de.json"),
            _ => "{}",
        };
        let map: HashMap<String, String> = serde_json::from_str(src).unwrap_or_default();
        map.into_iter().map(|(k, v)| (&*Box::leak(k.into_boxed_str()), &*Box::leak(v.into_boxed_str()))).collect()
    })
}

/// The text in the phone's language.
pub fn t(s: &'static str) -> &'static str {
    table().get(s).copied().unwrap_or(s)
}

/// A translated sentence with values: `{name}` placeholders, filled by name.
pub fn f(template: &'static str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = t(template).to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), &value.to_string());
    }
    out
}

/// A counted sentence: [one] for 1 (and 0 in French), [other] otherwise. `{n}` is filled with [count].
pub fn plural(count: i64, one: &'static str, other: &'static str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let single = count == 1 || (count == 0 && language() == "fr");
    let mut out = f(if single { one } else { other }, args);
    out = out.replace("{n}", &count.to_string());
    out
}

/// The UI language: "en", "nl", "fr" or "de".
pub fn lang() -> &'static str {
    static L: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    L.get_or_init(language)
}

/// A date for the month to pick from: %A, %B, %-d and %Y, the names in the app's language. (GLib takes them from the C
/// library, which on postmarketOS only knows English.)
pub fn format_date(d: &gtk::glib::DateTime, pattern: &str) -> String {
    let (days, months) = match lang() {
        "nl" => ("maandag dinsdag woensdag donderdag vrijdag zaterdag zondag", "januari februari maart april mei juni juli augustus september oktober november december"),
        "fr" => ("lundi mardi mercredi jeudi vendredi samedi dimanche", "janvier février mars avril mai juin juillet août septembre octobre novembre décembre"),
        "de" => ("Montag Dienstag Mittwoch Donnerstag Freitag Samstag Sonntag", "Januar Februar März April Mai Juni Juli August September Oktober November Dezember"),
        _ => ("Monday Tuesday Wednesday Thursday Friday Saturday Sunday", "January February March April May June July August September October November December"),
    };
    let nth = |names: &'static str, n: i32| names.split(' ').nth(n as usize - 1).unwrap_or("");
    pattern.replace("%A", nth(days, d.day_of_week())).replace("%B", nth(months, d.month())).replace("%-d", &d.day_of_month().to_string()).replace("%Y", &d.year().to_string())
}
