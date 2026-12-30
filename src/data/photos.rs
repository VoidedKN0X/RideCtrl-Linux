// SPDX-License-Identifier: GPL-3.0-only
//! Photos (vehicles, services, mods, documents) in private storage as JPEGs (PhotoStore.kt). A
//! picked or taken picture is turned upright, downscaled to at most 2560 px and stored as a JPEG,
//! encrypted at rest with the data key like the logs. Photos from before a data key existed are
//! still read and are sealed one by one by [seal_all].

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Mutex;

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;

use crate::data::{keys, paths};

pub const MAX_SIDE: usize = 2560;

/// Held while a photo file is written, replaced or deleted.
static LOCK: Mutex<()> = Mutex::new(());
static CACHE: Mutex<Option<(HashMap<String, gdk::Texture>, VecDeque<String>)>> = Mutex::new(None);
const CACHE_MAX: usize = 48;

fn file(name: &str) -> PathBuf {
    paths::photos_dir().join(name)
}

/// Photo names are our own UUID file names; anything else (paths, "..") is refused.
pub fn safe_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".jpg") else { return false };
    (1..=64).contains(&stem.len()) && stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn evict(name: &str) {
    if let Some((map, order)) = CACHE.lock().unwrap().as_mut() {
        let prefix = format!("{name}@");
        map.retain(|k, _| !k.starts_with(&prefix));
        order.retain(|k| !k.starts_with(&prefix));
    }
}

fn evict_all() {
    *CACHE.lock().unwrap() = None;
}

/// Stores the JPEG [bytes] as photo [name] (a new photo, or one from a backup being restored).
pub fn write(name: &str, bytes: &[u8]) -> bool {
    if !safe_name(name) {
        return false;
    }
    let _g = LOCK.lock().unwrap();
    let out = keys::get(true).and_then(|k| keys::seal(&k, bytes)).unwrap_or_else(|| {
        // (Encrypted as soon as the keyring answers.)
        keys::later(crate::data::store::seal_now);
        bytes.to_vec()
    });
    let ok = paths::write_atomic(&file(name), &out).is_ok();
    evict(name);
    ok
}

/// The photo's JPEG bytes, decrypted when sealed. None when there's no such photo or it can't be opened.
pub fn read(name: &str) -> Option<Vec<u8>> {
    if !safe_name(name) {
        return None;
    }
    let bytes = std::fs::read(file(name)).ok()?;
    if !keys::is_sealed(&bytes) {
        return Some(bytes);
    }
    keys::open(&keys::get(false)?, &bytes)
}

