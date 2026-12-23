// SPDX-License-Identifier: GPL-3.0-only
//! Units, money, numbers and dates for the user's settings and language (Units.kt). Everything is
//! stored metric and converted only for display and input. Number fields take a comma or a period.

use crate::data::date::{self, Date};
use crate::data::settings::{DistanceUnit, Settings, TempUnit, VolumeUnit};

pub const KM_PER_MILE: f64 = 1.609344;
pub const LITRES_PER_US_GAL: f64 = 3.785411784;
pub const LITRES_PER_UK_GAL: f64 = 4.54609;

/// Reads a number typed with either a comma or a period as the decimal separator ("2,5" and "2.5"
/// are both 2.5). Spaces and apostrophes used as thousands separators are ignored. Blank or
/// invalid gives None.
pub fn parse_number(text: &str) -> Option<f64> {
    let t: String = text.trim().chars().filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\'')).collect();
    if t.is_empty() {
        return None;
    }
    let last_comma = t.rfind(',');
    let last_dot = t.rfind('.');
    let normalized = match (last_comma, last_dot) {
        // Both used: the last one is the decimal separator, the other groups thousands.
        (Some(c), Some(d)) => {
            if c > d {
                t.replace('.', "").replace(',', ".")
            } else {
                t.replace(',', "")
            }
        }
        (Some(_), None) => t.replace(',', "."),
        _ => t,
    };
    // Kotlin's toDoubleOrNull: digits with an optional sign, point and exponent.
    if !normalized.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')) {
        return None;
    }
    normalized.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn parse_int(text: &str) -> Option<i32> {
    parse_number(text).and_then(|v| if v % 1.0 == 0.0 && v.abs() < 2e9 { Some(v as i32) } else { None })
}

/// How numbers and dates are written in the UI language.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    EnUs,
    EnGb,
    Nl,
    Fr,
    De,
}

pub fn style() -> Style {
    match crate::i18n::lang() {
        "nl" => Style::Nl,
        "fr" => Style::Fr,
        "de" => Style::De,
        _ => {
            let us = gtk::glib::language_names().iter().any(|n| n.starts_with("en_US")) || gtk::glib::language_names().iter().all(|n| !n.starts_with("en_"));
            if us { Style::EnUs } else { Style::EnGb }
        }
    }
}

fn separators(s: Style) -> (char, &'static str) {
    match s {
        Style::EnUs | Style::EnGb => ('.', ","),
        Style::Nl | Style::De => (',', "."),
        Style::Fr => (',', "\u{202f}"),
    }
}

/// [v] with at most (or, with [fixed], exactly) [decimals] decimals, grouped as the language does.
pub fn number_in(s: Style, v: f64, decimals: usize, fixed: bool, grouping: bool) -> String {
    let (dec, group) = separators(s);
    let neg = v < 0.0;
    let mut text = format!("{:.*}", decimals, v.abs());
    if !fixed && text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    let (int, frac) = match text.split_once('.') {
        Some((i, f)) => (i.to_string(), Some(f.to_string())),
        None => (text, None),
    };
    let mut grouped = String::new();
    let n = int.len();
    for (i, c) in int.chars().enumerate() {
        if grouping && i > 0 && (n - i) % 3 == 0 {
            grouped.push_str(group);
        }
        grouped.push(c);
    }
    let mut out = String::new();
    if neg && (int != "0" || frac.as_deref().is_some_and(|f| f.chars().any(|c| c != '0'))) {
        out.push('-');
    }
    out.push_str(&grouped);
    if let Some(f) = frac {
        out.push(dec);
        out.push_str(&f);
    }
    out
}

/// The currencies offered in Settings.
pub const CURRENCIES: [&str; 13] = ["EUR", "USD", "GBP", "CHF", "SEK", "NOK", "DKK", "PLN", "CZK", "HUF", "CAD", "AUD", "JPY"];

pub fn currency_symbol(code: &str) -> String {
    match code {
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        "CHF" => "CHF",
        "SEK" | "NOK" => "kr",
        "DKK" => "kr.",
        "PLN" => "zł",
        "CZK" => "Kč",
        "HUF" => "Ft",
        "CAD" => "CA$",
        "AUD" => "A$",
        "JPY" => "¥",
        other => other,
    }
    .to_string()
}

