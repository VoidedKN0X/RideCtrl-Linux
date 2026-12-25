// SPDX-License-Identifier: GPL-3.0-only
//! Backup files (Backup.kt), the same files as the Android app makes, so they move between the
//! two: a zip with `ridectrl.json` (every log plus the units) and `photos/`. An encrypted backup is
//! that zip sealed with AES-256-GCM, its key made from the password with PBKDF2-HMAC-SHA256
//! (600,000 rounds, random salt):
//!
//!     "RIDECTRL-ENC1" | salt (16) | IV (12) | ciphertext + tag
//!
//! And the CSV export for spreadsheets: one file per log, every vehicle, plain metric units.

use std::collections::{HashMap, HashSet};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::data::model::AppData;
use crate::data::photos;
use crate::data::settings::{DistanceUnit, Settings, TempUnit, VolumeUnit};
use crate::data::zip;

const MAGIC: &[u8] = b"RIDECTRL-ENC1";
const ITERATIONS: u32 = 600_000;
pub const MAX_BYTES: u64 = 1_000_000_000;
/// Unpacked size limits, so a small file that unpacks to gigabytes is refused.
const MAX_JSON_BYTES: usize = 64 * 1024 * 1024;
const MAX_PHOTO_BYTES: usize = 64 * 1024 * 1024;
/// 2: adds the jetting log, tyre log and pre-ride checklists.
pub const FORMAT: i32 = 2;
pub const MIN_PASSWORD: usize = 8;

/// What a backup file holds besides the photos: every log, plus the unit settings.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Manifest {
    pub app: String,
    pub format: i32,
    pub created: i64,
    pub data: AppData,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warn_days: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warn_km: Option<f64>,
}

impl Default for Manifest {
    fn default() -> Self {
        Manifest { app: "RideCtrl".into(), format: FORMAT, created: 0, data: AppData::new(), distance: None, volume: None, temperature: None, currency: None, warn_days: None, warn_km: None }
    }
}

impl Manifest {
    pub fn apply_to(&self, s: &mut Settings) {
        if let Some(u) = self.distance.as_deref().and_then(DistanceUnit::from_name) {
            s.distance = u;
        }
        if let Some(u) = self.volume.as_deref().and_then(VolumeUnit::from_name) {
            s.volume = u;
        }
        if let Some(u) = self.temperature.as_deref().and_then(TempUnit::from_name) {
            s.temperature = u;
        }
        if let Some(c) = self.currency.as_ref().filter(|c| c.len() == 3) {
            s.currency = c.clone();
        }
        if let Some(d) = self.warn_days {
            s.warn_days = d;
        }
        if let Some(k) = self.warn_km {
            s.warn_km = k;
        }
    }

    /// How many log entries it holds (the restore question).
    pub fn entry_count(&self) -> usize {
        let d = &self.data;
        d.fuel.len() + d.services.len() + d.mods.len() + d.temps.len() + d.odometer.len() + d.jetting.len() + d.tyres.len() + d.checks.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BackupError {
    NotABackup,
    Newer,
    Damaged,
    WrongPassword,
    NeedsPassword,
    TooBig,
    WriteFailed,
}

/// A read backup, checked and ready to restore: the manifest and its photos (name to bytes).
pub struct ReadBackup {
    pub manifest: Manifest,
    pub photos: HashMap<String, Vec<u8>>,
}

fn key(password: &str, salt: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), salt, ITERATIONS, &mut out);
    out
}

pub fn encrypt(plain: &[u8], password: &str) -> Option<Vec<u8>> {
    let mut salt = [0u8; 16];
    let mut iv = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut iv);
    let k = key(password, &salt);
    let c = aes_gcm::Aes256Gcm::new_from_slice(&k).ok()?;
    let nonce = aes_gcm::Nonce::try_from(&iv[..]).ok()?;
    let sealed = c.encrypt(&nonce, Payload { msg: plain, aad: MAGIC }).ok()?;
    let mut out = Vec::with_capacity(MAGIC.len() + 28 + sealed.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&iv);
    out.extend_from_slice(&sealed);
    Some(out)
}

pub fn decrypt(bytes: &[u8], password: &str) -> Result<Vec<u8>, BackupError> {
    let header = MAGIC.len() + 16 + 12;
    if bytes.len() <= header + 16 {
        return Err(BackupError::Damaged);
    }
    let salt = &bytes[MAGIC.len()..MAGIC.len() + 16];
    let iv = &bytes[MAGIC.len() + 16..header];
    let k = key(password, salt);
    let c = aes_gcm::Aes256Gcm::new_from_slice(&k).map_err(|_| BackupError::Damaged)?;
    let nonce = aes_gcm::Nonce::try_from(iv).map_err(|_| BackupError::Damaged)?;
    // A wrong password and a damaged file look the same to GCM.
    c.decrypt(&nonce, Payload { msg: &bytes[header..], aad: MAGIC }).map_err(|_| BackupError::WrongPassword)
}

