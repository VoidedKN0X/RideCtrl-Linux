// SPDX-License-Identifier: GPL-3.0-only
//! Just enough of the zip format for RideCtrl's backups (java.util.zip on Android): writing
//! entries (deflated or stored) and reading them back through the central directory, so files
//! written with data descriptors (as Android's ZipOutputStream does) read fine too.

pub fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *e = c;
        }
        t
    });
    let mut c = 0xFFFF_FFFFu32;
    for b in data {
        c = t[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

struct Central {
    name: Vec<u8>,
    method: u16,
    crc: u32,
    csize: u32,
    usize: u32,
    offset: u32,
}

/// Writes a zip into memory.
pub struct Writer {
    out: Vec<u8>,
    entries: Vec<Central>,
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

impl Writer {
    pub fn new() -> Self {
        Writer { out: vec![], entries: vec![] }
    }

    /// Adds an entry: deflated when [deflate] (text), stored as is otherwise (JPEGs).
    pub fn add(&mut self, name: &str, data: &[u8], deflate: bool) {
        let crc = crc32(data);
        let packed;
        let (method, body): (u16, &[u8]) = if deflate {
            packed = miniz_oxide::deflate::compress_to_vec(data, 6);
            (8, &packed)
        } else {
            (0, data)
        };
        let offset = self.out.len() as u32;
        let o = &mut self.out;
        o.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        o.extend_from_slice(&20u16.to_le_bytes()); // version needed
        o.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 names
        o.extend_from_slice(&method.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes()); // time
        o.extend_from_slice(&0x21u16.to_le_bytes()); // date: 1980-01-01
        o.extend_from_slice(&crc.to_le_bytes());
        o.extend_from_slice(&(body.len() as u32).to_le_bytes());
        o.extend_from_slice(&(data.len() as u32).to_le_bytes());
        o.extend_from_slice(&(name.len() as u16).to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(name.as_bytes());
        o.extend_from_slice(body);
        self.entries.push(Central { name: name.as_bytes().to_vec(), method, crc, csize: body.len() as u32, usize: data.len() as u32, offset });
    }

    pub fn finish(mut self) -> Vec<u8> {
        let cd_start = self.out.len() as u32;
        for e in &self.entries {
            let o = &mut self.out;
            o.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            o.extend_from_slice(&20u16.to_le_bytes()); // made by
            o.extend_from_slice(&20u16.to_le_bytes()); // needed
            o.extend_from_slice(&0x0800u16.to_le_bytes());
            o.extend_from_slice(&e.method.to_le_bytes());
            o.extend_from_slice(&0u16.to_le_bytes());
            o.extend_from_slice(&0x21u16.to_le_bytes());
            o.extend_from_slice(&e.crc.to_le_bytes());
            o.extend_from_slice(&e.csize.to_le_bytes());
            o.extend_from_slice(&e.usize.to_le_bytes());
            o.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
            o.extend_from_slice(&0u16.to_le_bytes()); // extra
            o.extend_from_slice(&0u16.to_le_bytes()); // comment
            o.extend_from_slice(&0u16.to_le_bytes()); // disk
            o.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            o.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            o.extend_from_slice(&e.offset.to_le_bytes());
            o.extend_from_slice(&e.name);
        }
        let cd_size = self.out.len() as u32 - cd_start;
        let n = self.entries.len() as u16;
        let o = &mut self.out;
        o.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&n.to_le_bytes());
        o.extend_from_slice(&n.to_le_bytes());
        o.extend_from_slice(&cd_size.to_le_bytes());
        o.extend_from_slice(&cd_start.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes());
        self.out
    }
}

#[derive(Debug, PartialEq)]
pub enum ZipError {
    NotZip,
    Damaged,
    TooBig,
}

pub struct Entry {
    pub name: String,
    method: u16,
    crc: u32,
    csize: usize,
    usize: usize,
    data_at: usize,
}

fn u16_at(b: &[u8], o: usize) -> Result<u16, ZipError> {
    b.get(o..o + 2).map(|x| u16::from_le_bytes([x[0], x[1]])).ok_or(ZipError::Damaged)
}
fn u32_at(b: &[u8], o: usize) -> Result<u32, ZipError> {
    b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])).ok_or(ZipError::Damaged)
}

/// The entries of a zip, from its central directory.
pub fn entries(b: &[u8]) -> Result<Vec<Entry>, ZipError> {
    if b.len() < 22 || u32_at(b, 0)? != 0x0403_4b50 {
        return Err(ZipError::NotZip);
    }
    let lo = b.len().saturating_sub(22 + 65535);
    let eocd = (lo..=b.len() - 22).rev().find(|&i| u32_at(b, i).ok() == Some(0x0605_4b50)).ok_or(ZipError::Damaged)?;
    let n = u16_at(b, eocd + 10)? as usize;
    let mut p = u32_at(b, eocd + 16)? as usize;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        if u32_at(b, p)? != 0x0201_4b50 {
            return Err(ZipError::Damaged);
        }
        let method = u16_at(b, p + 10)?;
        let crc = u32_at(b, p + 16)?;
        let csize = u32_at(b, p + 20)? as usize;
        let usize_ = u32_at(b, p + 24)? as usize;
        let nlen = u16_at(b, p + 28)? as usize;
        let elen = u16_at(b, p + 30)? as usize;
        let clen = u16_at(b, p + 32)? as usize;
        let off = u32_at(b, p + 42)? as usize;
        let name = String::from_utf8_lossy(b.get(p + 46..p + 46 + nlen).ok_or(ZipError::Damaged)?).to_string();
        if u32_at(b, off)? != 0x0403_4b50 {
            return Err(ZipError::Damaged);
        }
        let data_at = off + 30 + u16_at(b, off + 26)? as usize + u16_at(b, off + 28)? as usize;
        if data_at + csize > b.len() {
            return Err(ZipError::Damaged);
        }
        out.push(Entry { name, method, crc, csize, usize: usize_, data_at });
        p += 46 + nlen + elen + clen;
    }
    Ok(out)
}

/// An entry's contents, refused once it unpacks to more than [limit] bytes.
pub fn read(b: &[u8], e: &Entry, limit: usize) -> Result<Vec<u8>, ZipError> {
    if e.usize > limit {
        return Err(ZipError::TooBig);
    }
    let raw = &b[e.data_at..e.data_at + e.csize];
    let data = match e.method {
        0 => raw.to_vec(),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, limit).map_err(|err| match err.status {
            miniz_oxide::inflate::TINFLStatus::HasMoreOutput => ZipError::TooBig,
            _ => ZipError::Damaged,
        })?,
        _ => return Err(ZipError::Damaged),
    };
    if crc32(&data) != e.crc {
        return Err(ZipError::Damaged);
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut w = Writer::new();
        w.add("ridectrl.json", b"{\"app\":\"RideCtrl\"}", true);
        w.add("photos/a.jpg", &[1, 2, 3, 4, 5], false);
        let z = w.finish();
        let es = entries(&z).unwrap();
        assert_eq!(es.len(), 2);
        assert_eq!(read(&z, &es[0], 1000).unwrap(), b"{\"app\":\"RideCtrl\"}");
        assert_eq!(read(&z, &es[1], 1000).unwrap(), vec![1, 2, 3, 4, 5]);
        assert_eq!(read(&z, &es[0], 3), Err(ZipError::TooBig));
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert!(entries(b"not a zip at all, just text that is long enough").is_err());
    }
}