pub fn currency_name(code: &str) -> &'static str {
    use crate::i18n::t;
    match code {
        "EUR" => t("Euro"),
        "USD" => t("US dollar"),
        "GBP" => t("British pound"),
        "CHF" => t("Swiss franc"),
        "SEK" => t("Swedish krona"),
        "NOK" => t("Norwegian krone"),
        "DKK" => t("Danish krone"),
        "PLN" => t("Polish złoty"),
        "CZK" => t("Czech koruna"),
        "HUF" => t("Hungarian forint"),
        "CAD" => t("Canadian dollar"),
        "AUD" => t("Australian dollar"),
        "JPY" => t("Japanese yen"),
        _ => "",
    }
}

fn currency_decimals(code: &str) -> usize {
    if code == "JPY" { 0 } else { 2 }
}

const MONTHS_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTHS_NL: [&str; 12] = ["jan", "feb", "mrt", "apr", "mei", "jun", "jul", "aug", "sep", "okt", "nov", "dec"];
const MONTHS_FR: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];

/// Formats numbers, units, money and dates for the user's settings and language.
#[derive(Clone)]
pub struct Fmt {
    pub settings: Settings,
    pub style: Style,
    /// For an electric vehicle, whose amounts are kWh: consumption is then kWh/100 km, or miles per
    /// kWh with miles.
    pub electric: bool,
}

impl Fmt {
    pub fn new(settings: Settings) -> Self {
        Fmt { settings, style: style(), electric: false }
    }

    /// The same for a vehicle's own fuel or charging log.
    pub fn for_electric(&self, electric: bool) -> Self {
        Fmt { electric, ..self.clone() }
    }

    pub fn current() -> Self {
        Fmt::new(crate::data::settings::load())
    }

    fn number(&self, v: f64, decimals: usize) -> String {
        number_in(self.style, v, decimals, false, true)
    }