/// True when the file starts like an encrypted backup.
pub fn is_encrypted(bytes: &[u8]) -> bool {
    bytes.len() > MAGIC.len() && bytes.starts_with(MAGIC)
}

/// Makes a backup of [data] (photos read and decrypted from storage). With a password, the
/// encrypted kind.
///
/// Also says how many photos couldn't be read and so aren't in it: restoring it would lose them.
pub fn build(data: &AppData, settings: &Settings, password: Option<&str>) -> Result<(Vec<u8>, usize), BackupError> {
    let manifest = Manifest {
        app: "RideCtrl".into(),
        format: FORMAT,
        created: crate::data::date::now_ms(),
        data: data.clone(),
        distance: Some(settings.distance.name().into()),
        volume: Some(settings.volume.name().into()),
        temperature: Some(settings.temperature.name().into()),
        currency: Some(settings.currency.clone()),
        warn_days: Some(settings.warn_days),
        warn_km: Some(settings.warn_km),
    };
    let mut z = zip::Writer::new();
    z.add("ridectrl.json", &serde_json::to_vec(&manifest).map_err(|_| BackupError::WriteFailed)?, true);
    let mut missing = 0;
    for name in data.photo_names() {
        let bytes = if photos::safe_name(&name) { photos::read(&name) } else { None };
        match bytes {
            Some(bytes) => z.add(&format!("photos/{name}"), &bytes, false),
            None => missing += 1,
        }
    }
    let zipped = z.finish();
    match password {
        None => Ok((zipped, missing)),
        Some(pw) => encrypt(&zipped, pw).map(|b| (b, missing)).ok_or(BackupError::WriteFailed),
    }
}

/// A backup RideCtrl itself wrote always passes: every id is unique within its list and every
/// photo is one of our own file names.
fn consistent(d: &AppData) -> bool {
    fn unique<'a>(ids: impl Iterator<Item = &'a String>) -> bool {
        let mut seen = HashSet::new();
        ids.into_iter().all(|i| seen.insert(i))
    }
    unique(d.vehicles.iter().map(|x| &x.id))
        && unique(d.fuel.iter().map(|x| &x.id))
        && unique(d.odometer.iter().map(|x| &x.id))
        && unique(d.trips.iter().map(|x| &x.id))
        && unique(d.service_items.iter().map(|x| &x.id))
        && unique(d.services.iter().map(|x| &x.id))
        && unique(d.parts.iter().map(|x| &x.id))
        && unique(d.mods.iter().map(|x| &x.id))
        && unique(d.temps.iter().map(|x| &x.id))
        && unique(d.docs.iter().map(|x| &x.id))
        && unique(d.notes.iter().map(|x| &x.id))
        && unique(d.jetting.iter().map(|x| &x.id))
        && unique(d.tyres.iter().map(|x| &x.id))
        && unique(d.checklist.iter().map(|x| &x.id))
        && unique(d.checks.iter().map(|x| &x.id))
        && d.photo_names().iter().all(|n| photos::safe_name(n))
}

/// Checks and reads a whole backup; nothing on the phone changes here.
pub fn read(bytes: &[u8], password: Option<&str>) -> Result<ReadBackup, BackupError> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(BackupError::TooBig);
    }
    let decrypted;
    let zip_bytes: &[u8] = if is_encrypted(bytes) {
        let Some(pw) = password else { return Err(BackupError::NeedsPassword) };
        decrypted = decrypt(bytes, pw)?;
        &decrypted
    } else {
        bytes
    };
    let entries = zip::entries(zip_bytes).map_err(|e| match e {
        zip::ZipError::NotZip => BackupError::NotABackup,
        zip::ZipError::TooBig => BackupError::TooBig,
        zip::ZipError::Damaged => BackupError::Damaged,
    })?;
    let mut manifest: Option<Manifest> = None;
    let mut photos = HashMap::new();
    let mut unpacked: u64 = 0;
    for e in &entries {
        if e.name == "ridectrl.json" {
            let raw = zip::read(zip_bytes, e, MAX_JSON_BYTES).map_err(|err| if err == zip::ZipError::TooBig { BackupError::TooBig } else { BackupError::NotABackup })?;
            unpacked += raw.len() as u64;
            manifest = Some(serde_json::from_slice(&raw).map_err(|_| BackupError::NotABackup)?);
        } else if let Some(name) = e.name.strip_prefix("photos/")
            && photos::safe_name(name) {
                let raw = zip::read(zip_bytes, e, MAX_PHOTO_BYTES).map_err(|err| if err == zip::ZipError::TooBig { BackupError::TooBig } else { BackupError::Damaged })?;
                unpacked += raw.len() as u64;
                photos.insert(name.to_string(), raw);
            }
        if unpacked > MAX_BYTES {
            return Err(BackupError::TooBig);
        }
    }
    let m = manifest.ok_or(BackupError::NotABackup)?;
    if m.app != "RideCtrl" {
        return Err(BackupError::NotABackup);
    }
    if m.format > FORMAT {
        return Err(BackupError::Newer);
    }
    if !consistent(&m.data) {
        return Err(BackupError::Damaged);
    }
    Ok(ReadBackup { manifest: m, photos })
}

