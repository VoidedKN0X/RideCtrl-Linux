// SPDX-License-Identifier: GPL-3.0-only
//! Backup and export (BackupScreen.kt): one file with every log and photo (optionally encrypted
//! with a password), restore from such a file, automatic backups into a folder, and CSV files for
//! spreadsheets. Files are picked with the file chooser.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::data::autobackup::{self, Problem};
use crate::data::backup::{self, BackupError, CsvLog, ReadBackup, MIN_PASSWORD};
use crate::data::settings::{self, AutoBackupEvery};
use crate::data::units::Fmt;
use crate::data::{date, photos, store};
use crate::events::{self, Event};
use crate::i18n::{f, plural, t};
use crate::rt;
use crate::ui::logs::save_file;
use crate::ui::widgets::*;
use crate::ui::window::Window;

pub fn page(win: &Window) -> adw::NavigationPage {
    let busy = adw::Spinner::builder().visible(false).build();
    let (w, b) = (win.clone(), busy.clone());
    let body = live_column(move |col| build(&w, col, &b));
    // For checking a restore on a device without the file chooser: RIDECTRL_RESTORE=<file>.
    if let Ok(p) = crate::hook!("RIDECTRL_RESTORE") {
        unsafe { std::env::remove_var("RIDECTRL_RESTORE") };
        let (w, b) = (win.clone(), busy.clone());
        glib::timeout_add_local_once(std::time::Duration::from_secs(1), move || restore_path(&w, &b, p.into()));
    }
    sub_page(t("Backup and export"), "backup", &body, vec![busy.upcast()])
}

fn set_busy(s: &adw::Spinner, on: bool) {
    s.set_visible(on);
}

