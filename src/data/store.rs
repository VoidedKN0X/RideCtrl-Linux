// SPDX-License-Identifier: GPL-3.0-only
//! Every vehicle and log, kept in one JSON file in private storage (LogRepository.kt). Changes show
//! at once and are written in the background; the file is replaced in one step, so a crash
//! mid-save keeps the last good copy.
//!
//! The file is encrypted at rest with the data key (keys.rs). An ordinary file is still read, and
//! is then replaced by its encrypted copy. Without a data key the app keeps reading and writing the
//! ordinary file. A sealed file that can't be opened is never overwritten: the app shows "Can't
//! open your logs" instead of an empty garage.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::intact;
use crate::data::keys;
use crate::data::model::AppData;
use crate::data::paths;

static DATA: Mutex<Option<Arc<AppData>>> = Mutex::new(None);
static READY: AtomicBool = AtomicBool::new(false);
static UNREADABLE: AtomicBool = AtomicBool::new(false);
/// Not read yet, as the keyring hasn't answered.
static WAITING: AtomicBool = AtomicBool::new(false);
/// It was asked and didn't (its password question, if any, is gone).
static SILENT: AtomicBool = AtomicBool::new(false);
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

/// The logs aren't there yet because the keyring takes its time (it may be asking for its password).
pub fn waiting() -> bool {
    WAITING.load(Ordering::SeqCst) && !ready()
}

/// [waiting], and the keyring's question was refused or ran out, or it isn't there at all.
pub fn silent() -> bool {
    SILENT.load(Ordering::SeqCst)
}

/// The keyring didn't answer, which says nothing about encrypted logs: they may open in a moment. (With an answer they
/// open, or the key is gone or doesn't fit: only then there is a "Start empty".)
fn must_wait(sealed: bool, key: &Result<Option<[u8; 32]>, keys::NoAnswer>) -> bool {
    sealed && *key == Err(keys::NoAnswer::Silent)
}

/// Reading the logs takes longer than it does with a keyring that answers at once.
pub fn set_waiting() {
    WAITING.store(true, Ordering::SeqCst);
}

/// Every log that was ever saved here is known: what isn't in the logs may be deleted.
pub fn complete() -> bool {
    !unreadable() && intact::complete(&file()) && all_known(&paths::files_dir())
}

/// The saved logs are encrypted and can't be opened: nothing is written while this is true.
pub fn unreadable() -> bool {
    UNREADABLE.load(Ordering::SeqCst)
}

fn decode(bytes: &[u8]) -> Option<AppData> {
    serde_json::from_slice(bytes).ok()
}

/// The contents of a sealed or ordinary store file, or None when it's sealed and can't be opened.
fn plain_of(bytes: Vec<u8>, key: Option<[u8; 32]>) -> Option<Vec<u8>> {
    if !keys::is_sealed(&bytes) {
        return Some(bytes);
    }
    keys::open(&key?, &bytes)
}

/// The encrypted logs as they are on the disk now, if they are.
pub(super) fn sealed_now() -> Option<Vec<u8>> {
    intact::bytes(&file()).ok()?.filter(|b| keys::is_sealed(b))
}

/// Moves [dir]'s data.json (and an unfinished save of it) out of the way without deleting it, or an earlier one
/// set aside. False: it is still there.
fn set_aside(dir: &Path) -> bool {
    [TMP, FILE].iter().all(|name| {
        let f = dir.join(name);
        let mut n = crate::data::date::now_ms();
        let aside = loop {
            let a = dir.join(format!("{ASIDE}.{n}"));
            if gone(&a) {
                break a;
            }
            n += 1;
        };
        (gone(&f) || std::fs::rename(&f, aside).is_ok()) && gone(&f)
    })
}

/// Nothing is there. (Not to be seen is not gone.)
fn gone(p: &Path) -> bool {
    p.symlink_metadata().is_err_and(|e| e.kind() == ErrorKind::NotFound)
}

/// Every log that was ever saved in [dir] is known: no copy of one that couldn't be read is kept there.
fn all_known(dir: &Path) -> bool {
    // (A copy that was cut off is no copy.)
    aside_files(dir).is_ok_and(|v| v.iter().all(|p| p.to_string_lossy().ends_with(".tmp")))
}