    // ----- Distance -----
    pub fn distance_unit(&self) -> &'static str {
        if self.settings.distance == DistanceUnit::Mi { "mi" } else { "km" }
    }
    pub fn km_to_user(&self, km: f64) -> f64 {
        if self.settings.distance == DistanceUnit::Mi { km / KM_PER_MILE } else { km }
    }
    pub fn user_to_km(&self, v: f64) -> f64 {
        if self.settings.distance == DistanceUnit::Mi { v * KM_PER_MILE } else { v }
    }
    pub fn distance(&self, km: Option<f64>) -> String {
        self.distance_d(km, 0)
    }
    pub fn distance_d(&self, km: Option<f64>, decimals: usize) -> String {
        km.map(|k| format!("{} {}", self.number(self.km_to_user(k), decimals), self.distance_unit())).unwrap_or_else(|| "–".into())
    }
    /// A km value as the user would type it (no unit, no grouping).
    pub fn distance_input(&self, km: Option<f64>) -> String {
        km.map(|k| self.plain(self.km_to_user(k), 1)).unwrap_or_default()
    }

    // ----- Volume -----
    pub fn volume_unit(&self) -> &'static str {
        if self.electric {
            return "kWh";
        }
        match self.settings.volume {
            VolumeUnit::Litre => "L",
            VolumeUnit::UsGallon => "gal",
            VolumeUnit::UkGallon => "imp gal",
        }
    }
    pub fn litres_to_user(&self, l: f64) -> f64 {
        match self.settings.volume {
            _ if self.electric => l,
            VolumeUnit::Litre => l,
            VolumeUnit::UsGallon => l / LITRES_PER_US_GAL,
            VolumeUnit::UkGallon => l / LITRES_PER_UK_GAL,
        }
    }
    pub fn user_to_litres(&self, v: f64) -> f64 {
        match self.settings.volume {
            _ if self.electric => v,
            VolumeUnit::Litre => v,
            VolumeUnit::UsGallon => v * LITRES_PER_US_GAL,
            VolumeUnit::UkGallon => v * LITRES_PER_UK_GAL,
        }
    }
    pub fn volume(&self, l: Option<f64>) -> String {
        self.volume_d(l, 2)
    }
    pub fn volume_d(&self, l: Option<f64>, decimals: usize) -> String {
        l.map(|x| format!("{} {}", self.number(self.litres_to_user(x), decimals), self.volume_unit())).unwrap_or_else(|| "–".into())
    }
    pub fn volume_input(&self, l: Option<f64>) -> String {
        l.map(|x| self.plain(self.litres_to_user(x), 3)).unwrap_or_default()
    }

    /// Consumption in the user's units: L/100 km for metric, mpg for miles (kWh/100 km and mi/kWh).
    pub fn consumption(&self, per100: Option<f64>) -> String {
        let Some(p) = per100.filter(|p| *p > 0.0) else { return "–".into() };
        if self.electric {
            let decimals = if self.settings.distance == DistanceUnit::Mi { 2 } else { 1 };
            return format!("{} {}", self.number(self.consumption_value(p), decimals), self.consumption_unit());
        }
        if self.settings.distance == DistanceUnit::Mi {
            format!("{} mpg", self.number(per100_to_mpg(p, self.settings.volume == VolumeUnit::UkGallon), 1))
        } else {
            format!("{} L/100 km", self.number(p, 2))
        }
    }
    /// The number [consumption] shows (L/100 km, or mpg with miles), for charts.
    pub fn consumption_value(&self, per100: f64) -> f64 {
        if self.settings.distance != DistanceUnit::Mi || per100 <= 0.0 {
            return per100;
        }
        if self.electric {
            return 100.0 / per100 / KM_PER_MILE;
        }
        per100_to_mpg(per100, self.settings.volume == VolumeUnit::UkGallon)
    }
    pub fn consumption_unit(&self) -> &'static str {
        match (self.settings.distance == DistanceUnit::Mi, self.electric) {
            (true, true) => "mi/kWh",
            (true, false) => "mpg",
            (false, true) => "kWh/100 km",
            (false, false) => "L/100 km",
        }
    }
    pub fn economy(&self, per100: Option<f64>) -> Option<String> {
        let p = per100.filter(|p| *p > 0.0)?;
        if self.settings.distance == DistanceUnit::Mi {
            return None;
        }
        Some(format!("{} {}", self.number(100.0 / p, 1), if self.electric { "km/kWh" } else { "km/L" }))
    }

    // ----- Temperature -----
    pub fn temp_unit(&self) -> &'static str {
        if self.settings.temperature == TempUnit::Fahrenheit { "°F" } else { "°C" }
    }
    pub fn c_to_user(&self, c: f64) -> f64 {
        if self.settings.temperature == TempUnit::Fahrenheit { c * 9.0 / 5.0 + 32.0 } else { c }
    }
    pub fn user_to_c(&self, v: f64) -> f64 {
        if self.settings.temperature == TempUnit::Fahrenheit { (v - 32.0) * 5.0 / 9.0 } else { v }
    }
    pub fn temp(&self, c: Option<f64>) -> String {
        c.map(|x| format!("{} {}", self.number(self.c_to_user(x), 0), self.temp_unit())).unwrap_or_else(|| "–".into())
    }
    pub fn temp_input(&self, c: Option<f64>) -> String {
        c.map(|x| self.plain(self.c_to_user(x), 1)).unwrap_or_default()
    }

    // ----- Money -----
    pub fn currency_symbol(&self) -> String {
        currency_symbol(&self.settings.currency)
    }
    pub fn money(&self, v: Option<f64>) -> String {
        let Some(v) = v else { return "–".into() };
        let code = &self.settings.currency;
        let sym = currency_symbol(code);
        let n = number_in(self.style, v.abs(), currency_decimals(code), true, true);
        let sign = if v < 0.0 && n.chars().any(|c| c.is_ascii_digit() && c != '0') { "-" } else { "" };
        self.with_symbol(&sym, sign, &n)
    }
    /// Money without its cents, for chart labels.
    pub fn money_short(&self, v: f64) -> String {
        let code = &self.settings.currency;
        let sym = currency_symbol(code);
        self.with_symbol(&sym, "", &number_in(self.style, v.round(), 0, true, true))
    }
    /// An amount with its currency where the language puts it: "€5.20", "€ 5,20", "5,20 €".
    fn with_symbol(&self, sym: &str, sign: &str, n: &str) -> String {
        match self.style {
            Style::EnUs | Style::EnGb => {
                if sym.chars().count() == 1 || sym.ends_with('$') { format!("{sign}{sym}{n}") } else { format!("{sign}{sym}\u{a0}{n}") }
            }
            Style::Nl => format!("{sym}\u{a0}{sign}{n}"),
            Style::Fr | Style::De => format!("{sign}{n}\u{a0}{sym}"),
        }
    }
    /// Money per distance unit, e.g. "€0.042 / km".
    pub fn money_per_distance(&self, per_km: Option<f64>) -> String {
        let Some(p) = per_km else { return "–".into() };
        let per_unit = if self.settings.distance == DistanceUnit::Mi { p * KM_PER_MILE } else { p };
        format!("{} / {}", self.with_symbol(&currency_symbol(&self.settings.currency), "", &number_in(self.style, per_unit, 3, true, true)), self.distance_unit())
    }
    /// Money per litre, gallon or kWh, from the stored price per litre (or kWh).
    pub fn money_per_volume(&self, per_litre: Option<f64>) -> String {
        let Some(p) = per_litre else { return "–".into() };
        // Two or three decimals: "0.30", "0.285".
        let v = p / self.litres_to_user(1.0);
        let three = number_in(self.style, v, 3, true, true);
        let n = if three.ends_with('0') { number_in(self.style, v, 2, true, true) } else { three };
        format!("{} / {}", self.with_symbol(&currency_symbol(&self.settings.currency), "", &n), self.volume_unit())
    }
    pub fn money_input(&self, v: Option<f64>) -> String {
        v.map(|x| self.plain(x, 2)).unwrap_or_default()
    }

    // ----- Plain numbers -----
    pub fn num(&self, v: Option<f64>, decimals: usize) -> String {
        v.map(|x| self.number(x, decimals)).unwrap_or_else(|| "–".into())
    }
    /// A number to put back into a text field: no grouping, comma or period as the language uses.
    pub fn plain(&self, v: f64, decimals: usize) -> String {
        number_in(self.style, v, decimals, false, false)
    }

    // ----- Dates -----
    pub fn date_of(&self, d: Date) -> String {
        let m = (d.m - 1) as usize;
        match self.style {
            Style::EnUs => format!("{} {}, {}", MONTHS_EN[m], d.d, d.y),
            Style::EnGb => format!("{} {} {}", d.d, MONTHS_EN[m], d.y),
            Style::Nl => format!("{} {} {}", d.d, MONTHS_NL[m], d.y),
            Style::Fr => format!("{} {} {}", d.d, MONTHS_FR[m], d.y),
            Style::De => format!("{:02}.{:02}.{}", d.d, d.m, d.y),
        }
    }
    pub fn date(&self, iso: Option<&str>) -> String {
        date::parse(iso).map(|d| self.date_of(d)).unwrap_or_else(|| "–".into())
    }
    pub fn short_date_of(&self, d: Date) -> String {
        match self.style {
            Style::EnUs => format!("{}/{}/{:02}", d.m, d.d, d.y.rem_euclid(100)),
            Style::EnGb | Style::Fr => format!("{:02}/{:02}/{}", d.d, d.m, d.y),
            Style::Nl => format!("{:02}-{:02}-{}", d.d, d.m, d.y),
            Style::De => format!("{:02}.{:02}.{:02}", d.d, d.m, d.y.rem_euclid(100)),
        }
    }
    pub fn short_date(&self, iso: Option<&str>) -> String {
        date::parse(iso).map(|d| self.short_date_of(d)).unwrap_or_else(|| "–".into())
    }
    pub fn time_of(&self, h: u32, m: u32) -> String {
        if self.style == Style::EnUs {
            let (h12, ap) = match h {
                0 => (12, "AM"),
                1..=11 => (h, "AM"),
                12 => (12, "PM"),
                _ => (h - 12, "PM"),
            };
            format!("{h12}:{m:02}\u{202f}{ap}")
        } else {
            format!("{h:02}:{m:02}")
        }
    }
    pub fn date_time(&self, ms: i64) -> String {
        let (d, h, m) = date::local_parts(ms);
        format!("{}, {}", self.date_of(d), self.time_of(h, m))
    }
}

