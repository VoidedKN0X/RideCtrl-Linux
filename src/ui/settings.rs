// SPDX-License-Identifier: GPL-3.0-only
//! Settings (SettingsScreen.kt), opened from the You page: appearance, privacy and security with
//! the app lock, reminders, and units and currency.

use std::rc::Rc;

use adw::prelude::*;

use crate::data::settings::{self, DistanceUnit, TempUnit, VolumeUnit, LOCK_TIMEOUTS};
use crate::data::units::{currency_name, currency_symbol, Fmt, CURRENCIES};
use crate::data::{fprint, lock, store};
use crate::events::{self, Event};
use crate::i18n::{f, plural, t};
use crate::rt;
use crate::ui::widgets::*;
use crate::ui::window::Window;

pub fn page(win: &Window) -> adw::NavigationPage {
    let col = column();
    build(win, &col);
    let page = sub_page(t("Settings"), "settings", &scrolled(&col), vec![]);
    // Rebuilt when coming back from a PIN screen, and when the settings change.
    let (w, c) = (win.clone(), col.clone());
    page.connect_showing(move |_| {
        clear(&c);
        build(&w, &c);
    });
    let (w, c) = (win.clone(), col.clone());
    events::on(Event::Settings, &col, move || {
        let sc = c.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>();
        let v = sc.as_ref().map(|s| s.vadjustment().value());
        clear(&c);
        build(&w, &c);
        if let (Some(s), Some(v)) = (sc, v) {
            gtk::glib::idle_add_local_once(move || s.vadjustment().set_value(v));
        }
    });
    page
}

/// A row that shows its current choice and picks another in a bottom sheet (GroupChoice).
fn choice<T: Clone + PartialEq + 'static>(win: &Window, title: &str, icon_name: &str, options: Vec<(T, String)>, selected: T, fallback: Option<String>, on: impl Fn(T) + 'static) -> adw::ActionRow {
    let current = options.iter().find(|(v, _)| *v == selected).map(|(_, n)| n.clone()).or(fallback).unwrap_or_default();
    let (w, title2) = (win.clone(), title.to_string());
    let on = Rc::new(on);
    nav_row(title, Some(&current), Some(icon_name), move || {
        let on = on.clone();
        choice_sheet(w.widget(), &title2, options.clone(), Some(selected.clone()), move |v| on(v));
    })
}

fn set(f: impl FnOnce(&mut settings::Settings)) {
    settings::update(f);
    events::emit(Event::Settings);
}

pub fn theme_name(k: &str) -> &'static str {
    match k {
        "light" => t("Light"),
        "dark" => t("Dark"),
        "black" => t("Pure black"),
        _ => t("Follow system"),
    }
}

pub fn lock_timeout_label(s: i64) -> &'static str {
    match s {
        0 => t("As soon as you leave the app"),
        60 => t("After 1 minute away"),
        300 => t("After 5 minutes away"),
        900 => t("After 15 minutes away"),
        3600 => t("After 1 hour away"),
        _ => t("Only when the app restarts"),
    }
}