// ---------------------------------------------------------------- CSV

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CsvLog {
    Fuel,
    Services,
    Parts,
    Temperatures,
}

/// A spreadsheet treats a cell that starts with `=`, `+`, `-` or `@` as a formula; such text gets a
/// leading apostrophe. Plain numbers (`-5`, `+3.2`) stay as they are.
pub fn neutralise(text: &str) -> String {
    let Some(first) = text.chars().next() else { return String::new() };
    let plain_number = || {
        let t = text.strip_prefix(['+', '-']).unwrap_or(text);
        let (mantissa, exp) = match t.find(['e', 'E']) {
            Some(i) => (&t[..i], Some(&t[i + 1..])),
            None => (t, None),
        };
        let mut parts = mantissa.splitn(2, ['.', ',']);
        let int = parts.next().unwrap_or("");
        let frac = parts.next();
        let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
        digits(int) && frac.is_none_or(digits) && exp.is_none_or(|e| digits(e.strip_prefix(['+', '-']).unwrap_or(e)))
    };
    let risky = match first {
        '=' | '@' | '\t' | '\r' => true,
        '+' | '-' => !plain_number(),
        _ => false,
    };
    if risky { format!("'{text}") } else { text.to_string() }
}

/// One CSV cell: in quotes (with `"` doubled) when it holds a comma, a quote or a line break.
pub fn quote(text: &str) -> String {
    if text.chars().any(|c| matches!(c, ',' | '"' | '\n' | '\r')) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_string() }
}

pub enum Cell {
    Text(String),
    Num(Option<f64>),
    Int(Option<i64>),
    Bool(bool),
}

fn cell(c: &Cell) -> String {
    let s = match c {
        Cell::Text(t) => neutralise(t),
        Cell::Num(None) | Cell::Int(None) => String::new(),
        Cell::Num(Some(v)) => {
            if v % 1.0 == 0.0 && v.abs() < 1e15 {
                format!("{}", *v as i64)
            } else {
                // Kotlin's Double.toString.
                let s = format!("{v}");
                if s.contains('.') || s.contains('e') { s } else { format!("{s}.0") }
            }
        }
        Cell::Int(Some(v)) => v.to_string(),
        Cell::Bool(b) => b.to_string(),
    };
    quote(&s)
}

fn row(cells: &[Cell]) -> String {
    let mut s = cells.iter().map(cell).collect::<Vec<_>>().join(",");
    s.push('\n');
    s
}

fn txt(s: &str) -> Cell {
    Cell::Text(s.to_string())
}

/// ISO-8601 instant like java.time.Instant.toString (UTC, "Z").
fn instant(ms: i64) -> String {
    let d = crate::data::date::Date::from_epoch_day(ms.div_euclid(86_400_000));
    let rest = ms.rem_euclid(86_400_000);
    let (h, m, s, milli) = (rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60, rest % 1000);
    if milli == 0 { format!("{}T{h:02}:{m:02}:{s:02}Z", d.iso()) } else { format!("{}T{h:02}:{m:02}:{s:02}.{milli:03}Z", d.iso()) }
}

