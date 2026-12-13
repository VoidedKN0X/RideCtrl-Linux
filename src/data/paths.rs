// SPDX-License-Identifier: GPL-3.0-only
//! Where RideCtrl keeps things. Everything private lives in ~/.local/share/ridectrl (Android's
//! filesDir, readable only by you): data.json, the photos, the app lock's state and the sealed
//! password for automatic backups. Settings live in ~/.config/ridectrl.

use std::path::{Path, PathBuf};

fn ensure(p: PathBuf) -> PathBuf {
    let _ = std::fs::create_dir_all(&p);
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700));
    p
}

/// Private app storage. RIDECTRL_DATA points it elsewhere (tests and checks on a device).
pub fn files_dir() -> PathBuf {
    if let Ok(d) = std::env::var("RIDECTRL_DATA") {
        return ensure(PathBuf::from(d));
    }
    ensure(gtk::glib::user_data_dir().join("ridectrl"))
}

pub fn photos_dir() -> PathBuf {
    ensure(files_dir().join("photos"))
}

pub fn config_dir() -> PathBuf {
    if let Ok(d) = std::env::var("RIDECTRL_DATA") {
        return ensure(PathBuf::from(d).join("config"));
    }
    ensure(gtk::glib::user_config_dir().join("ridectrl"))
}

/// Writes through a temporary file, sync and a rename, so a crash never leaves half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_file_name(format!("{}.tmp", path.file_name().and_then(|n| n.to_str()).unwrap_or("file")));
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    if let Some(d) = path.parent() {
        if let Ok(f) = std::fs::File::open(d) {
            let _ = f.sync_all();
        }
    }
    Ok(())
}

/// A file name part without characters file systems choke on ("[^A-Za-z0-9._-]+" → "-").
pub fn safe_part(name: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
            out.push(c);
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
    }
    let t = out.trim_matches('-').to_string();
    if t.is_empty() { fallback.to_string() } else { t }
}
