// SPDX-License-Identifier: GPL-3.0-only
//! Scheduled local backups (AutoBackup.kt): once a day or once a week, RideCtrl writes the same
//! backup file as "Back up to a file" (with a password, the encrypted kind) into a folder you
//! picked, and keeps only the newest few of its own automatic backups there. The background
//! process checks during the night whether one is due, and waits while the battery is low.
//!
//! The password for encrypted automatic backups is kept sealed with the data key (`backup.pw`),
//! never in the settings. A backup is written as `….part` and gets its real name only once it's
//! complete, so a cut-off one never counts as a backup.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::data::{backup, date, keys, paths, settings, store};

/// Our own file names: "RideCtrl-auto-2026-11-21-0330.zip" or ".ridectrl". Only these are removed.
pub const PREFIX: &str = "RideCtrl-auto-";
/// In the name of one that lacks photos that couldn't be read, so it's never taken for a whole one.
const INCOMPLETE: &str = "-incomplete";
pub const PART: &str = ".part";
const PASSWORD_FILE: &str = "backup.pw";
/// The nightly check starts at 03:00.
pub const RUN_HOUR: u32 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Problem {
    NoFolder,
    FolderGone,
    LogsUnreadable,
    NoPassword,
    WriteFailed,
}

/// When the last automatic backup was made, and what went wrong with the last try, if anything.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Status {
    pub last_ok: Option<i64>,
    pub last_try: Option<i64>,
    pub problem: Option<Problem>,
    /// Photos that couldn't be read for the last one, so they aren't in it.
    pub missing_photos: usize,
}

static RUNNING: Mutex<()> = Mutex::new(());

fn status_path() -> PathBuf {
    paths::files_dir().join("auto_backup.json")
}

pub fn status() -> Status {
    crate::intact::load(&status_path())
}

fn save_status(s: &Status) {
    let _ = crate::intact::write(&status_path(), &serde_json::to_vec(s).unwrap_or_default());
}

/// One of RideCtrl's finished automatic backups: only these count towards "keep the newest".
pub fn is_backup_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix(PREFIX) else { return false };
    let (stamp, ext) = match rest.rsplit_once('.') {
        Some(x) => x,
        None => return false,
    };
    if ext != "zip" && ext != "ridectrl" {
        return false;
    }
    let stamp = stamp.strip_suffix(INCOMPLETE).unwrap_or(stamp);
    let b = stamp.as_bytes();
    b.len() == 15
        && b.iter().enumerate().all(|(i, c)| if [4, 7, 10].contains(&i) { *c == b'-' } else { c.is_ascii_digit() })
}

/// A cut-off automatic backup: removed at the next good backup, never counted as one.
pub fn is_stale_part(name: &str) -> bool {
    name.strip_suffix(PART).is_some_and(is_backup_name)
}

/// "RideCtrl-auto-2026-11-21-0330" for now, with "-incomplete" after it when something is missing in it.
fn stamp_name(encrypted: bool, complete: bool) -> String {
    let (d, h, m) = date::local_parts(date::now_ms());
    format!("{PREFIX}{}-{h:02}{m:02}{}.{}", d.iso(), if complete { "" } else { INCOMPLETE }, if encrypted { "ridectrl" } else { "zip" })
}

// ---------- password ----------

fn password_file() -> PathBuf {
    paths::files_dir().join(PASSWORD_FILE)
}

pub fn has_password() -> bool {
    password_file().exists()
}

/// Saves the password for encrypted automatic backups, sealed with the data key. False when there's
/// no data key. Call on a worker thread.
pub fn set_password(password: &str) -> bool {
    let Some(key) = keys::get(true) else { return false };
    let Some(sealed) = keys::seal(&key, password.as_bytes()) else { return false };
    paths::write_atomic(&password_file(), &sealed).is_ok()
}

pub fn clear_password() {
    let _ = std::fs::remove_file(password_file());
}

fn read_password() -> Option<String> {
    let bytes = std::fs::read(password_file()).ok()?;
    if !keys::is_sealed(&bytes) {
        return None;
    }
    let plain = keys::open(&keys::get(false)?, &bytes)?;
    String::from_utf8(plain).ok()
}

// ---------- running ----------