pub fn csv(data: &AppData, log: CsvLog, currency: &str) -> String {
    let names: HashMap<&str, &str> = data.vehicles.iter().map(|v| (v.id.as_str(), v.name.as_str())).collect();
    let vname = |id: &str| txt(names.get(id).copied().unwrap_or(""));
    let mut sb = String::new();
    match log {
        CsvLog::Fuel => {
            sb += &row(&[
                txt("vehicle"),
                txt("date"),
                txt("odometer_km"),
                txt("litres"),
                txt(&format!("price_per_litre_{currency}")),
                txt(&format!("total_{currency}")),
                txt("full_tank"),
                txt("premix_ratio"),
                txt("oil_ml"),
                txt(&format!("oil_cost_{currency}")),
                txt("station"),
                txt("notes"),
                txt("kwh"),
                txt(&format!("price_per_kwh_{currency}")),
                txt("at_home"),
            ]);
            let electric: HashSet<&str> = data.vehicles.iter().filter(|v| v.is_electric()).map(|v| v.id.as_str()).collect();
            let mut list: Vec<_> = data.fuel.iter().collect();
            list.sort_by(|a, b| a.date.cmp(&b.date));
            for f in list {
                let ev = electric.contains(f.vehicle_id.as_str());
                let only = |v: Option<f64>, on: bool| Cell::Num(v.filter(|_| on));
                sb += &row(&[
                    vname(&f.vehicle_id),
                    txt(&f.date),
                    Cell::Num(f.odometer),
                    only(Some(f.litres), !ev),
                    only(f.price_per_litre, !ev),
                    Cell::Num(f.total),
                    Cell::Bool(f.full_tank),
                    f.premix_ratio.map(|r| txt(&format!("{r}:1"))).unwrap_or(Cell::Int(None)),
                    Cell::Num(f.oil_ml),
                    Cell::Num(f.oil_cost),
                    txt(&f.station),
                    txt(&f.notes),
                    only(Some(f.litres), ev),
                    only(f.price_per_litre, ev),
                    f.at_home.map(Cell::Bool).unwrap_or(Cell::Int(None)),
                ]);
            }
        }
        CsvLog::Services => {
            let items: HashMap<&str, &str> = data.service_items.iter().map(|i| (i.id.as_str(), i.name.as_str())).collect();
            let parts: HashMap<&str, &str> = data.parts.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
            sb += &row(&[
                txt("vehicle"),
                txt("date"),
                txt("odometer_km"),
                txt("items"),
                txt("inventory_parts"),
                txt(&format!("inventory_parts_cost_{currency}")),
                txt(&format!("other_parts_cost_{currency}")),
                txt(&format!("labour_{currency}")),
                txt("done_by"),
                txt("shop"),
                txt("notes"),
            ]);
            let mut list: Vec<_> = data.services.iter().collect();
            list.sort_by(|a, b| a.date.cmp(&b.date));
            for s in list {
                sb += &row(&[
                    vname(&s.vehicle_id),
                    txt(&s.date),
                    Cell::Num(s.odometer),
                    txt(&s.item_ids.iter().filter_map(|i| items.get(i.as_str()).copied()).collect::<Vec<_>>().join("; ")),
                    txt(&s.parts.iter().map(|u| format!("{} x{}", parts.get(u.part_id.as_str()).copied().unwrap_or("?"), u.quantity)).collect::<Vec<_>>().join("; ")),
                    Cell::Num(Some(crate::data::stats::parts_cost(data, &s.parts))),
                    Cell::Num(s.other_parts_cost),
                    Cell::Num(s.labour_cost),
                    txt(if s.done_by == crate::data::model::DoneBy::Shop { "shop" } else { "me" }),
                    txt(&s.shop),
                    txt(&s.notes),
                ]);
            }
        }
        CsvLog::Parts => {
            sb += &row(&[txt("name"), txt("brand"), txt("part_number"), txt("where_bought"), txt(&format!("price_{currency}")), txt("in_stock"), txt("low_stock_at"), txt("fits"), txt("notes")]);
            let mut list: Vec<_> = data.parts.iter().collect();
            list.sort_by_key(|p| p.name.to_lowercase());
            for p in list {
                sb += &row(&[
                    txt(&p.name),
                    txt(&p.brand),
                    txt(&p.part_number),
                    txt(&p.where_bought),
                    Cell::Num(p.price),
                    Cell::Int(Some(p.quantity as i64)),
                    Cell::Int(p.low_stock_at.map(|x| x as i64)),
                    txt(&p.vehicle_ids.iter().filter_map(|i| names.get(i.as_str()).copied()).collect::<Vec<_>>().join("; ")),
                    txt(&p.notes),
                ]);
            }
        }
        CsvLog::Temperatures => {
            sb += &row(&[txt("vehicle"), txt("time"), txt("temp_c"), txt("odometer_km"), txt("ambient_c"), txt("ride_type"), txt("setup"), txt("notes")]);
            let mut list: Vec<_> = data.temps.iter().collect();
            list.sort_by_key(|t| t.time);
            for t in list {
                sb += &row(&[vname(&t.vehicle_id), txt(&instant(t.time)), Cell::Num(Some(t.temp_c)), Cell::Num(t.odometer), Cell::Num(t.ambient_c), txt(t.ride_type.key()), txt(&t.setup), txt(&t.notes)]);
            }
        }
    }
    sb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_cells() {
        assert_eq!(neutralise("=SUM(A1)"), "'=SUM(A1)");
        assert_eq!(neutralise("-5"), "-5");
        assert_eq!(neutralise("+3.2"), "+3.2");
        assert_eq!(neutralise("-0,5"), "-0,5");
        assert_eq!(neutralise("1.0E-4"), "1.0E-4");
        assert_eq!(neutralise("-x"), "'-x");
        assert_eq!(neutralise("@me"), "'@me");
        assert_eq!(neutralise("plain"), "plain");
        assert_eq!(quote("a,b"), "\"a,b\"");
        assert_eq!(quote("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(instant(0), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn encryption() {
        let e = encrypt(b"hello zip", "password1").unwrap();
        assert!(is_encrypted(&e));
        assert_eq!(decrypt(&e, "password1").unwrap(), b"hello zip");
        assert_eq!(decrypt(&e, "wrong-one"), Err(BackupError::WrongPassword));
    }

    /// A backup RideCtrl for Android 0.15.0 wrote, with fills and charges: read and written again
    /// it holds the same, and its fuel CSV is the same text.
    #[test]
    fn android_charges() {
        let got = read(include_bytes!("../../tests/data/android-0.15.0.zip"), None).unwrap();
        let d = got.manifest.data;
        assert!(d.vehicles[1].is_electric() && !d.vehicles[0].is_electric());
        assert_eq!(d.fuel.iter().map(|e| e.at_home).collect::<Vec<_>>(), [None, None, Some(true), Some(false), Some(true), None]);
        let again = read(&build(&d, &Settings::default(), None).unwrap().0, None).unwrap();
        assert_eq!(again.manifest.data, d);
        assert_eq!(csv(&d, CsvLog::Fuel, "EUR"), include_str!("../../tests/data/android-0.15.0.csv"));
        if let Ok(dir) = std::env::var("RIDE_INTEROP") {
            let dir = std::path::PathBuf::from(dir);
            assert_eq!(read(&std::fs::read(dir.join("android.ridectrl")).unwrap(), Some("password1")).unwrap().manifest.data, d);
            std::fs::write(dir.join("linux.zip"), build(&d, &Settings::default(), None).unwrap().0).unwrap();
            std::fs::write(dir.join("linux.ridectrl"), build(&d, &Settings::default(), Some("password1")).unwrap().0).unwrap();
            std::fs::write(dir.join("linux.csv"), csv(&d, CsvLog::Fuel, "EUR")).unwrap();
        }
    }

    /// Backups from before charges were known: nothing said about where, and written without it.
    #[test]
    fn old_backup_without_charges() {
        let e: crate::data::model::FuelEntry = serde_json::from_str(r#"{"id":"a","vehicleId":"v1","date":"2026-03-01","litres":31.5}"#).unwrap();
        assert_eq!(e.at_home, None);
        assert!(!serde_json::to_string(&e).unwrap().contains("atHome"));
    }

    #[test]
    fn read_back() {
        let mut d = AppData::new();
        d.vehicles.push(crate::data::model::Vehicle { id: "v".into(), name: "Booster".into(), ..Default::default() });
        let m = Manifest { created: 1, data: d, distance: Some("MI".into()), ..Default::default() };
        let mut z = zip::Writer::new();
        z.add("ridectrl.json", &serde_json::to_vec(&m).unwrap(), true);
        let bytes = z.finish();
        let r = read(&bytes, None).unwrap();
        assert_eq!(r.manifest.data.vehicles[0].name, "Booster");
        let mut s = Settings::default();
        r.manifest.apply_to(&mut s);
        assert_eq!(s.distance, DistanceUnit::Mi);
        let enc = encrypt(&bytes, "password1").unwrap();
        assert!(matches!(read(&enc, None), Err(BackupError::NeedsPassword)));
        assert!(read(&enc, Some("password1")).is_ok());
        assert!(read(b"PK\x03\x04 nope", None).is_err());
        let newer = Manifest { format: 3, ..Default::default() };
        let mut z = zip::Writer::new();
        z.add("ridectrl.json", &serde_json::to_vec(&newer).unwrap(), true);
        assert!(matches!(read(&z.finish(), None), Err(BackupError::Newer)));
    }
}
