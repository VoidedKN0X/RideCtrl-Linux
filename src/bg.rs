// SPDX-License-Identifier: GPL-3.0-only
//! RideCtrl's own background work (ReminderReceiver, AutoBackupReceiver/AutoBackupJob), running
//! while RideCtrl runs, also with the window closed (started at login with --background while
//! reminders or automatic backups are on):
//!
//! - the daily reminder check from 09:00, and a check a few seconds after every change to the logs;
//! - the automatic backup when it's due, from 03:00, waiting while the battery is low.

use std::cell::{Cell, RefCell};

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::data::{autobackup, date, paths, reminders, settings, store};

thread_local! {
    static HOLD: RefCell<Option<gio::ApplicationHoldGuard>> = const { RefCell::new(None) };
    static CHECK_SOON: RefCell<Option<glib::SourceId>> = const { RefCell::new(None) };
    static BACKING_UP: Cell<bool> = const { Cell::new(false) };
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

/// Whether RideCtrl has to keep running (and start at login): reminders on, or automatic backups.
pub fn wanted() -> bool {
    let s = settings::load();
    s.reminders || (s.auto_backup != settings::AutoBackupEvery::Off && s.auto_backup_folder.is_some())
}

/// Keeps the app running with the window closed while background work is wanted.
pub fn update() {
    let want = wanted();
    if let Some(app) = crate::app::get() {
        HOLD.with(|h| {
            let mut h = h.borrow_mut();
            if want && h.is_none() {
                *h = Some(app.hold());
            } else if !want {
                *h = None;
            }
        });
    }
    set_autostart(want);
}

/// Runs RideCtrl at login with --background while reminders or automatic backups need it.
fn set_autostart(on: bool) {
    if std::env::var_os("RIDECTRL_DATA").is_some() || crate::test_mode() {
        return;
    }
    let dir = glib::user_config_dir().join("autostart");
    let file = dir.join(format!("{}.Background.desktop", crate::app_id()));
    if !on {
        let _ = std::fs::remove_file(file);
        return;
    }
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "ridectrl".into());
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(
        file,
        format!("[Desktop Entry]\nType=Application\nName=RideCtrl (reminders and backups)\nComment=Maintenance and document reminders, and automatic backups\nExec={exe} --background\nIcon=com.vknxworks.RideCtrl\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n"),
    );
}

fn last_check_path() -> std::path::PathBuf {
    paths::files_dir().join("reminders_last_check")
}

/// Starts the checks once the logs are loaded.
pub fn start() {
    if STARTED.with(|s| s.replace(true)) {
        return;
    }
    update();
    glib::timeout_add_seconds_local(60, || {
        tick();
        glib::ControlFlow::Continue
    });
    glib::idle_add_local_once(tick);
}

fn tick() {
    if !store::ready() {
        return;
    }
    let (h, _) = date::now_hm();
    // The daily reminder check.
    if reminders::enabled() && !store::unreadable() && h >= reminders::CHECK_HOUR {
        let today = date::today().iso();
        let last = std::fs::read_to_string(last_check_path()).unwrap_or_default();
        if last.trim() != today {
            reminders::check(&store::data());
            let _ = std::fs::write(last_check_path(), &today);
        }
    }
    // The automatic backup.
    if h >= autobackup::RUN_HOUR && autobackup::due() && !BACKING_UP.with(|b| b.get()) && !autobackup::battery_low() {
        BACKING_UP.with(|b| b.set(true));
        crate::rt::spawn(
            || autobackup::run_if_due(false),
            |_| {
                BACKING_UP.with(|b| b.set(false));
                crate::events::emit(crate::events::Event::Backup);
            },
        );
    }
}

/// A new odometer value (a fill, a reading, a trip) can reach a service's km limit: check a few
/// seconds after the last change instead of waiting for the daily check.
pub fn data_changed() {
    CHECK_SOON.with(|c| {
        if let Some(id) = c.borrow_mut().take() {
            id.remove();
        }
        let id = glib::timeout_add_seconds_local_once(3, || {
            CHECK_SOON.with(|c| c.borrow_mut().take());
            if reminders::enabled() && store::ready() && !store::unreadable() {
                reminders::check(&store::data());
            }
        });
        c.replace(Some(id));
    });
}