/// Whether the battery is low and not charging (a backup waits then, like Android's job).
pub fn battery_low() -> bool {
    let Ok(rd) = std::fs::read_dir("/sys/class/power_supply") else { return false };
    for e in rd.flatten() {
        let p = e.path();
        if std::fs::read_to_string(p.join("type")).map(|t| t.trim() == "Battery").unwrap_or(false) {
            let cap: i32 = std::fs::read_to_string(p.join("capacity")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(100);
            let status = std::fs::read_to_string(p.join("status")).unwrap_or_default();
            let charging = matches!(status.trim(), "Charging" | "Full");
            if cap <= 15 && !charging {
                return true;
            }
        }
    }
    false
}

/// Whether a backup is due now (an hour of slack, so a check that comes a little early counts).
pub fn due() -> bool {
    let s = settings::load();
    if s.auto_backup == settings::AutoBackupEvery::Off || s.auto_backup_folder.is_none() {
        return false;
    }
    let last = status().last_ok.unwrap_or(0);
    last == 0 || date::now_ms() - last >= s.auto_backup.days() * 86_400_000 - 3_600_000
}

/// Runs a backup if one is due ([force]: now, whatever the schedule). Returns the problem, or None
/// when it worked or wasn't due. Call on a worker thread.
pub fn run_if_due(force: bool) -> Option<Problem> {
    let _g = RUNNING.lock().unwrap();
    if !force && !due() {
        return None;
    }
    let written = write();
    let problem = written.err();
    let mut st = status();
    if let Ok(n) = written {
        st.missing_photos = n;
    }
    st.last_try = Some(date::now_ms());
    if problem.is_none() {
        st.last_ok = Some(date::now_ms());
        st.problem = None;
    } else {
        st.problem = problem;
    }
    save_status(&st);
    problem
}

/// Writes one; how many photos aren't in it.
fn write() -> Result<usize, Problem> {
    let s = settings::load();
    let Some(folder) = s.auto_backup_folder.clone() else { return Err(Problem::NoFolder) };
    let folder = PathBuf::from(folder);
    // Never back up an empty store in place of logs that couldn't be opened.
    let Some(data) = store::read_saved() else { return Err(Problem::LogsUnreadable) };
    let password = if has_password() {
        match read_password() {
            Some(p) => Some(p),
            None => return Err(Problem::NoPassword),
        }
    } else {
        None
    };
    if !folder.is_dir() {
        return Err(Problem::FolderGone);
    }
    let Ok((bytes, missing)) = backup::build(&data, &s, password.as_deref()) else { return Err(Problem::WriteFailed) };
    let name = stamp_name(password.is_some(), missing == 0);
    let part = folder.join(format!("{name}{PART}"));
    let ok = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::fs::File::create(&part)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        std::fs::rename(&part, folder.join(&name))
    })();
    if ok.is_err() {
        // A half-written file is no backup: it goes, so it can't be mistaken for one.
        let _ = std::fs::remove_file(&part);
        return Err(Problem::WriteFailed);
    }
    // (With a part of the logs or a photo lost, an older backup may be the only one that still has it: then
    // only older incomplete ones go, and never the oldest of them.)
    prune(&folder, s.auto_backup_keep.max(1) as usize, missing == 0 && crate::data::store::complete());
    Ok(missing)
}