fn build(win: &Window, col: &gtk::Box) {
    let s = settings::load();
    let fmt = Fmt::new(s.clone());

    let g = group(Some(t("Appearance")), None);
    g.add(&choice(win, t("Theme"), "weather-clear-night-symbolic", crate::theme::CHOICES.iter().map(|(k, _)| (k.to_string(), theme_name(k).to_string())).collect(), s.theme.clone(), None, |c| {
        set(|s| s.theme = c.clone());
        crate::theme::apply(&c);
    }));
    g.add(&switch_row(t("Colour from wallpaper"), Some(t("Use your wallpaper's colour as the accent instead of this app's own")), Some("preferences-color-symbolic"), s.wallpaper_colour, |on| {
        let s = settings::update(|s| s.wallpaper_colour = on);
        crate::theme::set_options(s.wallpaper_colour, s.reduce_transparency);
    }));
    g.add(&switch_row(t("Reduce transparency"), Some(t("Solid panels instead of glass, nothing blurred")), Some("view-restore-symbolic"), s.reduce_transparency, |on| {
        let s = settings::update(|s| s.reduce_transparency = on);
        crate::theme::set_options(s.wallpaper_colour, s.reduce_transparency);
    }));
    col.append(&g);

    // Privacy and security: the shared Ctrl series app lock.
    let g = group(Some(t("Privacy and security")), Some(t("RideCtrl works fully offline: it has no internet permission, analytics or tracking. Everything stays on this phone. The app lock keeps RideCtrl closed to anyone without your PIN.")));
    let w = win.clone();
    let sw = switch_row(t("App lock"), Some(t("Ask for an app PIN (and optionally your fingerprint) when opening RideCtrl, so nobody else can see or change your vehicles and logs")), Some("system-lock-screen-symbolic"), lock::enabled(), move |on| {
        if on == lock::enabled() {
            return;
        }
        if on {
            crate::ui::lock::enable(&w);
        } else {
            crate::ui::lock::disable(&w);
        }
    });
    // Back on Settings without finishing the PIN page: the switch shows the real state.
    sw.connect_map(|r| r.set_active(lock::enabled()));
    g.add(&sw);
    if lock::enabled() {
        let w = win.clone();
        g.add(&nav_row(t("Change app PIN"), Some(&f("At least {n} digits, separate from your phone's PIN", &[("n", &lock::PIN_MIN)])), Some("dialog-password-symbolic"), move || crate::ui::lock::change(&w)));
        let fp_on = lock::fingerprint_enabled();
        let fp = switch_row(t("Unlock with fingerprint"), Some(t("Only strong biometrics such as your fingerprint, checked by the phone's secure hardware. The PIN is still needed after a restart and every 72 hours.")), Some("auth-fingerprint-symbolic"), fp_on, {
            let w = win.clone();
            move |on| {
                if on == lock::fingerprint_enabled() {
                    return;
                }
                if !on {
                    rt::spawn_local(async { rt::run(lock::disable_fingerprint()).await });
                    return;
                }
                let w2 = w.clone();
                crate::ui::lock::before_fingerprint(&w, std::rc::Rc::new(move |at| {
                    if lock::locks() != at {
                        return;
                    }
                    // Confirm your fingerprint once before it can unlock.
                    let w = w2.clone();
                    w.toast(t("Touch the fingerprint sensor"));
                    rt::spawn_local(async move {
                        let front = w.widget().clone();
                        let stays = crate::ui::lock::page_stays(&w);
                        let matched = fprint::ask(None, || lock::locks() == at && front.is_active() && stays()).await == fprint::Answer::Match;
                        let fingers = if matched { fprint::fingers().await } else { None };
                        let ok = lock::locks() == at && rt::run(lock::enable_fingerprint(fingers)).await;
                        if lock::locks() != at {
                            return;
                        }
                        if !ok {
                            w.toast(t("Couldn't set up fingerprint unlock"));
                        }
                        events::emit(Event::Settings);
                    });
                }));
            }
        });
        // Left without the PIN: the switch shows the real state again.
        fp.connect_map(|r| r.set_active(lock::fingerprint_enabled()));
        if !fp_on {
            let fp2 = fp.clone();
            fp.set_sensitive(false);
            rt::spawn_local(async move {
                let have = fprint::available().await;
                fp2.set_sensitive(have);
                if !have {
                    fp2.set_subtitle(t("Set up a fingerprint on this phone first"));
                }
            });
        }
        g.add(&fp);
        g.add(&choice(win, t("Lock again"), "alarm-symbolic", LOCK_TIMEOUTS.iter().map(|s| (*s, lock_timeout_label(*s).to_string())).collect(), s.lock_timeout, None, |v| set(|s| s.lock_timeout = v)));
    }
    col.append(&g);

    // Reminders: local notifications for maintenance and documents, checked once a day.
    let g = group(Some(t("Reminders")), Some(t("Km-based reminders are estimated from your average km per day. RideCtrl checks once a day from 09:00 and after every change, and starts with your phone (without a window) while reminders or automatic backups are on.")));
    g.add(&switch_row(t("Maintenance and document reminders"), Some(t("A notification when something becomes due soon or overdue, checked once a day")), Some("preferences-system-notifications-symbolic"), s.reminders, |on| {
        set(|s| s.reminders = on);
        crate::bg::update();
        if on {
            crate::bg::data_changed();
        }
    }));
    let bg_sub = if crate::bg::via_ntfyctrl() {
        t("NtfyCtrl wakes RideCtrl once a day for reminders and automatic backups, so it doesn't stay running. When off, they only happen while RideCtrl is open.")
    } else {
        t("Keeps RideCtrl running after you close it and starts it when you log in, for reminders and automatic backups. When off, they only happen while RideCtrl is open.")
    };
    g.add(&switch_row(t("Run in the background"), Some(bg_sub), Some("system-run-symbolic"), s.run_in_background, |on| {
        set(|s| s.run_in_background = on);
        crate::bg::update();
    }));
    g.add(&choice(win, t("Warn this far ahead"), "x-office-calendar-symbolic", [3, 7, 14, 30, 60].iter().map(|d| (*d, plural(*d as i64, "{n} day", "{n} days", &[]))).collect(), s.warn_days, Some(plural(s.warn_days as i64, "{n} day", "{n} days", &[])), |d| {
        set(|s| s.warn_days = d);
        crate::bg::data_changed();
    }));
    let kms = [50.0, 100.0, 200.0, 300.0, 500.0, 1000.0];
    g.add(&choice(win, t("Warn this many km ahead"), "ridectrl-speed-symbolic", kms.iter().map(|k| (*k, fmt.distance(Some(*k)))).collect(), s.warn_km, Some(fmt.distance(Some(s.warn_km))), |k| {
        set(|s| s.warn_km = k);
        crate::bg::data_changed();
    }));
    let data = store::data();
    if data.vehicles.len() > 1 {
        let main = s.main_vehicle_id.clone().or_else(|| data.vehicles.iter().min_by_key(|v| v.created).map(|v| v.id.clone()));
        g.add(&choice(win, t("Main vehicle"), "starred-symbolic", data.vehicles.iter().map(|v| (Some(v.id.clone()), v.name.clone())).collect(), main, None, |id| set(|s| s.main_vehicle_id = id)));
    }
    col.append(&g);

    // Units and currency. Everything is stored metric; these only change how numbers show.
    let g = group(Some(t("Units")), Some(t("RideCtrl stores everything in metric and converts what it shows, so you can switch units at any time without changing your logs. Amounts are shown in the chosen currency as you typed them.")));
    g.add(&choice(win, t("Distance"), "ridectrl-ruler-symbolic", vec![(DistanceUnit::Km, t("Kilometres (km)").to_string()), (DistanceUnit::Mi, t("Miles (mi)").to_string())], s.distance, None, |u| set(|s| s.distance = u)));
    g.add(&choice(win, t("Fuel volume"), "ridectrl-fuel-symbolic", vec![(VolumeUnit::Litre, t("Litres (L)").to_string()), (VolumeUnit::UsGallon, t("US gallons (gal)").to_string()), (VolumeUnit::UkGallon, t("Imperial gallons (gal)").to_string())], s.volume, None, |u| set(|s| s.volume = u)));
    g.add(&choice(win, t("Temperature"), "ridectrl-thermo-symbolic", vec![(TempUnit::Celsius, t("Celsius (°C)").to_string()), (TempUnit::Fahrenheit, t("Fahrenheit (°F)").to_string())], s.temperature, None, |u| set(|s| s.temperature = u)));
    g.add(&choice(win, t("Currency"), "ridectrl-money-symbolic", CURRENCIES.iter().map(|c| (c.to_string(), format!("{} ({})", currency_name(c), currency_symbol(c)))).collect(), s.currency.clone(), Some(s.currency.clone()), |c| set(|s| s.currency = c)));
    col.append(&g);
}