fn build(win: &Window, col: &gtk::Box, busy: &adw::Spinner) {
    let data = store::data();
    let s = settings::load();
    let (g, lb) = list_group(Some(t("Backup")), Some(t("Saved where you choose with the file chooser; sync it to your own server if you like. It holds your logs, photos and units, never the app lock PIN. Restoring replaces everything on this phone.")));
    let (w, b) = (win.clone(), busy.clone());
    // The password-protected backup comes first (it holds frame numbers, plates and documents); the
    // plain one stays, for other programs, with what that means said beside it.
    lb.append(&nav_row(t("Back up to a file"), Some(&f("{vehicles} vehicles, {photos} photos, locked with a password (AES-256-GCM, PBKDF2)", &[("vehicles", &data.vehicles.len()), ("photos", &data.photo_names().len())])), Some("system-lock-screen-symbolic"), move || {
        let (w2, b2) = (w.clone(), b.clone());
        password_dialog(&w, t("Backup password"), &f("At least {n} characters. It can't be recovered: without it the backup can't be opened.", &[("n", &MIN_PASSWORD)]), true, move |pw| start_backup(&w2, &b2, Some(pw)));
    }));
    let (w, b) = (win.clone(), busy.clone());
    lb.append(&nav_row(t("Back up without a password"), Some(t("A plain .zip any program can open: whoever gets the file can read your frame numbers, plates and documents.")), Some("document-save-symbolic"), move || start_backup(&w, &b, None)));
    let (w, b) = (win.clone(), busy.clone());
    lb.append(&nav_row(t("Restore from a file"), Some(t("A .zip or encrypted .ridectrl backup")), Some("document-revert-symbolic"), move || restore(&w, &b)));
    col.append(&g);

    // Automatic backups.
    let st = autobackup::status();
    let mut footer = vec![t("The same file as \"Back up to a file\", made by itself during the night into your folder. Only RideCtrl's own automatic backups (RideCtrl-auto-…) are removed when there are more than you keep. Restore one with Restore from a file.").to_string()];
    let fmt = Fmt::current();
    if s.auto_backup_folder.is_some() {
        footer.push(match st.last_ok {
            Some(ms) => f("Last automatic backup: {date}", &[("date", &fmt.date_time(ms))]),
            None => t("No automatic backup made yet.").to_string(),
        });
        if let Some(p) = st.problem {
            footer.push(
                match p {
                    Problem::NoFolder | Problem::FolderGone => t("The last try failed: the folder can't be reached any more. Pick it again."),
                    Problem::LogsUnreadable => t("The last try was skipped: your logs can't be opened."),
                    Problem::NoPassword => t("The last try failed: the saved password couldn't be read. Turn encryption off and on again."),
                    Problem::WriteFailed => t("The last try failed while writing the file."),
                }
                .to_string(),
            );
        }
    }
    let (g, lb) = list_group(Some(t("Automatic backups")), Some(&footer.join("\n")));
    let w = win.clone();
    lb.append(&nav_row(t("Backup folder"), Some(s.auto_backup_folder.as_deref().unwrap_or(t("Pick a folder to turn automatic backups on"))), Some("folder-symbolic"), move || pick_folder(&w)));
    if s.auto_backup_folder.is_some() {
        let w = win.clone();
        let every = s.auto_backup;
        lb.append(&nav_row(t("How often"), Some(every_label(every)), Some("preferences-system-time-symbolic"), move || {
            choice_sheet(w.widget(), t("How often"), AutoBackupEvery::ALL.iter().map(|e| (*e, every_label(*e).to_string())).collect(), Some(every), |e| {
                settings::update(|s| s.auto_backup = e);
                crate::bg::update();
                events::emit(Event::Settings);
            });
        }));
        let w = win.clone();
        let keep = s.auto_backup_keep;
        let keep_label = |n: i32| plural(n as i64, "The newest {n} backup", "The newest {n} backups", &[]);
        lb.append(&nav_row(t("Keep"), Some(&keep_label(keep)), Some("package-x-generic-symbolic"), move || {
            choice_sheet(w.widget(), t("Keep"), [3, 5, 10, 20].iter().map(|n| (*n, keep_label(*n))).collect(), Some(keep), |n| {
                settings::update(|s| s.auto_backup_keep = n);
                events::emit(Event::Settings);
            });
        }));
        let w = win.clone();
        lb.append(&switch_row(t("Encrypt with a password"), Some(t("Automatic backups are encrypted like an \"Encrypted backup\". The password is kept on this phone, encrypted.")), Some("system-lock-screen-symbolic"), autobackup::has_password(), move |on| {
            if !on {
                autobackup::clear_password();
                return;
            }
            let w2 = w.clone();
            let d = password_dialog(&w, t("Password for automatic backups"), &f("At least {n} characters. You need it to restore these backups: write it down somewhere safe.", &[("n", &MIN_PASSWORD)]), true, move |pw| {
                let w3 = w2.clone();
                rt::spawn(move || autobackup::set_password(&pw), move |ok| {
                    if !ok {
                        w3.toast(t("The password couldn't be saved securely on this phone. Automatic backups stay unencrypted."));
                    }
                    events::emit(Event::Backup);
                });
            });
            // Cancelled: the switch goes back off.
            d.connect_closed(|_| events::emit(Event::Backup));
        }));
        let (w, b) = (win.clone(), busy.clone());
        lb.append(&nav_row(t("Back up now"), None, Some("document-save-symbolic"), move || {
            if b.is_visible() {
                return;
            }
            set_busy(&b, true);
            let (w2, b2) = (w.clone(), b.clone());
            rt::spawn(|| autobackup::run_if_due(true), move |problem| {
                set_busy(&b2, false);
                if problem.is_none() {
                    w2.toast(t("Backup saved"));
                }
                events::emit(Event::Backup);
            });
        }));
    }
    col.append(&g);

    let (g, lb) = list_group(Some(t("Export for spreadsheets (CSV)")), Some(t("Every vehicle in one file per log, in km, litres and °C. For reading elsewhere; restore uses the backup file.")));
    for (title, icon_name, log, name) in [
        (t("Fuel log"), "ridectrl-fuel-symbolic", CsvLog::Fuel, "fuel"),
        (t("Services"), "ridectrl-wrench-symbolic", CsvLog::Services, "services"),
        (t("Parts inventory"), "package-x-generic-symbolic", CsvLog::Parts, "parts"),
        (t("Temperature readings"), "ridectrl-thermo-symbolic", CsvLog::Temperatures, "temperatures"),
    ] {
        let w = win.clone();
        lb.append(&nav_row(title, None, Some(icon_name), move || {
            let w2 = w.clone();
            save_file(&w, &format!("RideCtrl-{name}-{}.csv", date::today().iso()), "text/csv", move |path| {
                let text = backup::csv(&store::data(), log, &settings::load().currency);
                let ok = std::fs::write(&path, text.as_bytes()).is_ok();
                w2.toast(if ok { t("CSV saved") } else { t("Couldn't save the file") });
            });
        }));
    }
    col.append(&g);
}