/// Removes RideCtrl's own older automatic backups beyond the newest [keep]: incomplete ones, and with [whole]
/// also the others. Each kind is counted by itself, so an incomplete one never costs a whole one. Without
/// [whole] the oldest incomplete one stays too: when there never was a whole one, it has the most in it.
/// Nothing else is touched.
fn prune(folder: &Path, keep: usize, whole: bool) {
    let Ok(rd) = std::fs::read_dir(folder) else { return };
    let (mut ours, mut incomplete) = (vec![], vec![]);
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if is_backup_name(&n) {
            if n.contains(INCOMPLETE) { incomplete.push(n) } else { ours.push(n) }
        } else if is_stale_part(&n) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    if !whole {
        ours.clear();
        incomplete.sort();
        incomplete = incomplete.split_off(incomplete.len().min(1));
    }
    for mut list in [ours, incomplete] {
        // The names sort by date and time.
        list.sort_by(|a, b| b.cmp(a));
        for n in list.into_iter().skip(keep) {
            let _ = std::fs::remove_file(folder.join(n));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_prunes() {
        let base = std::env::temp_dir().join(format!("ridectrl-ab-{}", std::process::id()));
        let folder = base.join("out");
        std::fs::create_dir_all(&folder).unwrap();
        unsafe {
            std::env::set_var("RIDECTRL_DATA", &base);
            std::env::set_var("RIDECTRL_NO_KEYRING", "1");
        }
        std::fs::write(base.join("data.json"), br#"{"vehicles":[{"id":"v","name":"Test"}]}"#).unwrap();
        for n in ["RideCtrl-auto-2020-01-01-0300.zip", "RideCtrl-auto-2020-01-02-0300.zip", "RideCtrl-auto-2020-01-03-0300.zip.part", "other.zip"] {
            std::fs::write(folder.join(n), b"x").unwrap();
        }
        settings::update(|s| {
            s.auto_backup = settings::AutoBackupEvery::Daily;
            s.auto_backup_folder = Some(folder.display().to_string());
            s.auto_backup_keep = 2;
        });
        assert_eq!(run_if_due(false), None);
        let mut names: Vec<String> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        names.sort();
        assert_eq!(names.len(), 3, "{names:?}");
        assert!(names.contains(&"other.zip".to_string()));
        assert!(names.contains(&"RideCtrl-auto-2020-01-02-0300.zip".to_string()));
        let ours = names.iter().find(|n| n.starts_with(PREFIX) && !n.contains("auto-2020-")).unwrap();
        let r = crate::data::backup::read(&std::fs::read(folder.join(ours)).unwrap(), None).unwrap();
        assert_eq!(r.manifest.data.vehicles[0].name, "Test");
        // Not due again right after.
        assert!(!due());
        assert_eq!(status().missing_photos, 0);
        // A photo that can't be read: said, in the name too, and no whole backup goes for it, also not of the same minute.
        let whole = || std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|n| is_backup_name(n) && !n.contains(INCOMPLETE)).collect::<std::collections::BTreeSet<_>>();
        let part = || std::fs::read_dir(&folder).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().contains(INCOMPLETE)).count();
        for n in ["2020-01-04-0300", "2020-01-05-0300", "2020-01-06-0300-incomplete", "2020-01-07-0300-incomplete"] {
            std::fs::write(folder.join(format!("{PREFIX}{n}.zip")), b"x").unwrap();
        }
        let before = whole();
        std::fs::write(base.join("data.json"), br#"{"vehicles":[{"id":"v","name":"Test","photo":"0123456789abcdef.jpg"}]}"#).unwrap();
        let d = store::read_saved().unwrap();
        assert_eq!(d.photo_names().len(), 1);
        assert_eq!(run_if_due(true), None);
        assert_eq!(status().missing_photos, 1);
        assert_eq!(whole(), before);
        // The newest two and the oldest.
        assert_eq!(part(), 3);
        assert!(folder.join("RideCtrl-auto-2020-01-06-0300-incomplete.zip").exists());
        std::fs::write(folder.join("RideCtrl-auto-2020-01-08-0300-incomplete.zip"), b"x").unwrap();
        prune(&folder, 2, false);
        assert_eq!(part(), 3);
        assert!(folder.join("RideCtrl-auto-2020-01-06-0300-incomplete.zip").exists() && !folder.join("RideCtrl-auto-2020-01-07-0300-incomplete.zip").exists());
        assert_eq!(whole(), before);
        // Once there is a whole one, each kind has its usual number.
        prune(&folder, 2, true);
        assert_eq!((whole().len(), part()), (2, 2));
        assert!(!folder.join("RideCtrl-auto-2020-01-06-0300-incomplete.zip").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn names() {
        assert!(is_backup_name("RideCtrl-auto-2026-11-21-0330.zip"));
        assert!(is_backup_name("RideCtrl-auto-2026-11-21-0330.ridectrl"));
        assert!(is_backup_name("RideCtrl-auto-2026-11-21-0330-incomplete.zip"));
        assert!(!is_backup_name("RideCtrl-auto-2026-11-21-0330-other.zip"));
        assert!(!is_backup_name("RideCtrl-auto-2026-11-21.zip"));
        assert!(!is_backup_name("RideCtrl-2026-11-21.zip"));
        assert!(is_stale_part("RideCtrl-auto-2026-11-21-0330.zip.part"));
        assert!(!is_stale_part("other.part"));
    }
}