/// Deletes what is kept in [dir] because it couldn't be read. False: some of it is still there.
fn delete_aside(dir: &Path) -> bool {
    aside_files(dir).is_ok_and(|v| v.iter().fold(true, |ok, p| (std::fs::remove_file(p).is_ok() || gone(p)) & ok))
}

/// Deletes data.json and an unfinished save of it. False: the logs are still there, whole.
fn delete_logs(dir: &Path) -> bool {
    [TMP, FILE].iter().all(|n| std::fs::remove_file(dir.join(n)).is_ok() || gone(&dir.join(n)))
}

/// When data.json is missing, puts back the newest save left as data.json.tmp, if it opens.
fn recover_missing(f: &Path, key: Option<[u8; 32]>) {
    let tmp = f.with_file_name(TMP);
    let Ok(bytes) = std::fs::read(&tmp) else { return };
    if plain_of(bytes, key).and_then(|p| decode(&p)).is_some() {
        let _ = std::fs::rename(&tmp, f);
    }
}

/// Reads the store. None means it's encrypted and can't be opened; it is left untouched. An
/// ordinary or opened file that doesn't read as logs is kept aside and the store starts empty.
/// With [migrate] (the one load at start) an ordinary file is then replaced by its sealed copy.
/// [key] was asked for before WRITE_LOCK was taken: nobody waits for that behind the keyring's question.
fn load(migrate: bool, key: Option<[u8; 32]>) -> Option<AppData> {
    let f = file();
    if migrate && !f.exists() {
        recover_missing(&f, key);
    }
    if !f.exists() {
        return Some(AppData::new());
    }
    // (There, but it can't be read: never taken for "no logs".)
    let Some(bytes) = intact::bytes(&f).ok()? else { return Some(AppData::new()) };
    let sealed = keys::is_sealed(&bytes);
    let plain = plain_of(bytes, key)?;
    // What can't be read costs only itself, and a copy of the whole file is kept.
    let (data, state) = intact::parse::<AppData>(&f, &plain);
    match state {
        intact::State::Untouchable => return None,
        intact::State::Damaged => {
            if migrate && let Ok(j) = serde_json::to_vec(&data) {
                let _ = write_logs(&f, j, key);
            }
            return Some(data);
        }
        _ => {}
    }
    if migrate && !sealed {
        match key {
            Some(key) => _ = seal_in_place(&key, &f, &plain),
            None => keys::later(seal_now),
        }
    }
    Some(data)
}

/// Writes [plain] encrypted; without a key as an ordinary file, encrypted as soon as the keyring answers.
fn write_logs(f: &Path, plain: Vec<u8>, key: Option<[u8; 32]>) -> bool {
    if key.is_none() {
        keys::later(seal_now);
    }
    // (Not to be read is not the same as not there.)
    let Ok(now) = intact::bytes(f) else { return false };
    keys::for_disk(key, now.as_deref(), plain).is_some_and(|b| intact::write(f, &b).is_ok())
}

/// Encrypts the logs and photos that are still ordinary files (the keyring answers again).
pub fn seal_now() {
    let Some(key) = keys::get(true) else { return };
    {
        let _w = WRITE_LOCK.lock().unwrap();
        let f = file();
        if let Ok(Some(b)) = intact::bytes(&f)
            && !keys::is_sealed(&b) {
                seal_in_place(&key, &f, &b);
            }
    }
    // (What couldn't be written meanwhile.)
    if DIRTY.load(Ordering::SeqCst) {
        persist();
    }
    crate::data::photos::seal_all();
}