fn every_label(e: AutoBackupEvery) -> &'static str {
    match e {
        AutoBackupEvery::Off => t("Off"),
        AutoBackupEvery::Daily => t("Every day"),
        AutoBackupEvery::Weekly => t("Every week"),
    }
}

fn start_backup(win: &Window, busy: &adw::Spinner, password: Option<String>) {
    if busy.is_visible() {
        return;
    }
    let name = format!("RideCtrl-{}.{}", date::today().iso(), if password.is_some() { "ridectrl" } else { "zip" });
    let (w, b) = (win.clone(), busy.clone());
    let mime = if password.is_some() { "application/octet-stream" } else { "application/zip" };
    save_file(win, &name, mime, move |path| {
        set_busy(&b, true);
        let data = store::data();
        let s = settings::load();
        let pw = password.clone();
        let (w2, b2) = (w.clone(), b.clone());
        rt::spawn(
            move || {
                let bytes = backup::build(&data, &s, pw.as_deref()).ok()?;
                let tmp = path.with_extension("part");
                std::fs::write(&tmp, &bytes).ok()?;
                std::fs::rename(&tmp, &path).ok()
            },
            move |ok| {
                set_busy(&b2, false);
                w2.toast(if ok.is_some() { t("Backup saved") } else { t("Couldn't save the file") });
            },
        );
    });
}

fn restore(win: &Window, busy: &adw::Spinner) {
    if busy.is_visible() {
        return;
    }
    crate::data::lock::expect_return();
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("RideCtrl"));
    filter.add_suffix("zip");
    filter.add_suffix("ridectrl");
    filters.append(&filter);
    let all = gtk::FileFilter::new();
    all.set_name(Some("*"));
    all.add_pattern("*");
    filters.append(&all);
    let fd = gtk::FileDialog::builder().title(t("Restore from a file")).filters(&filters).modal(true).build();
    let (w, b) = (win.clone(), busy.clone());
    fd.open(Some(win.widget()), gio::Cancellable::NONE, move |r| {
        let Ok(file) = r else { return };
        let Some(path) = file.path() else { return };
        restore_path(&w, &b, path);
    });
}

fn restore_path(w: &Window, b: &adw::Spinner, path: std::path::PathBuf) {
    {
        set_busy(b, true);
        let (w2, b2) = (w.clone(), b.clone());
        rt::spawn(
            move || {
                let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                if len > backup::MAX_BYTES {
                    return Err(BackupError::TooBig);
                }
                std::fs::read(&path).map_err(|_| BackupError::NotABackup)
            },
            move |bytes| {
                set_busy(&b2, false);
                match bytes {
                    Ok(bytes) => read(&w2, &b2, Rc::new(bytes), None),
                    Err(e) => problem(&w2, e),
                }
            },
        );
    }
}

fn read(win: &Window, busy: &adw::Spinner, bytes: Rc<Vec<u8>>, password: Option<String>) {
    set_busy(busy, true);
    let (w, b) = (win.clone(), busy.clone());
    let owned = (*bytes).clone();
    rt::spawn(move || backup::read(&owned, password.as_deref()), move |r| {
        set_busy(&b, false);
        match r {
            Ok(rb) => confirm_restore(&w, &b, rb),
            Err(BackupError::NeedsPassword) => {
                let (w2, b2) = (w.clone(), b.clone());
                password_dialog(&w, t("Encrypted backup"), t("Enter the password this backup was made with."), false, move |pw| read(&w2, &b2, bytes.clone(), Some(pw)));
            }
            Err(e) => problem(&w, e),
        }
    });
}

fn problem(win: &Window, e: BackupError) {
    let text = match e {
        BackupError::WrongPassword => t("Wrong password, or the file is damaged. Nothing was changed."),
        BackupError::Newer => t("This backup was made by a newer RideCtrl. Update the app first."),
        BackupError::Damaged => t("The backup is damaged or incomplete. Nothing was changed."),
        BackupError::TooBig => t("The file is too big to be a RideCtrl backup."),
        _ => t("This file isn't a RideCtrl backup."),
    };
    let d = adw::AlertDialog::new(Some(t("Can't restore")), Some(text));
    d.add_responses(&[("ok", t("OK"))]);
    d.present(Some(win.widget()));
}

