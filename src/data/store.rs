// SPDX-License-Identifier: GPL-3.0-only
//! Every vehicle and log, kept in one JSON file in private storage (LogRepository.kt). Changes show
//! at once and are written in the background; the file is replaced in one step, so a crash
//! mid-save keeps the last good copy.
//!
//! The file is encrypted at rest with the data key (keys.rs). An ordinary file is still read, and
//! is then replaced by its encrypted copy. Without a data key the app keeps reading and writing the
//! ordinary file. A sealed file that can't be opened is never overwritten: the app shows "Can't
//! open your logs" instead of an empty garage.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::intact;
use crate::data::keys;
use crate::data::model::AppData;
use crate::data::paths;

static DATA: Mutex<Option<Arc<AppData>>> = Mutex::new(None);
static READY: AtomicBool = AtomicBool::new(false);
static UNREADABLE: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// A change not written yet.
static DIRTY: AtomicBool = AtomicBool::new(false);
static WRITER: OnceLock<std::sync::mpsc::Sender<u64>> = OnceLock::new();
static WRITE_LOCK: Mutex<()> = Mutex::new(());

const FILE: &str = "data.json";
const TMP: &str = "data.json.tmp";
const ASIDE: &str = "data.json.unreadable";

pub fn file() -> PathBuf {
    paths::files_dir().join(FILE)
}

/// The logs as they are now (empty until loaded).
pub fn data() -> Arc<AppData> {
    DATA.lock().unwrap().clone().unwrap_or_else(|| Arc::new(AppData::new()))
}

pub fn ready() -> bool {
    READY.load(Ordering::SeqCst)
}

/// Every log that was ever saved here is known: what isn't in the logs may be deleted.
pub fn complete() -> bool {
    !unreadable() && intact::complete(&file())
}

/// The saved logs are encrypted and can't be opened: nothing is written while this is true.
pub fn unreadable() -> bool {
    UNREADABLE.load(Ordering::SeqCst)
}

fn decode(bytes: &[u8]) -> Option<AppData> {
    serde_json::from_slice(bytes).ok()
}

/// The contents of a sealed or ordinary store file, or None when it's sealed and can't be opened.
fn plain_of(bytes: Vec<u8>) -> Option<Vec<u8>> {
    if !keys::is_sealed(&bytes) {
        return Some(bytes);
    }
    let key = keys::get(false)?;
    keys::open(&key, &bytes)
}

/// Moves an unreadable file out of the way without deleting it (or an earlier one set aside).
fn set_aside(f: &std::path::Path) {
    let dir = f.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let mut aside = dir.join(ASIDE);
    if aside.exists() {
        aside = dir.join(format!("{ASIDE}.{}", crate::data::date::now_ms()));
    }
    let _ = std::fs::rename(f, aside);
}

/// When data.json is missing, puts back the newest save left as data.json.tmp, if it opens.
fn recover_missing(f: &std::path::Path) {
    let tmp = f.with_file_name(TMP);
    let Ok(bytes) = std::fs::read(&tmp) else { return };
    if plain_of(bytes).and_then(|p| decode(&p)).is_some() {
        let _ = std::fs::rename(&tmp, f);
    }
}

/// Reads the store. None means it's encrypted and can't be opened; it is left untouched. An
/// ordinary or opened file that doesn't read as logs is kept aside and the store starts empty.
/// With [migrate] (the one load at start) an ordinary file is then replaced by its sealed copy.
fn load(migrate: bool) -> Option<AppData> {
    let f = file();
    if migrate && !f.exists() {
        recover_missing(&f);
    }
    if !f.exists() {
        return Some(AppData::new());
    }
    // (There, but it can't be read: never taken for "no logs".)
    let Some(bytes) = intact::bytes(&f).ok()? else { return Some(AppData::new()) };
    let sealed = keys::is_sealed(&bytes);
    let plain = plain_of(bytes)?;
    // What can't be read costs only itself, and a copy of the whole file is kept.
    let (data, state) = intact::parse::<AppData>(&f, &plain);
    match state {
        intact::State::Untouchable => return None,
        intact::State::Damaged => {
            if migrate && let Ok(j) = serde_json::to_vec(&data) {
                let _ = intact::write(&f, &keys::get(true).and_then(|k| keys::seal(&k, &j)).unwrap_or(j));
            }
            return Some(data);
        }
        _ => {}
    }
    if migrate && !sealed
        && let Some(key) = keys::get(true) {
            seal_in_place(&key, &f, &plain);
        }
    Some(data)
}

/// Replaces an ordinary file by its sealed copy: written out, read back and compared first.
fn seal_in_place(key: &[u8; 32], f: &std::path::Path, plain: &[u8]) -> bool {
    let Some(sealed) = keys::seal(key, plain) else { return false };
    let tmp = f.with_file_name(format!("{}.seal.tmp", f.file_name().and_then(|n| n.to_str()).unwrap_or("file")));
    let ok = (|| -> std::io::Result<bool> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut h = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        h.write_all(&sealed)?;
        h.sync_all()?;
        let back = std::fs::read(&tmp)?;
        if keys::open(key, &back).as_deref() != Some(plain) {
            return Ok(false);
        }
        std::fs::rename(&tmp, f)?;
        Ok(true)
    })()
    .unwrap_or(false);
    if !ok {
        let _ = std::fs::remove_file(&tmp);
    }
    ok
}