/// Replaces an ordinary file by its sealed copy: written out, read back and compared first.
fn seal_in_place(key: &[u8; 32], f: &Path, plain: &[u8]) -> bool {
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

/// The logs on the disk, or an unfinished save of them, are encrypted.
fn sealed_on_disk() -> bool {
    [FILE, TMP].iter().any(|n| std::fs::read(paths::files_dir().join(n)).is_ok_and(|b| keys::is_sealed(&b)))
}

/// Loads the logs (on a worker thread; it may ask the keyring). False: they are encrypted and the keyring didn't
/// answer, which says nothing about them; try again later.
pub fn open() -> bool {
    let read = || ready() && !unreadable();
    if read() {
        return true;
    }
    let sealed = sealed_on_disk();
    let there = sealed || file().exists();
    let key = if there { keys::find(!sealed) } else { Ok(None) };
    if must_wait(sealed, &key) {
        SILENT.store(true, Ordering::SeqCst);
        set_waiting();
        return false;
    }
    let _w = WRITE_LOCK.lock().unwrap();
    // (Read by "Try again" meanwhile.)
    if read() {
        return true;
    }
    let loaded = load(true, key.ok().flatten());
    UNREADABLE.store(loaded.is_none(), Ordering::SeqCst);
    if let Some(d) = loaded {
        *DATA.lock().unwrap() = Some(Arc::new(d));
    }
    READY.store(true, Ordering::SeqCst);
    true
}

/// The saved logs read straight from disk (the background checks), or None when they can't be opened.
pub fn read_saved() -> Option<AppData> {
    if ready() && !unreadable() {
        return Some((*data()).clone());
    }
    let key = if sealed_on_disk() { keys::get(false) } else { None };
    let _w = WRITE_LOCK.lock().unwrap();
    load(false, key)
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
    if unreadable() || !ready() {
        return;
    }
    let key = keys::get(true);
    let _w = WRITE_LOCK.lock().unwrap();
    // Never before the logs were read, nor over logs that can't be opened.
    if unreadable() || !ready() {
        return;
    }
    // (In this order: a change made from here on is either in what is read now, or counts as unsaved again.)
    DIRTY.store(false, Ordering::SeqCst);
    let Ok(plain) = serde_json::to_vec(&*data()) else { return };
    if !write_logs(&file(), plain, key) {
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

/// Tries to open the saved logs again, after [unreadable] or while [waiting].
pub fn retry(done: impl FnOnce() + 'static) {
    // (The keyring may show its password question again.)
    crate::data::guard::ask_again();
    SILENT.store(false, Ordering::SeqCst);
    crate::rt::spawn(
        || {
            keys::reset();
            open()
        },
        move |_| {
            crate::events::emit(crate::events::Event::Data);
            done();
        },
    );
}

/// Gives up on saved logs that can't be opened and starts empty, so a backup can be restored. The file is set
/// aside as data.json.unreadable.<time>, not deleted. False: that didn't work, and nothing has changed.
pub fn start_empty() -> bool {
    let _w = WRITE_LOCK.lock().unwrap();
    if !unreadable() {
        return true;
    }
    if !set_aside(&paths::files_dir()) {
        return false;
    }
    *DATA.lock().unwrap() = Some(Arc::new(AppData::new()));
    UNREADABLE.store(false, Ordering::SeqCst);
    true
}

/// The logs in use were read, and are on the disk as they are now.
pub fn saved() -> bool {
    ready() && !unreadable() && !DIRTY.load(Ordering::SeqCst)
}

/// Deletes the copies of logs that couldn't be read. False: one is still there.
pub fn delete_copies() -> bool {
    let _w = WRITE_LOCK.lock().unwrap();
    saved() && delete_aside(&paths::files_dir())
}

/// Every log goes ("Forgot PIN?"): unreadable logs and copies too. False: something is still there.
pub fn forget_everything() -> bool {
    let _w = WRITE_LOCK.lock().unwrap();
    let dir = paths::files_dir();
    // As long as the logs are there nothing else goes either: with the right PIN all is as it was.
    if !delete_logs(&dir) {
        return false;
    }
    // (What was on its way to the disk doesn't get there any more.)
    GENERATION.fetch_add(1, Ordering::SeqCst);
    UNREADABLE.store(false, Ordering::SeqCst);
    *DATA.lock().unwrap() = Some(Arc::new(AppData::new()));
    READY.store(true, Ordering::SeqCst);
    DIRTY.store(false, Ordering::SeqCst);
    delete_aside(&dir) & intact::forget(&dir)
}

/// The copies kept because they couldn't be read: "data.json.unreadable.<time>" ([start_empty], and versions
/// before 1.0.19) and "data.json.unreadable-<date>" (intact.rs). Err: the folder can't be listed.
fn aside_files(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let list = match std::fs::read_dir(dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
        l => l?,
    };
    let mut v = vec![];
    for e in list {
        let e = e?;
        if e.file_name().to_string_lossy().starts_with(ASIDE) {
            v.push(e.path());
        }
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_silent_keyring_says_nothing_about_the_logs() {
        let k = [7u8; 32];
        let logs = keys::seal(&k, b"{}").unwrap();
        let state = |key: Result<Option<[u8; 32]>, keys::NoAnswer>| (must_wait(true, &key), plain_of(logs.clone(), key.ok().flatten()).is_some());
        assert_eq!(state(Err(keys::NoAnswer::Silent)), (true, false));
        // It answers: there is no key, or no key of ours, or one that doesn't fit, or the right one.
        for key in [Ok(None), Err(keys::NoAnswer::NotAKey), Ok(Some([8; 32]))] {
            assert_eq!(state(key), (false, false), "{key:?}");
        }
        assert_eq!(state(Ok(Some(k))), (false, true));
        // What isn't encrypted needs no key.
        assert!(!must_wait(false, &Err(keys::NoAnswer::Silent)));
    }

    /// A folder with [files] in it, that goes at the end. Files are refused as they are for an ordinary user, also
    /// when the tests run as root.
    struct Dir(PathBuf);
    impl Dir {
        fn new(files: &[&str]) -> Dir {
            unsafe extern "C" {
                fn setfsuid(uid: u32) -> i32;
            }
            unsafe { setfsuid(65534) };
            static N: AtomicU64 = AtomicU64::new(0);
            let d = std::env::temp_dir().join(format!("ridectrl-store-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
            std::fs::create_dir_all(&d).unwrap();
            for f in files {
                std::fs::write(d.join(f), f).unwrap();
            }
            Dir(d)
        }
        fn mode(&self, m: u32) {
            std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(m)).unwrap();
        }
        fn names(&self) -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            v.sort();
            v
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            self.mode(0o700);
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn kept_copies_of_both_kinds_mean_that_logs_are_missing() {
        assert!(all_known(&Dir::new(&["data.json", "data.json.tmp", "lock.json.unreadable-1", "data.json.unreadable-20261225-1.tmp"]).0));
        for kept in ["data.json.unreadable", "data.json.unreadable.17", "data.json.unreadable-20261225-1"] {
            assert!(!all_known(&Dir::new(&["data.json", kept]).0), "{kept}");
        }
        // A folder that can't be listed is not one without copies; one that isn't there yet is.
        let d = Dir::new(&["data.json"]);
        d.mode(0o300);
        assert!(!all_known(&d.0) && !delete_aside(&d.0));
        assert!(all_known(&d.0.join("none")));
    }

    #[test]
    fn set_aside_keeps_everything_or_says_that_it_couldnt() {
        let d = Dir::new(&["data.json", "data.json.tmp", "data.json.unreadable", "data.json.unreadable.17"]);
        d.mode(0o500);
        assert!(!set_aside(&d.0));
        d.mode(0o700);
        assert_eq!(d.names().len(), 4);
        assert!(set_aside(&d.0));
        let n = d.names();
        assert!(n.len() == 4 && n.iter().all(|x| x.starts_with("data.json.unreadable")), "{n:?}");
        assert_eq!(std::fs::read(d.0.join("data.json.unreadable")).unwrap(), b"data.json.unreadable");
        assert!(set_aside(&d.0) && d.names().len() == 4, "nothing there");
    }

    #[test]
    fn forgetting_counts_only_when_every_copy_is_gone() {
        let all = ["data.json", "data.json.tmp", "data.json.unreadable", "data.json.unreadable.17", "data.json.unreadable-20261225-1", "other.json"];
        let d = Dir::new(&all);
        d.mode(0o500);
        assert!(!delete_logs(&d.0) && !delete_aside(&d.0));
        d.mode(0o700);
        assert_eq!(d.names().len(), 6, "all is as it was");
        assert!(delete_logs(&d.0));
        // One copy stays (a folder in its place can't be deleted like a file).
        std::fs::remove_file(d.0.join(all[4])).unwrap();
        std::fs::create_dir(d.0.join(all[4])).unwrap();
        assert!(!delete_aside(&d.0));
        assert_eq!(d.names(), [all[4], "other.json"]);
        std::fs::remove_dir(d.0.join(all[4])).unwrap();
        assert!(delete_logs(&d.0) && delete_aside(&d.0), "the second try finds the rest gone");
        assert_eq!(d.names(), ["other.json"]);
    }
}
