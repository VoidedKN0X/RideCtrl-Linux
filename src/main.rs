// SPDX-License-Identifier: GPL-3.0-only
//! RideCtrl for Linux phones: an offline maintenance, fuel and mod log for your scooter, motorbike
//! or car, on GTK4/libadwaita. It never goes online.

/// A test or debug hook from the environment (`RIDECTRL_TAB`, …): only in builds with the
/// `testhooks` feature (and unit tests); release builds don't read (or contain) them.
#[macro_export]
macro_rules! hook {
    ($name:literal) => {{
        #[cfg(any(test, feature = "testhooks"))]
        let v = std::env::var($name);
        #[cfg(not(any(test, feature = "testhooks")))]
        let v: Result<String, std::env::VarError> = Err(std::env::VarError::NotPresent);
        v
    }};
}

mod app;
mod bg;
mod camera;
mod data;
mod events;
mod haptic;
mod i18n;
// (Shared: each app uses the part it needs.)
#[allow(dead_code)]
mod intact;
mod picsize;
mod ntfyctrl;
mod pdf;
mod rt;
mod saved;
mod theme;
mod ui;

use adw::prelude::*;
use gtk::{gio, glib};

pub const APP_ID: &str = "com.vknxworks.RideCtrl";

/// The app id; test runs (RIDECTRL_TEST=1) have their own, so they never talk to a running RideCtrl,
/// its keyring items or its autostart entry.
pub fn app_id() -> &'static str {
    if test_mode() { "com.vknxworks.RideCtrl.Test" } else { APP_ID }
}

pub fn test_mode() -> bool {
    if !cfg!(any(test, feature = "testhooks")) {
        return false;
    }
    static T: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *T.get_or_init(|| crate::hook!("RIDECTRL_TEST").map(|v| !v.is_empty() && v != "0").unwrap_or(false))
}


/// This program's path for desktop entries (autostart, "Open with"): the installed
/// ~/.local/bin/ridectrl when it is there, otherwise the running file, never with the " (deleted)"
/// that /proc/self/exe shows while an update replaces it.
pub fn exe_path() -> String {
    let installed = gtk::glib::home_dir().join(".local/bin/ridectrl");
    let cur = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let cur = cur.strip_suffix(" (deleted)").unwrap_or(&cur).to_string();
    if installed.is_file() && (cur.is_empty() || !std::path::Path::new(&cur).is_file() || cur.ends_with("/.local/bin/ridectrl")) {
        return installed.to_string_lossy().to_string();
    }
    if cur.is_empty() { "ridectrl".to_string() } else { cur }
}

/// Reads the logs, and goes on asking a keyring that doesn't answer (without another question about its password, see
/// guard.rs), in [wait] seconds and then less often.
fn read_logs(wait: u32) {
    rt::spawn(data::store::open, move |there| {
        if !there {
            bg::not_yet();
            if let Some(w) = ui::window::Window::current() {
                w.waits();
            }
            glib::timeout_add_seconds_local_once(wait, move || read_logs((wait * 2).min(30)));
            return;
        }
        events::emit(events::Event::Data);
        bg::start();
        if let Some(w) = ui::window::Window::current() {
            w.data_ready();
        }
        // Photos nothing refers to any more go; photos from before encryption are sealed now.
        // Never with logs that couldn't be opened: the photos must survive for a restore.
        if !data::store::unreadable() {
            let d = data::store::data();
            std::thread::spawn(move || {
                // (Nor with logs of which a part couldn't be read.)
                if !d.vehicles.is_empty() && data::store::complete() {
                    data::photos::sweep(&d.photo_names());
                }
                data::photos::seal_all();
            });
        }
    });
}

