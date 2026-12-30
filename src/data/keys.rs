// SPDX-License-Identifier: GPL-3.0-only
//! The data key (DataKeyStore.kt, SealedFile.kt): a random AES-256 key kept in the keyring
//! (gnome-keyring, through the Secret Service), which encrypts the logs and photos at rest
//! (AES-256-GCM, the Android app's format: "RIDECTRL-REST1" | IV (12) | ciphertext + tag, the
//! marker as associated data). It needs no PIN, so reminders keep working, and is separate from
//! the app lock.
//!
//! A new key is only made when the keyring answered and has none; when the keyring can't be
//! reached (or is locked), there is no key for now and nothing is overwritten.

use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use rand::RngCore;

use super::guard::{self, Secret};

const MAGIC: &[u8] = b"RIDECTRL-REST1";

static KEY: Mutex<Option<[u8; 32]>> = Mutex::new(None);
/// One look-up (and at most one new key) at a time: the logs, the photos and the backup password
/// may ask together, and a second new key would replace the first.
static GETTING: Mutex<()> = Mutex::new(());

/// When a request has to give up. Every step of one has its own limit in guard.rs (15 s for an answer, two minutes
/// for the question about the keyring's password, so there is time to type it), and other threads need no more than
/// that (None). The window's own thread stands still meanwhile: never longer than 15 s.
fn limit() -> Option<Instant> {
    (std::thread::current().name() == Some("main")).then(|| Instant::now() + Duration::from_secs(15))
}

/// Runs a keyring call to the end on a runtime of its own (from any thread, also a Tokio worker: the
/// shared runtime may have every worker waiting on the keyring). Err also: not in time.
fn ask<T: Send + 'static>(until: Option<Instant>, fut: impl std::future::Future<Output = Result<T, ()>> + Send + 'static) -> Result<T, ()> {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| ())?;
        rt.block_on(async {
            match until {
                Some(t) => tokio::time::timeout(t.saturating_duration_since(Instant::now()), fut).await.map_err(|_| ())?,
                None => fut.await,
            }
        })
    })
    .join()
    .map_err(|_| ())?
}

const KIND: &str = "data-key";

/// The turn for a lookup. Another one may have it as long as the keyring's question is up. None: not in time.
fn turn(until: Option<Instant>) -> Option<MutexGuard<'static, ()>> {
    let Some(t) = until else { return Some(GETTING.lock().unwrap_or_else(|e| e.into_inner())) };
    loop {
        match GETTING.try_lock() {
            Ok(g) => return Some(g),
            Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
            Err(TryLockError::WouldBlock) if Instant::now() >= t => return None,
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// Why there is no telling whether the keyring has the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoAnswer {
    /// The keyring didn't answer or refused: asking again can help.
    Silent,
    /// It answered, but what it keeps there isn't a key of ours: asking again doesn't change that.
    NotAKey,
}

/// Ok(None): the keyring answered and has none.
fn fetch(until: Option<Instant>) -> Result<Option<[u8; 32]>, NoAnswer> {
    let all = ask(until, guard::keyring_all(crate::app_id(), KIND, None)).map_err(|_| NoAnswer::Silent)?;
    if all.is_empty() {
        return Ok(None);
    }
    let keys: Vec<[u8; 32]> = all.iter().filter_map(|b| b.as_slice().try_into().ok()).collect();
    let sealed = if keys.len() > 1 { super::store::sealed_now() } else { None };
    right_one(&keys, sealed.as_deref()).map(Some).ok_or(NoAnswer::NotAKey)
}

/// Of several keys (two could be made at the same time) the one that opens the logs; when none does, or
/// nothing is encrypted yet, the one made first.
fn right_one(keys: &[[u8; 32]], sealed: Option<&[u8]>) -> Option<[u8; 32]> {
    sealed.and_then(|b| keys.iter().find(|k| open(k, b).is_some())).or(keys.first()).copied()
}

/// The data key; with [create], one is made when the keyring has none. Call on a worker thread.
pub fn get(create: bool) -> Option<[u8; 32]> {
    find(create).ok().flatten()
}

/// The same, telling "there is none" (Ok(None)) from "no answer".
pub fn find(create: bool) -> Result<Option<[u8; 32]>, NoAnswer> {
    if crate::hook!("RIDECTRL_NO_KEYRING").ok().is_some() {
        return Err(NoAnswer::Silent);
    }
    let known = || *KEY.lock().unwrap();
    if let Some(k) = known() {
        return Ok(Some(k));
    }
    let until = limit();
    let _getting = turn(until).ok_or(NoAnswer::Silent)?;
    // (Found by the one before, perhaps.)
    if let Some(k) = known() {
        return Ok(Some(k));
    }
    let key = match fetch(until)? {
        None if create => {
            let mut k = [0u8; 32];
            rand::thread_rng().fill_bytes(&mut k);
            // Only used once it's safely in the keyring; should there be another after all, that one stays.
            let put = ask(until, guard::keyring(crate::app_id(), KIND, Secret::PutNew { label: "RideCtrl data key".into(), value: k.to_vec() }));
            put.map_err(|_| NoAnswer::Silent)?;
            fetch(until)?
        }
        found => found,
    };
    if let Some(k) = key {
        *KEY.lock().unwrap() = Some(k);
    }
    Ok(key)
}

/// Forgets the cached key, so the next [get] asks the keyring again ("Try again").
pub fn reset() {
    *KEY.lock().unwrap() = None;
}

/// [later] is waiting for the keyring.
static LATER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Something was written as an ordinary file because the keyring didn't answer: [seal] runs as soon as it does.
pub fn later(seal: fn()) {
    use std::sync::atomic::Ordering::SeqCst;
    if cfg!(test) || LATER.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut wait = 20;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(wait));
            if get(true).is_some() {
                break;
            }
            wait = (wait * 2).min(600);
        }
        LATER.store(false, SeqCst);
        seal();
    });
}

