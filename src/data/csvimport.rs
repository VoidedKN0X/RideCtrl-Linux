// SPDX-License-Identifier: GPL-3.0-only
//! Reads a fuel log from a spreadsheet file (CsvImport.kt): RideCtrl's own export, or what another
//! app or a spreadsheet wrote. The columns are recognised by their names in the first row that has
//! a date and an amount; nothing is guessed without one. Reading changes nothing: [Plan] says what
//! would be added, and [plan] leaves out what's already there.

use std::collections::HashMap;

use crate::data::date::Date;
use crate::data::model::{new_id, AppData, FuelEntry};
use crate::data::units::{parse_number, KM_PER_MILE, LITRES_PER_UK_GAL, LITRES_PER_US_GAL};

pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
const MAX_ROWS: usize = 20_000;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Column {
    Vehicle,
    Date,
    Odometer,
    Amount,
    Kwh,
    UnitPrice,
    KwhPrice,
    Total,
    Price,
    Full,
    Ratio,
    OilMl,
    OilCost,
    Station,
    Notes,
    AtHome,
}

/// One line of the file, in the file's own units.
#[derive(Clone, Debug)]
pub struct Row {
    pub vehicle: String,
    pub date: Date,
    pub odometer: Option<f64>,
    pub amount: f64,
    pub electric: bool,
    pub unit_price: Option<f64>,
    pub total: Option<f64>,
    pub price: Option<f64>,
    pub full: bool,
    pub ratio: Option<i32>,
    pub oil_ml: Option<f64>,
    pub oil_cost: Option<f64>,
    pub station: String,
    pub notes: String,
    pub at_home: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct File {
    pub rows: Vec<Row>,
    /// Lines without a usable date or amount.
    pub unreadable: usize,
    /// The odometer column says miles (or km); None when it says nothing.
    pub miles: Option<bool>,
    pub volume: Option<Volume>,
    /// The file only has a column called "Price": it may be per litre or the total.
    pub plain_price: bool,
    pub vehicles: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Volume {
    Litre,
    UsGallon,
    UkGallon,
}

impl Volume {
    fn litres(self) -> f64 {
        match self {
            Volume::Litre => 1.0,
            Volume::UsGallon => LITRES_PER_US_GAL,
            Volume::UkGallon => LITRES_PER_UK_GAL,
        }
    }
}

/// What the user can change before importing.
#[derive(Clone, Debug)]
pub struct Options {
    pub vehicle_id: String,
    pub miles: bool,
    pub volume: Volume,
    pub price_is_total: bool,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub add: Vec<FuelEntry>,
    pub already: usize,
    pub other_vehicle: usize,
}

// ---------------------------------------------------------------- reading

/// Cells of a CSV text, with quotes, doubled quotes and line breaks inside quotes; the separator is
/// found by itself.
fn cells(text: &str) -> Vec<Vec<String>> {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let sep = separator(t);
    let mut out: Vec<Vec<String>> = vec![];
    let mut row: Vec<String> = vec![];
    let mut cell = String::new();
    let mut quoted = false;
    fn end_row(row: &mut Vec<String>, cell: &mut String, out: &mut Vec<Vec<String>>) {
        row.push(clean(&std::mem::take(cell)));
        let done = std::mem::take(row);
        if done.iter().any(|c| !c.is_empty()) {
            out.push(done);
        }
    }
    let mut it = t.chars().peekable();
    while let Some(ch) = it.next() {
        if out.len() > MAX_ROWS {
            break;
        }
        if quoted {
            if ch != '"' {
                cell.push(ch);
            } else if it.peek() == Some(&'"') {
                cell.push('"');
                it.next();
            } else {
                quoted = false;
            }
        } else if ch == '"' && cell.trim().is_empty() {
            cell.clear();
            quoted = true;
        } else if ch == sep {
            row.push(clean(&std::mem::take(&mut cell)));
        } else if ch == '\n' {
            end_row(&mut row, &mut cell, &mut out);
        } else if ch != '\r' {
            cell.push(ch);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        end_row(&mut row, &mut cell, &mut out);
    }
    out
}

/// RideCtrl's own export puts an apostrophe before text a spreadsheet could run as a formula: take
/// it off again.
fn clean(s: &str) -> String {
    let t = s.trim();
    match t.strip_prefix('\'') {
        Some(rest) if rest.starts_with(['=', '+', '-', '@']) => rest.to_string(),
        _ => t.to_string(),
    }
}

fn separator(t: &str) -> char {
    let head: Vec<&str> = t.lines().filter(|l| !l.trim().is_empty()).take(20).collect();
    let score = |c: char| {
        let n = |l: &&str| l.chars().filter(|x| *x == c).count();
        head.iter().filter(|l| n(l) >= 2).count() * 1000 + head.iter().map(|l| n(l)).sum::<usize>()
    };
    let mut best = ',';
    for c in [';', '\t'] {
        if score(c) > score(best) {
            best = c;
        }
    }
    best
}

/// A column name without its unit, currency and punctuation: "Fuel (litres)" is "fuel",
/// "price_per_litre_EUR" "price per litre eur".
fn words(name: &str) -> String {
    let low = name.to_lowercase();
    let mut plain = String::new();
    let mut rest = low.as_str();
    while let Some(i) = rest.find('(') {
        plain.push_str(&rest[..i]);
        plain.push(' ');
        match rest[i..].find(')') {
            Some(j) => rest = &rest[i + j + 1..],
            None => rest = &rest[i + 1..],
        }
    }
    plain.push_str(rest);
    plain.split(|c: char| !(c.is_alphanumeric() || c == '/')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn column(name: &str) -> Option<Column> {
    let w = words(name);
    let all = name.to_lowercase();
    let has = |s: &[&str]| s.iter().any(|x| w.contains(x));
    let starts = |s: &[&str]| s.iter().any(|x| w == *x || w.strip_prefix(x).is_some_and(|r| r.starts_with(' ')));
    if w.is_empty() {
        return None;
    }
    // Worked out by the other app (its own consumption): not a value of the fill.
    if has(&["/100", "l/100", "mpg", "km/l", "verbrauch", "consumption", "verbruik", "consommation", "economy", "average"]) {
        return None;
    }
    Some(if starts(&["vehicle", "fahrzeug", "voertuig", "véhicule", "car", "bike"]) {
        Column::Vehicle
    } else if starts(&["date", "data", "datum", "day", "fuelup date"]) {
        Column::Date
    } else if has(&["odometer", "odo", "mileage", "kilometerstand", "km stand", "kilométrage", "compteur", "tachostand"]) || w == "km" || w == "miles" {
        Column::Odometer
    } else if has(&["oil cost", "ölkosten", "olie kost"]) {
        Column::OilCost
    } else if has(&["oil ml", "öl ml"]) || w == "oil" {
        Column::OilMl
    } else if has(&["ratio"]) {
        Column::Ratio
    } else if has(&["price per kwh", "price/kwh", "cost per kwh", "preis pro kwh", "prijs per kwh", "prix par kwh"]) {
        Column::KwhPrice
    } else if has(&["price per", "price/", "cost per", "cost/", "preis pro", "preis/", "prijs per", "prix par", "prix/", "unit price", "volumeprice", "literpreis", "literprijs", "prix au litre"]) {
        Column::UnitPrice
    } else if has(&["total", "gesamt", "totaal", "betrag", "montant", "amount paid", "kosten", "bedrag"]) || starts(&["cost"]) {
        Column::Total
    } else if starts(&["price", "preis", "prijs", "prix"]) {
        Column::Price
    } else if starts(&["full", "voll", "vol", "plein", "filled up", "full tank", "volgetankt", "vollgetankt"]) && !has(&["volume"]) {
        Column::Full
    } else if starts(&["at home"]) {
        Column::AtHome
    } else if starts(&["kwh", "energy", "energie", "énergie"]) || all.contains("(kwh)") {
        Column::Kwh
    } else if starts(&["litres", "liters", "litre", "liter", "l", "fuel", "volume", "gallons", "gal", "quantity", "menge", "hoeveelheid", "quantité", "kraftstoff", "brandstof", "carburant"]) {
        Column::Amount
    } else if starts(&["station", "city", "place", "location", "tankstelle", "tankstation", "where", "ort", "plaats", "lieu", "gas station"]) {
        Column::Station
    } else if starts(&["notes", "note", "notiz", "notizen", "notities", "opmerking", "remarque", "comment", "comments", "description"]) {
        Column::Notes
    } else {
        return None;
    })
}

/// Whether [text] holds [word] as a word of its own.
fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == word)
}

/// Reads [text]; None when no row names a date and an amount column. [month_first]: how to read
/// 03/04/2025 when the file doesn't settle it.
pub fn read(text: &str, month_first: bool) -> Option<File> {
    let table = cells(text);
    let (head, cols) = table.iter().take(201).enumerate().find_map(|(i, r)| {
        let mut found: HashMap<Column, usize> = HashMap::new();
        for (k, name) in r.iter().enumerate() {
            if let Some(c) = column(name) {
                found.entry(c).or_insert(k);
            }
        }
        (found.contains_key(&Column::Date) && (found.contains_key(&Column::Amount) || found.contains_key(&Column::Kwh))).then_some((i, found))
    })?;
    let names = &table[head];
    // Other sections of the same file (Fuelio writes "## CostCategories" and so on) aren't fills.
    let body: Vec<&Vec<String>> = table[head + 1..].iter().take_while(|r| !r[0].starts_with("##")).collect();
    let at = |r: &[String], c: Column| -> String { cols.get(&c).and_then(|i| r.get(*i)).cloned().unwrap_or_default() };
    let dates: Vec<String> = body.iter().map(|r| at(r, Column::Date)).collect();
    let months = is_month_first(&dates, month_first);
    let mut rows = vec![];
    let mut unreadable = 0;
    for r in &body {
        let date = date(&at(r, Column::Date), months);
        let kwh = number(&at(r, Column::Kwh)).filter(|v| *v > 0.0);
        let amount = kwh.or_else(|| number(&at(r, Column::Amount)).filter(|v| *v > 0.0));
        let (Some(date), Some(amount)) = (date, amount.filter(|a| *a <= 100_000.0)) else {
            unreadable += 1;
            continue;
        };
        rows.push(Row {
            vehicle: at(r, Column::Vehicle),
            date,
            odometer: number(&at(r, Column::Odometer)).filter(|v| *v > 0.0 && *v < 10_000_000.0),
            amount,
            electric: kwh.is_some(),
            unit_price: money(&at(r, if kwh.is_some() { Column::KwhPrice } else { Column::UnitPrice })),
            total: money(&at(r, Column::Total)),
            price: money(&at(r, Column::Price)),
            full: yes(&at(r, Column::Full)).unwrap_or(true),
            ratio: number(at(r, Column::Ratio).split(':').next().unwrap_or("")).map(|v| v as i32).filter(|v| (10..=200).contains(v)),
            oil_ml: number(&at(r, Column::OilMl)).filter(|v| *v > 0.0 && *v < 100_000.0),
            oil_cost: money(&at(r, Column::OilCost)),
            station: at(r, Column::Station).chars().take(60).collect(),
            notes: at(r, Column::Notes).chars().take(1000).collect(),
            at_home: yes(&at(r, Column::AtHome)),
        });
    }
    let name_of = |c: Column| cols.get(&c).map(|i| names[*i].to_lowercase()).unwrap_or_default();
    let (odo, vol) = (name_of(Column::Odometer), name_of(Column::Amount));
    let mut vehicles: Vec<String> = vec![];
    for r in &rows {
        if !r.vehicle.is_empty() && !vehicles.contains(&r.vehicle) {
            vehicles.push(r.vehicle.clone());
        }
    }
    Some(File {
        unreadable,
        miles: if has_word(&odo, "mi") || has_word(&odo, "miles") {
            Some(true)
        } else if odo.contains("km") || odo.contains("kilom") {
            Some(false)
        } else {
            None
        },
        volume: if has_word(&vol, "uk") || vol.contains("imp") {
            Some(Volume::UkGallon)
        } else if vol.contains("gal") {
            Some(Volume::UsGallon)
        } else if vol.contains("lit") || has_word(&vol, "l") {
            Some(Volume::Litre)
        } else {
            None
        },
        plain_price: cols.contains_key(&Column::Price) && !cols.contains_key(&Column::Total) && !cols.contains_key(&Column::UnitPrice) && rows.iter().any(|r| r.price.is_some()),
        vehicles,
        rows,
    })
}

/// The number in a cell ("€ 1,85", "4.2 L").
fn number(s: &str) -> Option<f64> {
    parse_number(&s.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-')).collect::<String>())
}

fn money(s: &str) -> Option<f64> {
    number(s).filter(|v| *v >= 0.0 && *v < 10_000_000.0)
}

fn yes(s: &str) -> Option<bool> {
    match s.to_lowercase().as_str() {
        "1" | "true" | "yes" | "y" | "x" | "ja" | "j" | "oui" | "full" | "voll" | "vol" | "plein" => Some(true),
        "0" | "false" | "no" | "n" | "nein" | "nee" | "non" | "partial" | "teilweise" | "deels" | "partiel" => Some(false),
        _ => None,
    }
}

/// Three groups of digits split by `.`, `/` or `-` at the start of [s], each at most as long as in
/// [max]; anything after them (a time) has to start with something that isn't a digit.
fn three(s: &str, max: [usize; 3]) -> Option<([u32; 3], [usize; 3])> {
    let mut rest = s.trim();
    let mut out = [0u32; 3];
    let mut len = [0usize; 3];
    for i in 0..3 {
        let n = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
        if n == 0 || n > max[i] {
            return None;
        }
        out[i] = rest[..n].parse().ok()?;
        len[i] = n;
        rest = &rest[n..];
        if i < 2 {
            rest = rest.strip_prefix(['.', '/', '-'])?;
        }
    }
    Some((out, len))
}

fn numeric(s: &str) -> Option<[u32; 3]> {
    three(s, [2, 2, 4]).filter(|(_, len)| len[2] >= 2).map(|(v, _)| v)
}

/// 25/12 can only be day first and 12/25 month first: one such date settles the whole file.
fn is_month_first(dates: &[String], month_first: bool) -> bool {
    let m: Vec<([u32; 3], bool)> = dates.iter().filter_map(|d| numeric(d).map(|v| (v, d.contains('.')))).collect();
    if m.iter().any(|(v, _)| v[0] > 12) {
        false
    } else if m.iter().any(|(v, _)| v[1] > 12) {
        true
    } else if m.iter().any(|(_, dot)| *dot) {
        false
    } else {
        month_first
    }
}

fn date(s: &str, month_first: bool) -> Option<Date> {
    let (y, m, d) = match three(s, [4, 2, 2]).filter(|(_, len)| len[0] == 4) {
        Some((v, _)) => (v[0], v[1], v[2]),
        None => {
            let [a, b, c] = numeric(s)?;
            let year = if c < 100 { 2000 + c } else { c };
            if month_first { (year, a, b) } else { (year, b, a) }
        }
    };
    Date::new(y as i32, m, d).filter(|d| (1900..=2200).contains(&d.y))
}

// ---------------------------------------------------------------- what would be added

/// The file names more than one vehicle: each line goes to the vehicle of that name, and lines of
/// others stay out.
pub fn by_name(f: &File) -> bool {
    f.vehicles.len() > 1
}

/// The likely meaning of a plain "Price" column: a litre costs a few coins, a tank more.
pub fn looks_like_total(f: &File) -> bool {
    let mut prices: Vec<f64> = f.rows.iter().filter_map(|r| r.price).filter(|p| *p > 0.0).collect();
    prices.sort_by(f64::total_cmp);
    !prices.is_empty() && prices[prices.len() / 2] > 4.0
}

pub fn plan(f: &File, data: &AppData, o: &Options) -> Plan {
    let names: HashMap<String, &crate::data::model::Vehicle> = data.vehicles.iter().map(|v| (v.name.trim().to_lowercase(), v)).collect();
    let mut seen: HashMap<(String, String), Vec<(f64, Option<f64>)>> = HashMap::new();
    for e in &data.fuel {
        seen.entry((e.vehicle_id.clone(), e.date.clone())).or_default().push((e.litres, e.odometer));
    }
    let named = by_name(f);
    let mut p = Plan { add: vec![], already: 0, other_vehicle: 0 };
    for r in &f.rows {
        let v = if named { names.get(&r.vehicle.to_lowercase()).copied() } else { data.vehicle(&o.vehicle_id) };
        let Some(v) = v else {
            p.other_vehicle += 1;
            continue;
        };
        // Kilowatt-hours have no gallons; an electric vehicle's amounts are always kWh.
        let unit = if r.electric || v.is_electric() { 1.0 } else { o.volume.litres() };
        let per_unit = r.unit_price.or(r.price.filter(|_| !o.price_is_total));
        let total = r.total.or(r.price.filter(|_| o.price_is_total)).or(per_unit.map(|x| x * r.amount));
        let e = FuelEntry {
            id: new_id(),
            vehicle_id: v.id.clone(),
            date: r.date.iso(),
            odometer: r.odometer.map(|x| if o.miles { x * KM_PER_MILE } else { x }),
            litres: r.amount * unit,
            price_per_litre: per_unit.or(total.map(|x| x / r.amount)).map(|x| x / unit),
            total,
            station: r.station.clone(),
            full_tank: r.full,
            premix_ratio: r.ratio,
            oil_ml: r.oil_ml,
            oil_cost: r.oil_cost,
            notes: r.notes.clone(),
            at_home: r.at_home,
        };
        let same = seen.entry((v.id.clone(), e.date.clone())).or_default();
        // The same day, amount and odometer: already in the log (or twice in the file).
        if same.iter().any(|(l, km)| (l - e.litres).abs() < 0.01 && near(*km, e.odometer)) {
            p.already += 1;
            continue;
        }
        same.push((e.litres, e.odometer));
        p.add.push(e);
    }
    p
}

fn near(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() < 0.6,
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// The Android app's cases (CsvImportTest.kt).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::backup::{csv, CsvLog};
    use crate::data::model::{EngineType, Vehicle};

    fn vehicles() -> Vec<Vehicle> {
        vec![
            Vehicle { id: "v1".into(), name: "City car".into(), engine: EngineType::FourStroke, ..Default::default() },
            Vehicle { id: "v2".into(), name: "Scooter".into(), engine: EngineType::Electric, ..Default::default() },
        ]
    }
    fn data(n: usize) -> AppData {
        AppData { vehicles: vehicles().into_iter().take(n).collect(), ..AppData::new() }
    }
    fn opt() -> Options {
        Options { vehicle_id: "v1".into(), miles: false, volume: Volume::Litre, price_is_total: false }
    }
    fn close(a: Option<f64>, b: f64) {
        assert!(a.is_some_and(|a| (a - b).abs() < 1e-6), "{a:?} != {b}");
    }

    #[test]
    fn own_export_comes_back_unchanged() {
        let mut d = data(2);
        let e = |id: &str, v: &str, date: &str, odo: Option<f64>, l: f64| FuelEntry { id: id.into(), vehicle_id: v.into(), date: date.into(), odometer: odo, litres: l, full_tank: true, ..Default::default() };
        d.fuel = vec![
            FuelEntry { price_per_litre: Some(1.7), total: Some(53.55), station: "Shell, north".into(), notes: "=1+1 \"cold\"".into(), ..e("a", "v1", "2026-03-01", Some(1000.0), 31.5) },
            FuelEntry { full_tank: false, ..e("b", "v1", "2026-03-20", None, 10.0) },
            FuelEntry { price_per_litre: Some(0.3), total: Some(0.72), at_home: Some(true), ..e("c", "v2", "2026-04-02", Some(420.0), 2.4) },
        ];
        let f = read(&csv(&d, CsvLog::Fuel, "EUR"), false).unwrap();
        assert_eq!(f.unreadable, 0);
        assert_eq!(f.miles, Some(false));
        let empty = AppData { fuel: vec![], ..d.clone() };
        let strip = |v: &[FuelEntry]| v.iter().map(|x| FuelEntry { id: String::new(), ..x.clone() }).collect::<Vec<_>>();
        assert_eq!(strip(&plan(&f, &empty, &opt()).add), strip(&d.fuel));
        // And a second time nothing is added twice.
        let again = plan(&f, &d, &opt());
        assert_eq!((again.add.len(), again.already), (0, 3));
    }

    #[test]
    fn semicolons_commas_and_day_first() {
        let f = read("Datum;Kilometerstand;Liter;Preis pro Liter;Betrag\n03.04.2025;12.345,5;40,02;1,799;71,99\n", true).unwrap();
        let p = plan(&f, &data(1), &opt());
        let [e] = &p.add[..] else { panic!() };
        assert_eq!(e.date, "2025-04-03");
        close(e.odometer, 12345.5);
        close(Some(e.litres), 40.02);
        close(e.price_per_litre, 1.799);
        close(e.total, 71.99);
        assert!(e.full_tank);
    }

    #[test]
    fn one_date_settles_the_order() {
        let first = |s: &str, us: bool| read(s, us).unwrap().rows[0].date.iso();
        assert_eq!(first("date,odo,litres\n04/03/2025,1,5\n04/25/2025,2,5\n", false), "2025-04-03");
        assert_eq!(first("date,odo,litres\n04/03/2025,1,5\n25/04/2025,2,5\n", false), "2025-03-04");
        assert_eq!(first("date,odo,litres\n04/03/2025,1,5\n", true), "2025-04-03");
    }

    #[test]
    fn other_sections_around_the_log() {
        let text = "\"## Vehicle\"\n\"Name\",\"Description\"\n\"Car\",\"\"\n\"## Log\"\n\"Data\",\"Odo (km)\",\"Fuel (litres)\",\"Full\",\"Price (optional)\",\"l/100km (optional)\",\"City (optional)\",\"Notes (optional)\"\n\"2024-05-02 10:15\",\"500\",\"35.2\",\"1\",\"60.5\",\"6.1\",\"Ghent\",\"\"\n\"2024-05-20\",\"900\",\"20\",\"0\",\"35\",\"0\",\"\",\"\"\n\"## CostCategories\"\n\"1\",\"Service\"\n";
        let f = read(text, false).unwrap();
        assert_eq!((f.rows.len(), f.unreadable), (2, 0));
        assert!(f.plain_price && looks_like_total(&f));
        let p = plan(&f, &data(1), &Options { price_is_total: true, ..opt() });
        close(p.add[0].total, 60.5);
        close(p.add[0].price_per_litre, 60.5 / 35.2);
        assert_eq!(p.add[0].station, "Ghent");
        assert!(!p.add[1].full_tank);
    }

    #[test]
    fn miles_and_gallons() {
        let f = read("Date,Odometer (mi),Gallons,Price per gallon\n2025-01-02,100,10,3.5\n", false).unwrap();
        assert_eq!((f.miles, f.volume), (Some(true), Some(Volume::UsGallon)));
        let p = plan(&f, &data(1), &Options { miles: true, volume: Volume::UsGallon, ..opt() });
        close(p.add[0].odometer, 160.9344);
        close(Some(p.add[0].litres), 37.85411784);
        close(p.add[0].total, 35.0);
        close(p.add[0].price_per_litre, 3.5 / LITRES_PER_US_GAL);
    }

    #[test]
    fn several_vehicles_go_by_name() {
        let f = read("vehicle,date,litres\nCity car,2025-01-02,10\nOld van,2025-01-03,50\n", false).unwrap();
        let p = plan(&f, &data(2), &opt());
        assert_eq!(p.add.iter().map(|e| e.vehicle_id.as_str()).collect::<Vec<_>>(), ["v1"]);
        assert_eq!(p.other_vehicle, 1);
    }

    #[test]
    fn not_a_fuel_log() {
        assert!(read("hello", false).is_none());
        assert!(read("", false).is_none());
        assert!(read("name,brand,price\nPlug,NGK,5\n", false).is_none());
        let f = read("date,litres\nsoon,5\n2025-02-30,5\n2025-02-03,\n2025-02-03,-4\n", false).unwrap();
        assert_eq!((f.rows.len(), f.unreadable), (0, 4));
        // Broken input of any kind is only "not a log", never a crash.
        for s in ["\"", "(", ")(", "date,(kwh\n1,2", "date;l\n\u{feff};;\n", "date,l\n1.1.99999,3\n9999999999-1-1,3\n"] {
            let _ = read(s, false);
        }
    }

    #[test]
    fn charges_from_another_app() {
        let f = read("Date;Energy (kWh);Cost\n2026-05-01;2,4;0,72\n", false).unwrap();
        assert!(f.rows[0].electric);
        let p = plan(&f, &data(2), &Options { vehicle_id: "v2".into(), volume: Volume::UsGallon, ..opt() });
        close(Some(p.add[0].litres), 2.4);
        close(p.add[0].price_per_litre, 0.3);
    }
}