/// L/100 km to miles per gallon (US or imperial gallons). Lower consumption is a higher mpg.
pub fn per100_to_mpg(per100: f64, imperial: bool) -> f64 {
    let gal = if imperial { LITRES_PER_UK_GAL } else { LITRES_PER_US_GAL };
    100.0 / per100 * gal / KM_PER_MILE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsing() {
        assert_eq!(parse_number("2,5"), Some(2.5));
        assert_eq!(parse_number("2.5"), Some(2.5));
        assert_eq!(parse_number("1.234,5"), Some(1234.5));
        assert_eq!(parse_number("1,234.5"), Some(1234.5));
        assert_eq!(parse_number("12 345"), Some(12345.0));
        assert_eq!(parse_number(""), None);
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_number("-5"), Some(-5.0));
        assert_eq!(parse_int("40"), Some(40));
        assert_eq!(parse_int("40,5"), None);
    }

    #[test]
    fn numbers() {
        assert_eq!(number_in(Style::EnUs, 12345.678, 1, false, true), "12,345.7");
        assert_eq!(number_in(Style::Nl, 12345.678, 2, false, true), "12.345,68");
        assert_eq!(number_in(Style::De, 2.5, 2, true, true), "2,50");
        assert_eq!(number_in(Style::EnUs, 3.0, 2, false, true), "3");
        assert_eq!(number_in(Style::EnUs, 999.0, 0, false, true), "999");
        assert_eq!(number_in(Style::EnUs, 1000.0, 0, false, false), "1000");
        assert_eq!(number_in(Style::EnUs, -0.0001, 2, false, true), "0");
    }

    #[test]
    fn electric_units() {
        let f = Fmt { settings: Settings::default(), style: Style::EnGb, electric: true };
        assert_eq!(f.volume(Some(4.2)), "4.2 kWh");
        assert_eq!(f.consumption(Some(3.5)), "3.5 kWh/100 km");
        assert_eq!(f.economy(Some(3.5)).unwrap(), "28.6 km/kWh");
        assert!(f.money_per_volume(Some(0.3)).ends_with("0.30 / kWh"));
        assert!(f.money_per_volume(Some(0.285)).ends_with("0.285 / kWh"));
        let mi = Fmt { settings: Settings { distance: DistanceUnit::Mi, volume: VolumeUnit::UsGallon, ..Settings::default() }, ..f };
        assert_eq!(mi.consumption(Some(3.5)), "17.75 mi/kWh");
        assert_eq!(mi.litres_to_user(4.2), 4.2);
        assert_eq!(mi.user_to_litres(4.2), 4.2);
        assert_eq!(mi.for_electric(false).volume_unit(), "gal");
    }

    #[test]
    fn prices_put_the_currency_where_the_language_does() {
        let f = |style| Fmt { settings: Settings { currency: "EUR".into(), ..Settings::default() }, style, electric: false };
        assert_eq!(f(Style::EnGb).money_per_distance(Some(0.106)), "€0.106 / km");
        assert_eq!(f(Style::Nl).money_per_distance(Some(0.106)), "€\u{a0}0,106 / km");
        assert_eq!(f(Style::De).money_per_distance(Some(0.106)), "0,106\u{a0}€ / km");
        assert_eq!(f(Style::Fr).money_per_volume(Some(1.789)), "1,789\u{a0}€ / L");
    }

    #[test]
    fn mpg() {
        // 5 L/100 km is about 47 mpg (US).
        assert!((per100_to_mpg(5.0, false) - 47.04).abs() < 0.01);
    }
}
