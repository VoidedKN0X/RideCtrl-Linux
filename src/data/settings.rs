// SPDX-License-Identifier: GPL-3.0-only
//! RideCtrl's settings (AppSettings.kt), in ~/.config/ridectrl/settings.json. The enum values are
//! the Android app's names, so backups carry the units between the two. Settings are not
//! encrypted (as on Android): units, currency and reminder options.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::intact::{self, State};
use crate::data::paths;

/// Distance unit for odometers, intervals and trips. Everything is stored in km.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DistanceUnit {
    #[default]
    Km,
    Mi,
}

/// Fuel volume unit. Everything is stored in litres.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VolumeUnit {
    #[default]
    Litre,
    UsGallon,
    UkGallon,
}

/// Temperature unit. Everything is stored in °C.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TempUnit {
    #[default]
    Celsius,
    Fahrenheit,
}

/// How often the automatic backup runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AutoBackupEvery {
    #[default]
    Off,
    Daily,
    Weekly,
}

impl AutoBackupEvery {
    pub const ALL: [AutoBackupEvery; 3] = [AutoBackupEvery::Off, AutoBackupEvery::Daily, AutoBackupEvery::Weekly];
    pub fn days(self) -> i64 {
        match self {
            AutoBackupEvery::Off => 0,
            AutoBackupEvery::Daily => 1,
            AutoBackupEvery::Weekly => 7,
        }
    }
}

impl DistanceUnit {
    pub fn name(self) -> &'static str {
        match self {
            DistanceUnit::Km => "KM",
            DistanceUnit::Mi => "MI",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        [DistanceUnit::Km, DistanceUnit::Mi].into_iter().find(|u| u.name() == s)
    }
}

impl VolumeUnit {
    pub fn name(self) -> &'static str {
        match self {
            VolumeUnit::Litre => "LITRE",
            VolumeUnit::UsGallon => "US_GALLON",
            VolumeUnit::UkGallon => "UK_GALLON",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        [VolumeUnit::Litre, VolumeUnit::UsGallon, VolumeUnit::UkGallon].into_iter().find(|u| u.name() == s)
    }
}

impl TempUnit {
    pub fn name(self) -> &'static str {
        match self {
            TempUnit::Celsius => "CELSIUS",
            TempUnit::Fahrenheit => "FAHRENHEIT",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        [TempUnit::Celsius, TempUnit::Fahrenheit].into_iter().find(|u| u.name() == s)
    }
}

/// Seconds away before the app lock asks again; -1 = only when the app restarts.
pub const LOCK_TIMEOUTS: [i64; 6] = [0, 60, 300, 900, 3600, -1];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub distance: DistanceUnit,
    pub volume: VolumeUnit,
    pub temperature: TempUnit,
    /// ISO 4217 currency code for every amount (purchase, fuel, parts, services).
    pub currency: String,
    /// App lock: when it asks again after RideCtrl was in the background (seconds, -1: restart).
    pub lock_timeout: i64,
    /// Local notifications for maintenance and documents.
    pub reminders: bool,
    /// Warn this many days before something is due.
    pub warn_days: i32,
    /// Warn this many km before a service item is due (stored in km).
    pub warn_km: f64,
    /// The vehicle the shortcuts use; None means the first one.
    pub main_vehicle_id: Option<String>,
    /// Automatic backups: how often, into which folder, and how many to keep.
    pub auto_backup: AutoBackupEvery,
    pub auto_backup_folder: Option<String>,
    pub auto_backup_keep: i32,
    /// "Run in the background": keep running with the window closed and start at login (without a
    /// window) for reminders and automatic backups. Off: they only happen while RideCtrl is open.
    pub run_in_background: bool,
    /// System, Light, Dark or Black.
    pub theme: String,
    /// "Colour from wallpaper" (on by default since Ctrl Island): the tones come from the phone's
    /// accent colour instead of RideCtrl's indigo. A new key, so the old switch (off by default
    /// before) doesn't carry over.
    pub wallpaper_colour: bool,
    pub reduce_transparency: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            distance: DistanceUnit::Km,
            volume: VolumeUnit::Litre,
            temperature: TempUnit::Celsius,
            currency: "EUR".into(),
            lock_timeout: 0,
            reminders: true,
            warn_days: 14,
            warn_km: 300.0,
            main_vehicle_id: None,
            auto_backup: AutoBackupEvery::Off,
            auto_backup_folder: None,
            auto_backup_keep: 5,
            run_in_background: true,
            theme: "system".into(),
            wallpaper_colour: true,
            reduce_transparency: false,
        }
    }
}

static CACHE: Mutex<Option<Settings>> = Mutex::new(None);

pub fn path() -> std::path::PathBuf {
    paths::config_dir().join("settings.json")
}

fn sanitise(mut s: Settings) -> Settings {
    if s.currency.len() != 3 {
        s.currency = "EUR".into();
    }
    if !LOCK_TIMEOUTS.contains(&s.lock_timeout) {
        s.lock_timeout = 0;
    }
    s.warn_days = s.warn_days.clamp(0, 365);
    if !s.warn_km.is_finite() {
        s.warn_km = 300.0;
    }
    s.warn_km = s.warn_km.clamp(0.0, 100_000.0);
    s.auto_backup_keep = s.auto_backup_keep.clamp(1, 50);
    if s.main_vehicle_id.as_deref().is_some_and(|m| m.trim().is_empty()) {
        s.main_vehicle_id = None;
    }
    if s.auto_backup_folder.as_deref().is_some_and(|m| m.trim().is_empty()) {
        s.auto_backup_folder = None;
    }
    s
}

/// What can't be read is as it was at first. A copy of the file as it
/// was is kept (intact.rs).
fn read_file() -> Settings {
    let (s, state) = intact::load_checked::<Settings>(&path());
    if state == State::Damaged {
        let _ = intact::write(&path(), &serde_json::to_vec_pretty(&s).unwrap_or_default());
    }
    s
}

pub fn load() -> Settings {
    let mut c = CACHE.lock().unwrap();
    if let Some(s) = c.as_ref() {
        return s.clone();
    }
    let s: Settings = read_file();
    let s = sanitise(s);
    *c = Some(s.clone());
    s
}

/// Saves a change; returns the settings after it. A storage failure keeps the change in memory.
pub fn update(f: impl FnOnce(&mut Settings)) -> Settings {
    let mut s = load();
    f(&mut s);
    let s = sanitise(s);
    *CACHE.lock().unwrap() = Some(s.clone());
    let _ = intact::write(&path(), &serde_json::to_vec_pretty(&s).unwrap_or_default());
    s
}

/// Back to the defaults ("Forgot PIN?").
/// False: a copy of what they were is still there.
pub fn reset() -> bool {
    // (Also one that couldn't be read.)
    if std::fs::remove_file(path()).is_err() && path().symlink_metadata().is_ok() {
        return false;
    }
    let all = intact::forget(&paths::config_dir());
    update(|s| *s = Settings::default());
    all
}