/// Deletes every photo ("Forgot PIN?").
pub fn delete_all() -> bool {
    let _g = LOCK.lock().unwrap();
    if let Ok(rd) = std::fs::read_dir(paths::photos_dir()) {
        for e in rd.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
    evict_all();
    std::fs::read_dir(paths::photos_dir()).is_ok_and(|mut d| d.next().is_none())
}

/// Deletes every photo file except [keep] (after a restore).
pub fn delete_except(keep: &std::collections::BTreeSet<String>) {
    let _g = LOCK.lock().unwrap();
    if let Ok(rd) = std::fs::read_dir(paths::photos_dir()) {
        for e in rd.flatten() {
            if !keep.contains(&e.file_name().to_string_lossy().to_string()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    evict_all();
}

/// Removes photo files nothing refers to any more (older than an hour, so an open editor keeps
/// its new ones).
pub fn sweep(keep: &std::collections::BTreeSet<String>) {
    let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    if let Ok(rd) = std::fs::read_dir(paths::photos_dir()) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            let old = e.metadata().and_then(|m| m.modified()).map(|t| t < cutoff).unwrap_or(false);
            if !keep.contains(&n) && old {
                let _g = LOCK.lock().unwrap();
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Encrypts the photos that are still ordinary JPEGs, one file at a time; safe to stop anywhere.
pub fn seal_all() {
    let Some(key) = keys::get(true) else { return };
    let Ok(rd) = std::fs::read_dir(paths::photos_dir()) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if !n.ends_with(".jpg") {
            continue;
        }
        let _g = LOCK.lock().unwrap();
        let Ok(bytes) = std::fs::read(e.path()) else { continue };
        if keys::is_sealed(&bytes) {
            continue;
        }
        if let Some(sealed) = keys::seal(&key, &bytes) {
            let tmp = e.path().with_file_name(format!("{n}.seal.tmp"));
            if std::fs::write(&tmp, &sealed).is_ok() && std::fs::read(&tmp).ok().and_then(|b| keys::open(&key, &b)).as_deref() == Some(&bytes[..]) {
                let _ = std::fs::rename(&tmp, e.path());
            } else {
                let _ = std::fs::remove_file(&tmp);
            }
        }
    }
}

// ---------- Pictures ----------

/// An RGBA picture in memory.
pub struct Rgba {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

fn texture_rgba(t: &gdk::Texture) -> Rgba {
    let mut dl = gdk::TextureDownloader::new(t);
    dl.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = dl.download_bytes();
    let (w, h) = (t.width() as usize, t.height() as usize);
    let mut px = vec![0u8; w * h * 4];
    for y in 0..h {
        let s = y * stride;
        px[y * w * 4..(y + 1) * w * 4].copy_from_slice(&bytes[s..s + w * 4]);
    }
    Rgba { w, h, px }
}

pub fn rgba_texture(img: &Rgba) -> gdk::Texture {
    gdk::MemoryTexture::new(img.w as i32, img.h as i32, gdk::MemoryFormat::R8g8b8a8, &glib::Bytes::from(&img.px), img.w * 4).upcast()
}

/// Area-average downscale so the longest side is at most [max].
pub fn scale_down(img: &Rgba, max: usize) -> Option<Rgba> {
    let longest = img.w.max(img.h);
    if longest <= max || img.w == 0 || img.h == 0 {
        return None;
    }
    let s = max as f64 / longest as f64;
    let (nw, nh) = (((img.w as f64 * s).round() as usize).max(1), ((img.h as f64 * s).round() as usize).max(1));
    let mut px = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        let y0 = y * img.h / nh;
        let y1 = ((y + 1) * img.h / nh).max(y0 + 1);
        for x in 0..nw {
            let x0 = x * img.w / nw;
            let x1 = ((x + 1) * img.w / nw).max(x0 + 1);
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            // At most 4×4 samples per output pixel keeps big photos quick.
            let sy = ((y1 - y0) / 4).max(1);
            let sx = ((x1 - x0) / 4).max(1);
            let mut yy = y0;
            while yy < y1 {
                let mut xx = x0;
                while xx < x1 {
                    let i = (yy * img.w + xx) * 4;
                    for c in 0..4 {
                        acc[c] += img.px[i + c] as u32;
                    }
                    n += 1;
                    xx += sx;
                }
                yy += sy;
            }
            let o = (y * nw + x) * 4;
            for c in 0..4 {
                px[o + c] = (acc[c] / n.max(1)) as u8;
            }
        }
    }
    Some(Rgba { w: nw, h: nh, px })
}

/// The EXIF orientation of a JPEG (1 = upright), from its APP1 block.
pub fn exif_orientation(jpeg: &[u8]) -> u16 {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return 1;
    }
    let mut i = 2;
    while i + 4 <= jpeg.len() {
        if jpeg[i] != 0xFF {
            return 1;
        }
        let marker = jpeg[i + 1];
        let len = u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
        if marker == 0xDA || len < 2 {
            return 1;
        }
        let seg = &jpeg[(i + 4).min(jpeg.len())..(i + 2 + len).min(jpeg.len())];
        if marker == 0xE1 && seg.starts_with(b"Exif\0\0") {
            let t = &seg[6..];
            if t.len() < 8 {
                return 1;
            }
            let le = &t[0..2] == b"II";
            let u16_at = |o: usize| -> Option<u16> { t.get(o..o + 2).map(|b| if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) }) };
            let u32_at = |o: usize| -> Option<u32> { t.get(o..o + 4).map(|b| if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) }) };
            let Some(ifd) = u32_at(4) else { return 1 };
            let ifd = ifd as usize;
            let Some(n) = u16_at(ifd) else { return 1 };
            for k in 0..n as usize {
                let e = ifd + 2 + k * 12;
                if u16_at(e) == Some(0x0112) {
                    return u16_at(e + 8).filter(|o| (1..=8).contains(o)).unwrap_or(1);
                }
            }
            return 1;
        }
        i += 2 + len;
    }
    1
}