fn confirm_restore(win: &Window, busy: &adw::Spinner, rb: ReadBackup) {
    let m = &rb.manifest;
    let fmt = Fmt::current();
    let body = f(
        "Made {date}: {vehicles} vehicles, {entries} log entries, {photos} photos. Everything on this phone is replaced. The app lock stays as it is.",
        &[("date", &fmt.date_time(m.created)), ("vehicles", &m.data.vehicles.len()), ("entries", &m.entry_count()), ("photos", &rb.photos.len())],
    );
    let (w, b) = (win.clone(), busy.clone());
    let rb = Rc::new(std::cell::RefCell::new(Some(rb)));
    confirm(win.widget(), t("Restore this backup?"), &body, t("Replace and restore"), true, move || {
        let Some(rb) = rb.borrow_mut().take() else { return };
        set_busy(&b, true);
        let (w2, b2) = (w.clone(), b.clone());
        let ReadBackup { manifest, photos: pics } = rb;
        let keep = manifest.data.photo_names();
        // Photos first, then the data that refers to them; old photos go afterwards.
        rt::spawn(
            move || {
                for (name, bytes) in &pics {
                    photos::write(name, bytes);
                }
                manifest
            },
            move |manifest| {
                let data = manifest.data.clone();
                store::replace_all(data);
                let k = keep.clone();
                std::thread::spawn(move || {
                    store::flush();
                    photos::delete_except(&k);
                });
                settings::update(|s| manifest.apply_to(s));
                events::emit(Event::Settings);
                set_busy(&b2, false);
                w2.toast(t("Backup restored"));
            },
        );
    });
}

/// Asks for a password (twice when setting one, at least 8 characters).
fn password_dialog(win: &Window, title: &str, body: &str, twice: bool, on: impl Fn(String) + 'static) -> adw::AlertDialog {
    let first = adw::PasswordEntryRow::builder().title(t("Password")).build();
    let second = adw::PasswordEntryRow::builder().title(t("Password again")).build();
    let lb = gtk::ListBox::builder().css_classes(["boxed-list"]).selection_mode(gtk::SelectionMode::None).build();
    lb.append(&first);
    let mismatch = gtk::Label::builder().label(t("The passwords don't match")).css_classes(["error"]).visible(false).xalign(0.0).build();
    let bx = vbox(8);
    bx.append(&lb);
    if twice {
        lb.append(&second);
        bx.append(&mismatch);
    }
    let d = adw::AlertDialog::new(Some(title), Some(body));
    d.set_extra_child(Some(&bx));
    d.add_responses(&[("cancel", t("Cancel")), ("ok", t("OK"))]);
    d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    d.set_close_response("cancel");
    d.set_response_enabled("ok", false);
    let check = {
        let (d, a, b, mm) = (d.clone(), first.clone(), second.clone(), mismatch.clone());
        move || {
            let (x, y) = (a.text().to_string(), b.text().to_string());
            let ok = if twice { x.chars().count() >= MIN_PASSWORD && x == y } else { !x.is_empty() };
            mm.set_visible(twice && !y.is_empty() && x != y);
            d.set_response_enabled("ok", ok);
        }
    };
    let check = Rc::new(check);
    let c = check.clone();
    first.connect_changed(move |_| c());
    second.connect_changed(move |_| check());
    let a = first.clone();
    d.connect_response(None, move |d, r| {
        if r == "ok" {
            let pw = a.text().to_string();
            d.set_extra_child(None::<&gtk::Widget>);
            on(pw);
        }
    });
    d.present(Some(win.widget()));
    let _ = glib::idle_add_local_once(move || {
        first.grab_focus();
    });
    d
}

/// Picks the folder automatic backups go into; turns them on (weekly) when they were off.
fn pick_folder(win: &Window) {
    crate::data::lock::expect_return();
    let fd = gtk::FileDialog::builder().title(t("Backup folder")).modal(true).build();
    if let Some(dir) = settings::load().auto_backup_folder {
        fd.set_initial_folder(Some(&gio::File::for_path(dir)));
    }
    let w = win.clone();
    fd.select_folder(Some(win.widget()), gio::Cancellable::NONE, move |r| {
        let Ok(folder) = r else { return };
        let Some(path) = folder.path() else {
            w.toast(t("RideCtrl can't keep access to that folder. Pick another one."));
            return;
        };
        settings::update(|s| {
            s.auto_backup_folder = Some(path.display().to_string());
            if s.auto_backup == AutoBackupEvery::Off {
                s.auto_backup = AutoBackupEvery::Weekly;
            }
        });
        crate::bg::update();
        events::emit(Event::Settings);
    });
}