/// Loads the logs (on a worker thread; it may ask the keyring).
pub fn open() {
    let _w = WRITE_LOCK.lock().unwrap();
    let loaded = load(true);
    UNREADABLE.store(loaded.is_none(), Ordering::SeqCst);
    if let Some(d) = loaded {
        *DATA.lock().unwrap() = Some(Arc::new(d));
    }
    READY.store(true, Ordering::SeqCst);
}

/// The saved logs read straight from disk (the background checks), or None when they can't be opened.
pub fn read_saved() -> Option<AppData> {
    if ready() && !unreadable() {
        return Some((*data()).clone());
    }
    let _w = WRITE_LOCK.lock().unwrap();
    load(false)
}

fn writer() -> &'static std::sync::mpsc::Sender<u64> {
    WRITER.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<u64>();
        std::thread::spawn(move || {
            while let Ok(mut generation) = rx.recv() {
                // Only the newest state matters.
                while let Ok(g) = rx.try_recv() {
                    generation = g;
                }
                if generation != GENERATION.load(Ordering::SeqCst) {
                    continue;
                }
                persist();
            }
        });
        tx
    })
}

/// Writes the logs as they are now.
fn persist() {
    let _w = WRITE_LOCK.lock().unwrap();
    // Never before the logs were read, nor over logs that can't be opened.
    if unreadable() || !ready() {
        return;
    }
    // (In this order: a change made from here on is either in what is read now, or counts as unsaved again.)
    DIRTY.store(false, Ordering::SeqCst);
    let Ok(plain) = serde_json::to_vec(&*data()) else { return };
    // Encrypted when there's a data key; the ordinary file otherwise.
    let bytes = keys::get(true).and_then(|k| keys::seal(&k, &plain)).unwrap_or(plain);
    if intact::write(&file(), &bytes).is_err() {
        // Only in memory: tried again at the next change and before quitting, and you are told.
        DIRTY.store(true, Ordering::SeqCst);
        crate::events::send(crate::events::Event::NotSaved);
    }
}

/// Changes the logs (main thread). Shown at once, saved in the background.
pub fn update(f: impl FnOnce(&mut AppData)) {
    if unreadable() || !ready() {
        return;
    }
    {
        let mut g = DATA.lock().unwrap();
        let mut d = g.as_deref().cloned().unwrap_or_else(AppData::new);
        f(&mut d);
        *g = Some(Arc::new(d));
    }
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    DIRTY.store(true, Ordering::SeqCst);
    let _ = writer().send(generation);
    changed();
}

/// Replaces everything (restore from a backup, or "Forgot PIN?").
pub fn replace_all(d: AppData) {
    update(move |x| *x = d);
}

/// Saves the newest state now (before quitting, and after a restore). False: it isn't on the disk.
pub fn flush() -> bool {
    // (A write that is going on first: it may still fail.)
    drop(WRITE_LOCK.lock().unwrap());
    if DIRTY.load(Ordering::SeqCst) {
        persist();
    }
    !DIRTY.load(Ordering::SeqCst)
}

fn changed() {
    crate::events::emit(crate::events::Event::Data);
    crate::bg::data_changed();
}

/// Tries to open the saved logs again, after [unreadable].
pub fn retry(done: impl FnOnce() + 'static) {
    crate::rt::spawn(
        || {
            keys::reset();
            open();
        },
        move |_| {
            crate::events::emit(crate::events::Event::Data);
            done();
        },
    );
}

/// Gives up on saved logs that can't be opened and starts empty, so a backup can be restored. With
/// [keep] the file is set aside as data.json.unreadable instead of deleted.
pub fn start_empty(keep: bool) {
    let _w = WRITE_LOCK.lock().unwrap();
    if !unreadable() {
        return;
    }
    let f = file();
    if keep {
        set_aside(&f);
    } else {
        let _ = std::fs::remove_file(&f);
    }
    let _ = std::fs::remove_file(f.with_file_name(TMP));
    *DATA.lock().unwrap() = Some(Arc::new(AppData::new()));
    UNREADABLE.store(false, Ordering::SeqCst);
}

/// Every log and photo goes ("Forgot PIN?"): unreadable logs too.
pub fn forget_everything() -> bool {
    {
        let _w = WRITE_LOCK.lock().unwrap();
        let f = file();
        let _ = std::fs::remove_file(&f);
        let _ = std::fs::remove_file(f.with_file_name(TMP));
        for a in aside_files(&paths::files_dir()) {
            let _ = std::fs::remove_file(a);
        }
        intact::forget(&paths::files_dir());
        UNREADABLE.store(false, Ordering::SeqCst);
        *DATA.lock().unwrap() = Some(Arc::new(AppData::new()));
        READY.store(true, Ordering::SeqCst);
        DIRTY.store(false, Ordering::SeqCst);
    }
    GENERATION.fetch_add(1, Ordering::SeqCst);
    !file().exists() && aside_files(&paths::files_dir()).is_empty()
}

/// The copies set aside because they couldn't be read ("data.json.unreadable…").
fn aside_files(dir: &std::path::Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|rd| rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(ASIDE)).map(|e| e.path()).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn copies_set_aside_are_found() {
        let d = std::env::temp_dir().join(format!("ridectrl-aside-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in ["data.json", "data.json.tmp", "data.json.unreadable", "data.json.unreadable.17"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        let mut found: Vec<_> = super::aside_files(&d).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        found.sort();
        assert_eq!(found, ["data.json.unreadable", "data.json.unreadable.17"]);
        let _ = std::fs::remove_dir_all(&d);
        assert!(super::aside_files(&d).is_empty());
    }
}