/// The app closes: one more try for what still waits in [later], for three seconds at most.
pub fn last_try(seal: fn()) {
    if !LATER.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if get(true).is_some() {
            seal();
        }
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(3));
}

/// What goes to the disk for [plain]: encrypted with [key]; without one as it is, but never over the encrypted file
/// [now] on the disk (that would put everything from before there in the open).
pub fn for_disk(key: Option<[u8; 32]>, now: Option<&[u8]>, plain: Vec<u8>) -> Option<Vec<u8>> {
    match key.and_then(|k| seal(&k, &plain)) {
        Some(sealed) => Some(sealed),
        None if now.is_some_and(is_sealed) => None,
        None => Some(plain),
    }
}

pub fn is_sealed(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

pub fn seal(key: &[u8; 32], plain: &[u8]) -> Option<Vec<u8>> {
    let c = aes_gcm::Aes256Gcm::new_from_slice(key).ok()?;
    let mut iv = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut iv);
    let nonce = aes_gcm::Nonce::try_from(&iv[..]).ok()?;
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&iv);
    out.extend(c.encrypt(&nonce, Payload { msg: plain, aad: MAGIC }).ok()?);
    // Checked before it's used: what's written must open again.
    if open(key, &out).as_deref() != Some(plain) {
        return None;
    }
    Some(out)
}

pub fn open(key: &[u8; 32], sealed: &[u8]) -> Option<Vec<u8>> {
    let body = sealed.strip_prefix(MAGIC)?;
    if body.len() < 28 {
        return None;
    }
    let c = aes_gcm::Aes256Gcm::new_from_slice(key).ok()?;
    let nonce = aes_gcm::Nonce::try_from(&body[..12]).ok()?;
    c.decrypt(&nonce, Payload { msg: &body[12..], aad: MAGIC }).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_waits_for_its_turn_only_so_long() {
        let held = GETTING.lock().unwrap_or_else(|e| e.into_inner());
        let t = Instant::now();
        assert!(turn(Some(t + Duration::from_millis(200))).is_none());
        assert!(t.elapsed() < Duration::from_secs(2));
        drop(held);
        assert!(turn(Some(Instant::now() + Duration::from_secs(5))).is_some());
        assert!(turn(None).is_some());
    }

    #[test]
    fn no_answer_in_time_is_none() {
        let t = Instant::now();
        let r: Result<u8, ()> = ask(Some(t + Duration::from_millis(200)), async {
            std::future::pending::<()>().await;
            Ok(1)
        });
        assert_eq!(r, Err(()));
        assert!(t.elapsed() < Duration::from_secs(2));
        // Without a limit it's waited for.
        assert_eq!(ask(None, async { tokio::time::sleep(Duration::from_millis(300)).await; Ok(1u8) }), Ok(1));
    }

    #[test]
    fn never_in_the_open_over_what_is_encrypted() {
        let k = [7u8; 32];
        let sealed = seal(&k, b"old").unwrap();
        assert_eq!(for_disk(None, None, b"new".to_vec()).unwrap(), b"new");
        assert_eq!(for_disk(None, Some(b"[]"), b"new".to_vec()).unwrap(), b"new");
        assert!(for_disk(None, Some(&sealed), b"old and new".to_vec()).is_none());
        for now in [None, Some(&b"[]"[..]), Some(&sealed[..])] {
            assert_eq!(open(&k, &for_disk(Some(k), now, b"new".to_vec()).unwrap()).unwrap(), b"new");
        }
    }

    #[test]
    fn of_two_keys_the_one_that_opens_the_logs() {
        let (a, b, c) = ([1u8; 32], [2u8; 32], [3u8; 32]);
        for k in [a, b] {
            assert_eq!(right_one(&[a, b], Some(&seal(&k, b"logs").unwrap())), Some(k));
        }
        // Neither opens them (damaged, or another phone's), or there is nothing yet: the one made first.
        assert_eq!(right_one(&[a, b], Some(&seal(&c, b"logs").unwrap())), Some(a));
        assert_eq!(right_one(&[a, b], None), Some(a));
        assert_eq!(right_one(&[], None), None);
    }

    #[test]
    fn seal_open() {
        let k = [7u8; 32];
        let s = seal(&k, b"hello").unwrap();
        assert!(is_sealed(&s));
        assert_eq!(open(&k, &s).unwrap(), b"hello");
        assert!(open(&[8u8; 32], &s).is_none());
        let mut bad = s.clone();
        let n = bad.len() - 1;
        bad[n] ^= 1;
        assert!(open(&k, &bad).is_none());
        assert!(!is_sealed(b"[{\"id\":1}]"));
    }
}