/// Turns a picture upright for its EXIF orientation.
pub fn orient(img: Rgba, o: u16) -> Rgba {
    if o <= 1 || o > 8 {
        return img;
    }
    let (w, h) = (img.w, img.h);
    let swap = o >= 5;
    let (nw, nh) = if swap { (h, w) } else { (w, h) };
    let mut px = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match o {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (h - 1 - y, x),
                7 => (h - 1 - y, w - 1 - x),
                _ => (y, w - 1 - x),
            };
            let s = (y * w + x) * 4;
            let d = (ny * nw + nx) * 4;
            px[d..d + 4].copy_from_slice(&img.px[s..s + 4]);
        }
    }
    Rgba { w: nw, h: nh, px }
}

pub fn encode_jpeg(img: &Rgba, quality: u8) -> Option<Vec<u8>> {
    let mut out = vec![];
    let enc = jpeg_encoder::Encoder::new(&mut out, quality);
    enc.encode(&img.px, img.w as u16, img.h as u16, jpeg_encoder::ColorType::Rgba).ok()?;
    Some(out)
}

fn decode(bytes: &[u8]) -> Option<Rgba> {
    if !crate::picsize::opens(bytes, crate::picsize::OWN) {
        return None;
    }
    let t = gdk::Texture::from_bytes(&glib::Bytes::from(bytes)).ok()?;
    let img = texture_rgba(&t);
    Some(orient(img, exif_orientation(bytes)))
}

/// Stores a picture from the camera: downscaled, as a JPEG. Returns its file name.
pub fn import_rgba(img: Rgba) -> Option<String> {
    let img = scale_down(&img, MAX_SIDE).unwrap_or(img);
    let jpeg = encode_jpeg(&img, 88)?;
    let name = format!("{}.jpg", crate::data::model::new_id());
    write(&name, &jpeg).then_some(name)
}

/// Copies a picked picture in: upright, downscaled to at most 2560 px, as a JPEG. Returns its name.
pub fn import_file(path: &std::path::Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > 200 * 1024 * 1024 {
        return None;
    }
    import_rgba(decode(&bytes)?)
}

/// A texture of at most [max_side] px for lists and the viewer. Reads and decodes the file: call
/// it off the main thread.
pub fn thumbnail(name: &str, max_side: usize) -> Option<gdk::Texture> {
    let key = format!("{name}@{max_side}");
    if let Some((map, _)) = CACHE.lock().unwrap().as_ref()
        && let Some(t) = map.get(&key) {
            return Some(t.clone());
        }
    let jpeg = read(name)?;
    let img = decode(&jpeg)?;
    let img = scale_down(&img, max_side).unwrap_or(img);
    let t = rgba_texture(&img);
    if max_side <= 1024 {
        let mut c = CACHE.lock().unwrap();
        let (map, order) = c.get_or_insert_with(Default::default);
        map.insert(key.clone(), t.clone());
        order.push_back(key);
        while order.len() > CACHE_MAX {
            if let Some(k) = order.pop_front() {
                map.remove(&k);
            }
        }
    }
    Some(t)
}

/// The thumbnail if it's already in memory (no disk access).
pub fn cached(name: &str, max_side: usize) -> Option<gdk::Texture> {
    CACHE.lock().unwrap().as_ref().and_then(|(m, _)| m.get(&format!("{name}@{max_side}")).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(safe_name("0b5c1c8e-1d2f-4c7a-9a3b-1234567890ab.jpg"));
        assert!(!safe_name("../x.jpg"));
        assert!(!safe_name("a.png"));
    }

    #[test]
    fn orientation() {
        let img = Rgba { w: 2, h: 1, px: vec![1, 1, 1, 1, 2, 2, 2, 2] };
        let r = orient(img, 6);
        assert_eq!((r.w, r.h), (1, 2));
        assert_eq!(r.px[0], 1);
        let s = scale_down(&Rgba { w: 4000, h: 2000, px: vec![9; 4000 * 2000 * 4] }, 2560).unwrap();
        assert_eq!((s.w, s.h), (2560, 1280));
        assert_eq!(s.px[0], 9);
    }
}