fn main() -> glib::ExitCode {
    // The main thread owns the main context from here on: a thread that is ready before run() starts would take it otherwise, and the app wouldn't open.
    let context = gtk::glib::MainContext::default();
    let _main = context.acquire();
    data::guard::harden_process();
    let _ = rt::rt();
    // How the lock's file is, before anything is written.
    data::lock::init();
    // "Forgot PIN?" that was cut off is finished before anything shows.
    if data::reset::pending() {
        data::reminders::reset();
        rt::rt().block_on(data::reset::run());
    }
    // The app lock's state in the keyring and in the app's files are brought in line, off the start
    // path (it asks the keyring). A lock that was taken off by deleting a file comes back on.
    std::thread::spawn(|| {
        let turned_on = data::lock::reconcile();
        gtk::glib::MainContext::default().invoke(move || ui::lock::settled(turned_on));
    });
    gio::resources_register_include!("ridectrl.gresource").expect("bundled resources");
    let app = adw::Application::builder().application_id(app_id()).flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    app.connect_startup(|app| {
        // The phone locks its screen or goes to sleep: RideCtrl locks with it.
        data::guard::on_screen_lock(|| {
            if data::lock::enabled() {
                match ui::window::Window::current() {
                    Some(w) => w.show_lock(),
                    None => data::lock::lock(),
                }
            }
        });
        app::set(app);
        #[cfg(feature = "testhooks")]
        ui::soak::font("RIDECTRL_TEST_FONT");
        events::init();
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::IconTheme::for_display(&display).add_resource_path("/com/vknxworks/RideCtrl/icons");
        }
        let s = data::settings::load();
        theme::init("/com/vknxworks/RideCtrl", &s.theme, s.wallpaper_colour, s.reduce_transparency);
        install_actions(app);
        // NtfyCtrl's timer wakes RideCtrl (without a window) for the daily reminder check and the backup.
        ntfyctrl::install_action(app, bg::on_wake);
        // Kept running from the start while reminders or automatic backups need it (--background).
        bg::update();
        // The logs are read on a worker thread (the keyring may take a moment).
        read_logs(3);
        // Mostly they are there before anything could be read.
        glib::timeout_add_local_once(std::time::Duration::from_secs(1), || {
            if !data::store::ready() {
                data::store::set_waiting();
                if let Some(w) = ui::window::Window::current() {
                    w.show_main();
                }
            }
        });
    });
    // The .desktop actions (Android's app shortcuts): ridectrl --shortcut fuel|premix|temp.
    app.connect_command_line(|app, cl| {
        let args: Vec<String> = cl.arguments().iter().skip(1).map(|a| a.to_string_lossy().to_string()).collect();
        if args.iter().any(|a| a == "--help" || a == "-h") {
            cl.print_literal("Usage: ridectrl [--shortcut fuel|premix|temp | --background]\n\n  --shortcut fuel     add fuel for the main vehicle\n  --shortcut premix   open the premix calculator\n  --shortcut temp     add a temperature reading for the main vehicle\n  --background        start without a window (reminders and automatic backups)\n");
            return glib::ExitCode::SUCCESS;
        }
        let background = args.iter().any(|a| a == "--background");
        let shortcut = args.iter().position(|a| a == "--shortcut").and_then(|i| args.get(i + 1).cloned());
        activate(app, !background || shortcut.is_some(), shortcut);
        glib::ExitCode::SUCCESS
    });
    app.connect_shutdown(|_| {
        data::store::flush();
        data::keys::last_try(data::store::seal_now);
    });
    let args: Vec<String> = std::env::args().collect();
    app.run_with_args(&args)
}

fn activate(app: &adw::Application, show: bool, action: Option<String>) {
    let w = match ui::window::Window::current() {
        Some(w) => w,
        None if !show => return,
        None => {
            let w = ui::window::Window::new(app);
            w.start();
            w
        }
    };
    if show {
        // Locked before it's on the screen again, not once it is.
        if data::lock::needs_unlock() {
            w.show_lock();
        }
        w.present();
    }
    if let Some(a) = action {
        w.open_action(&a);
    }
}

fn install_actions(app: &adw::Application) {
    let quit = gio::SimpleAction::new("quit", None);
    quit.connect_activate(|_, _| {
        if let Some(a) = app::get() {
            a.quit();
        }
    });
    app.add_action(&quit);
    app.set_accels_for_action("app.quit", &["<Ctrl>q"]);
    let show = gio::SimpleAction::new("show", None);
    show.connect_activate(|_, _| {
        if let Some(a) = app::get() {
            activate(&a, true, None);
        }
    });
    app.add_action(&show);
    // A reminder was tapped: "maintenance:<vehicle>" or "docs:<vehicle>".
    let open = gio::SimpleAction::new("open-action", Some(glib::VariantTy::STRING));
    open.connect_activate(|_, v| {
        let Some(a) = v.and_then(|v| v.get::<String>()) else { return };
        if let Some(app) = app::get() {
            activate(&app, true, Some(a));
        }
    });
    app.add_action(&open);
}
