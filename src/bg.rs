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
    /// What keeps a process alive that NtfyCtrl started only for a check, until the check is done.
    static WOKEN: RefCell<Option<crate::ntfyctrl::Work>> = const { RefCell::new(None) };
}

/// NtfyCtrl's shared timer does the daily checks (it is installed and switched on), so RideCtrl
/// doesn't stay running for them.
pub fn via_ntfyctrl() -> bool {
    crate::ntfyctrl::in_use()
}

/// What RideCtrl hands to NtfyCtrl: a wake-up at the reminder hour and one at the backup hour.
fn registration(reminders: bool, backups: bool) -> crate::ntfyctrl::Registration {
    let mut extra = vec![];
    if reminders {
        extra.push(crate::ntfyctrl::Extra { kind: "reminders".into(), every_min: 0, first_after_s: 60, daily_at_min: Some(reminders::CHECK_HOUR * 60) });
    }
    if backups {
        extra.push(crate::ntfyctrl::Extra { kind: "backup".into(), every_min: 0, first_after_s: 120, daily_at_min: Some(autobackup::RUN_HOUR * 60) });
    }
    crate::ntfyctrl::Registration {
        name: "RideCtrl",
        enabled: reminders || backups,
        topics: vec![],
        check_every_min: 0,
        first_check_after_s: 0,
        push_min_gap_s: 0,
        extra_checks: extra,
        resident: false,
        background_args: vec![],
        categories: vec![],
        settings_action: String::new(),
    }
}

/// NtfyCtrl woke RideCtrl (without a window when it wasn't running): the same checks the minute
/// timer makes, then the process is let go again.
pub fn on_wake(_trigger: crate::ntfyctrl::Trigger, work: crate::ntfyctrl::Work) {
    WOKEN.with(|w| w.replace(Some(work)));
    // The logs may still be loading in a process that has just started: then the first tick does it.
    if store::ready() {
        tick();
    } else if store::waiting() {
        not_yet();
    }
}

/// The logs can't be read yet, as the keyring doesn't answer: a process that NtfyCtrl woke isn't kept for that.
pub fn not_yet() {
    woken_done();
}

fn woken_done() {
    if let Some(w) = WOKEN.with(|w| w.borrow_mut().take()) {
        w.finish();
    }
}

/// Whether RideCtrl has to keep running (and start at login): reminders on, or automatic backups,
/// and "Run in the background" on.
pub fn wanted() -> bool {
    let s = settings::load();
    s.run_in_background && (s.reminders || (s.auto_backup != settings::AutoBackupEvery::Off && s.auto_backup_folder.is_some()))
}

/// Keeps the app running with the window closed while background work is wanted.
pub fn update() {
    let handed_over = via_ntfyctrl();
    let s = settings::load();
    if handed_over && wanted() {
        crate::ntfyctrl::register(&registration(s.reminders, s.auto_backup != settings::AutoBackupEvery::Off && s.auto_backup_folder.is_some()));
    } else {
        crate::ntfyctrl::unregister();
    }
    // With NtfyCtrl doing the timing, RideCtrl neither stays running nor starts at login.
    let want = wanted() && !handed_over;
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
    if crate::hook!("RIDECTRL_DATA").ok().is_some() || crate::test_mode() {
        return;
    }
    let dir = glib::user_config_dir().join("autostart");
    let file = dir.join(format!("{}.Background.desktop", crate::app_id()));
    if !on {
        let _ = std::fs::remove_file(file);
        return;
    }
    let exe = crate::exe_path();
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
    // Woken by NtfyCtrl for this: let the process go when the checks are done (after the backup,
    // when one is written now).
    let woken = WOKEN.with(|w| w.borrow().is_some());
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
                woken_done();
            },
        );
    } else if woken && !BACKING_UP.with(|b| b.get()) {
        woken_done();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ntfyctrl_is_asked_to_do() {
        let r = registration(true, true);
        assert!(r.enabled && !r.resident && r.topics.is_empty() && r.check_every_min == 0);
        assert_eq!(r.extra_checks.iter().map(|x| (x.kind.as_str(), x.daily_at_min, x.every_min)).collect::<Vec<_>>(), [("reminders", Some(540), 0), ("backup", Some(180), 0)]);
        let r = registration(true, false);
        assert_eq!(r.extra_checks.iter().map(|x| x.kind.as_str()).collect::<Vec<_>>(), ["reminders"]);
        let r = registration(false, true);
        assert_eq!(r.extra_checks.iter().map(|x| x.kind.as_str()).collect::<Vec<_>>(), ["backup"]);
        assert!(!registration(false, false).enabled);
    }
}
