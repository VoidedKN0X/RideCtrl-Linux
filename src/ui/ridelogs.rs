// SPDX-License-Identifier: GPL-3.0-only
//! The jetting log, the tyre log and the pre-ride checklist (RideLogScreens.kt).

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use adw::prelude::*;

use crate::data::date::{self, Date};
use crate::data::model::*;
use crate::data::stats::{self, TempSummary};
use crate::data::units::{parse_int, parse_number, Fmt};
use crate::data::store;
use crate::i18n::{f, plural, t};
use crate::ui::forms::{self, Delete};
use crate::ui::widgets::*;
use crate::ui::window::Window;
use crate::ui::labels;

type SaveCell = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

fn save_cell() -> (SaveCell, impl Fn() + 'static) {
    let c: SaveCell = Rc::new(RefCell::new(None));
    let c2 = c.clone();
    (c, move || {
        if let Some(f) = c2.borrow().clone() {
            f();
        }
    })
}

/// "Main 85 · idle 38 · clip 3", leaving out what wasn't filled in.
fn jets_line(e: &JettingEntry) -> String {
    let mut v = vec![];
    if !e.main_jet.trim().is_empty() {
        v.push(f("Main {size}", &[("size", &e.main_jet)]));
    }
    if !e.idle_jet.trim().is_empty() {
        v.push(f("idle {size}", &[("size", &e.idle_jet)]));
    }
    if !e.needle_clip.trim().is_empty() {
        v.push(f("clip {position}", &[("position", &e.needle_clip)]));
    }
    if v.is_empty() { t("No jets filled in").to_string() } else { v.join(" · ") }
}

fn temps_line(fmt: &Fmt, s: Option<TempSummary>) -> String {
    match s {
        None => t("No temperature readings in this period").to_string(),
        Some(s) => format!("{} · {}", plural(s.count as i64, "{n} reading", "{n} readings", &[]), f("Min {min} · avg {avg} · max {max}", &[("min", &fmt.temp(Some(s.min))), ("avg", &fmt.temp(Some(s.avg))), ("max", &fmt.temp(Some(s.max)))])),
    }
}

fn weather_line(fmt: &Fmt, e: &JettingEntry) -> Option<String> {
    let mut v = vec![];
    if let Some(a) = e.ambient_c {
        v.push(fmt.temp(Some(a)));
    }
    if let Some(h) = e.humidity {
        v.push(f("{percent} % humidity", &[("percent", &h)]));
    }
    if !e.weather.trim().is_empty() {
        v.push(e.weather.clone());
    }
    (!v.is_empty()).then(|| v.join(" · "))
}

// ---------------------------------------------------------------- Jetting

/// The jetting log: every carburettor setting tried, newest first, each with the temperatures it ran at.
pub fn jetting_page(win: &Window, vid: &str) -> adw::NavigationPage {
    let (w, id) = (win.clone(), vid.to_string());
    let body = live_column(move |col| {
        let data = store::data();
        let fmt = Fmt::current();
        let periods = stats::jetting_periods(&data, &id);
        if periods.is_empty() {
            let (w2, id2) = (w.clone(), id.clone());
            col.append(&message_view("applications-science-symbolic", t("No jetting logged"), Some(t("Log each carburettor setting you try: main and idle jet, needle clip, the weather and how the plug looked. Your temperature readings from the same days show next to it.")), Some((t("Add jetting"), Box::new(move || jetting_edit(&w2, &id2, None))))));
            return;
        }
        let cur = &periods[0];
        let c = vbox(6);
        c.append(&ctrl_label(&f("In use since {date}", &[("date", &fmt.date(Some(&cur.entry.date)))])));
        c.append(&gtk::Label::builder().label(jets_line(&cur.entry)).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(3).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["title-3"]).build());
        c.append(&label(&f("Plug: {colour}", &[("colour", &labels::plug(cur.entry.plug_colour))]), &[]));
        c.append(&gtk::Label::builder().label(temps_line(&fmt, cur.temps)).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["mono", "dim-label"]).build());
        let (w2, id2, eid) = (w.clone(), id.clone(), cur.entry.id.clone());
        col.append(&card_button(&c, move || jetting_edit(&w2, &id2, Some(&eid))));
        let (g, lb) = list_group(Some(t("Settings")), Some(t("Temperature readings count for a setting from its date until the date of the next one.")));
        for p in &periods {
            let e = &p.entry;
            let mut sub = vec![fmt.date(Some(&e.date))];
            if e.plug_colour.is_some() {
                sub.push(labels::plug(e.plug_colour).to_string());
            }
            if let Some(wl) = weather_line(&fmt, e) {
                sub.push(wl);
            }
            sub.push(temps_line(&fmt, p.temps));
            let (w2, id2, eid) = (w.clone(), id.clone(), e.id.clone());
            lb.append(&entry_row(&jets_line(e), Some(&sub.join("\n")), p.temps.map(|x| fmt.temp(Some(x.avg))).as_deref(), None, Some(Box::new(move || jetting_edit(&w2, &id2, Some(&eid))))));
        }
        col.append(&g);
    });
    let (w, id) = (win.clone(), vid.to_string());
    sub_page(t("Jetting"), "jetting", &body, vec![square_button("list-add-symbolic", t("Add jetting"), move || jetting_edit(&w, &id, None)).upcast()])
}

pub fn jetting_edit(win: &Window, vid: &str, id: Option<&str>) {
    let data = store::data();
    let fmt = Fmt::current();
    let old = id.and_then(|i| data.jetting.iter().find(|x| x.id == i)).cloned();
    // A new entry starts from the last setting, so only what changed needs typing.
    let last = data.jetting.iter().filter(|x| x.vehicle_id == vid).max_by(|a, b| a.date.cmp(&b.date)).cloned();
    let period = id.and_then(|i| stats::jetting_periods(&data, vid).into_iter().find(|p| p.entry.id == i));
    let odo_hint = stats::current_km(&data, vid).map(|c| fmt.distance_input(Some(c)));
    let o = old.clone().unwrap_or_default();
    let base = old.clone().or(last).unwrap_or_default();
    let (cell, save) = save_cell();
    let delete = old.as_ref().and_then(|x| {
        let (w, oid) = (win.clone(), x.id.clone());
        Delete::entry(move || {
            store::update(|d| d.jetting.retain(|e| e.id != oid));
            w.pop();
        })
    });
    let (page, form) = forms::form_page(win, if old.is_none() { t("Add jetting") } else { t("Edit jetting") }, save, delete);
    let day = forms::date_field(&form, t("Date"), Date::parse(&o.date).or(Some(date::today())), false);
    let odo = forms::number(&form, t("Odometer"), &fmt.distance_input(o.odometer), Some(fmt.distance_unit()), true, odo_hint.as_deref());
    form.add(&odo.b);
    form.heading(t("Carburettor"));
    let main = forms::text(&form, t("Main jet"), &base.main_jet, 12, None);
    let idle = forms::text(&form, t("Idle jet"), &base.idle_jet, 12, None);
    form.pair(&main.b, &idle.b);
    let clip = forms::text(&form, t("Needle clip position"), &base.needle_clip, 30, Some(t("e.g. 3rd from top")));
    form.add(&clip.b);
    form.note(t("Write the sizes as they're stamped on the jet. A new entry starts from your last setting."));
    form.heading(t("Weather"));
    let ambient = forms::number(&form, t("Outside temperature"), &fmt.temp_input(o.ambient_c), Some(fmt.temp_unit()), true, None);
    let humidity = forms::number(&form, t("Humidity"), &o.humidity.map(|h| h.to_string()).unwrap_or_default(), Some("%"), false, None);
    form.pair(&ambient.b, &humidity.b);
    let weather = forms::text(&form, t("Conditions"), &o.weather, 80, Some(t("e.g. dry, cold morning")));
    form.add(&weather.b);
    form.heading(t("Plug colour"));
    let mut opts: Vec<(Option<PlugColour>, String)> = vec![(None, labels::plug(None).to_string())];
    opts.extend(PlugColour::ALL.iter().map(|p| (Some(*p), labels::plug(Some(*p)).to_string())));
    let plug = forms::choice(&form, t("Plug colour"), opts, o.plug_colour, |_| {});
    form.note(t("Your own read of the plug after a run. RideCtrl doesn't judge the mixture for you."));
    let notes = forms::multiline(&form, t("Notes"), &o.notes, 1000, 2, None);
    if old.is_some() {
        form.heading(t("Temperatures with this setting"));
        form.add(&label(&temps_line(&fmt, period.and_then(|p| p.temps)), &[]));
        form.note(t("Temperature readings count for a setting from its date until the date of the next one."));
    }
    {
        let (main, idle, clip, odo, ambient, humidity) = (main.clone(), idle.clone(), clip.clone(), odo.clone(), ambient.clone(), humidity.clone());
        form.set_check(move || {
            let hum = humidity.text();
            (!main.text().trim().is_empty() || !idle.text().trim().is_empty() || !clip.text().trim().is_empty())
                && (odo.text().trim().is_empty() || parse_number(&odo.text()).is_some())
                && (ambient.text().trim().is_empty() || parse_number(&ambient.text()).is_some())
                && (hum.trim().is_empty() || parse_int(&hum).is_some_and(|h| (0..=100).contains(&h)))
        });
    }
    let (w, vid) = (win.clone(), vid.to_string());
    cell.replace(Some(Rc::new(move || {
        let fmt = Fmt::current();
        let e = JettingEntry {
            id: old.as_ref().map(|x| x.id.clone()).unwrap_or_else(new_id),
            vehicle_id: vid.clone(),
            date: day.get().unwrap_or_else(date::today).iso(),
            odometer: parse_number(&odo.text()).map(|k| fmt.user_to_km(k)),
            main_jet: main.text().trim().to_string(),
            idle_jet: idle.text().trim().to_string(),
            needle_clip: clip.text().trim().to_string(),
            ambient_c: parse_number(&ambient.text()).map(|a| fmt.user_to_c(a)),
            humidity: parse_int(&humidity.text()),
            weather: weather.text().trim().to_string(),
            plug_colour: *plug.borrow(),
            notes: forms::text_of(&notes).trim().to_string(),
        };
        let is_new = old.is_none();
        store::update(move |d| {
            if is_new {
                d.jetting.push(e);
            } else if let Some(x) = d.jetting.iter_mut().find(|x| x.id == e.id) {
                *x = e;
            }
        });
        w.pop();
    })));
    win.push(&page);
}

// ---------------------------------------------------------------- Tyres

/// The tyre log: the tyre that's on front and rear, km and age, the last check, and the history.
pub fn tyres_page(win: &Window, vid: &str) -> adw::NavigationPage {
    let (w, id) = (win.clone(), vid.to_string());
    let body = live_column(move |col| {
        let data = store::data();
        let fmt = Fmt::current();
        let today = date::today();
        let mut entries: Vec<&TyreEntry> = data.tyres.iter().filter(|x| x.vehicle_id == id).collect();
        entries.sort_by(|a, b| b.date.cmp(&a.date).then(b.odometer.unwrap_or(0.0).total_cmp(&a.odometer.unwrap_or(0.0))));
        if entries.is_empty() {
            let (w2, id2) = (w.clone(), id.clone());
            col.append(&message_view("ridectrl-tyre-symbolic", t("No tyres logged"), Some(t("Log the tyres you fit (brand, size, DOT code, price) and your pressure and tread checks. RideCtrl shows the km and age of the tyre that's on.")), Some((t("New tyre fitted"), Box::new(move || tyre_edit(&w2, &id2, None, None, Some(TyreEvent::Fitted)))))));
            return;
        }
        for pos in TyrePosition::ALL {
            let s = stats::tyre_status(&data, &id, pos);
            let c = card();
            c.append(&ctrl_label(labels::tyre_position(pos)));
            match &s.fitted {
                None => c.append(&label(t("No fitted tyre logged yet."), &["dim-label"])),
                Some(ft) => {
                    let bm: Vec<&str> = [ft.brand.as_str(), ft.model.as_str()].into_iter().filter(|x| !x.is_empty()).collect();
                    c.append(&gtk::Label::builder().label(if bm.is_empty() { t("Tyre").to_string() } else { bm.join(" ") }).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(3).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["title-3"]).build());
                    if !ft.size.is_empty() {
                        c.append(&gtk::Label::builder().label(&ft.size).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["mono", "dim-label"]).build());
                    }
                    let mut line = vec![f("Fitted {date}", &[("date", &fmt.date(Some(&ft.date)))])];
                    if let Some(k) = s.km_on_tyre {
                        line.push(f("{distance} on it", &[("distance", &fmt.distance(Some(k)))]));
                    }
                    if let Some(m) = stats::dot_age_months(&ft.dot_code, today) {
                        line.push(plural(m, "{n} month old (DOT)", "{n} months old (DOT)", &[]));
                    }
                    c.append(&label(&line.join(" · "), &[]));
                }
            }
            let check_text = match &s.last_check {
                None => t("No check logged for this tyre").to_string(),
                Some(ch) => {
                    let mut m = vec![];
                    if let Some(p) = ch.pressure_bar {
                        m.push(f("{value} bar", &[("value", &fmt.num(Some(p), 2))]));
                    }
                    if let Some(tr) = ch.tread_mm {
                        m.push(f("{value} mm tread", &[("value", &fmt.num(Some(tr), 1))]));
                    }
                    let what = if m.is_empty() { "–".to_string() } else { m.join(" · ") };
                    f("Last check {date}: {values}", &[("date", &fmt.date(Some(&ch.date))), ("values", &what)])
                }
            };
            c.append(&gtk::Label::builder().label(check_text).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["mono", "dim-label"]).build());
            let btns = hbox(10);
            btns.set_homogeneous(true);
            btns.set_margin_top(6);
            let (w2, id2) = (w.clone(), id.clone());
            btns.append(&secondary_button(t("Log a check"), move || tyre_edit(&w2, &id2, None, Some(pos), Some(TyreEvent::Check))));
            let (w2, id2) = (w.clone(), id.clone());
            btns.append(&secondary_button(t("New tyre fitted"), move || tyre_edit(&w2, &id2, None, Some(pos), Some(TyreEvent::Fitted))));
            // (Below each other when there is no room for both, on two lines when one alone is too wide.)
            let mut b = btns.first_child();
            while let Some(x) = b {
                b = x.next_sibling();
                crate::ui::fit::button(x.downcast_ref().unwrap());
            }
            crate::ui::fit::row(&btns);
            c.append(&btns);
            col.append(&c);
        }
        let (g, lb) = list_group(Some(t("History")), None);
        for e in entries {
            let mut sub = vec![fmt.date(Some(&e.date))];
            let bms: Vec<&str> = [e.brand.as_str(), e.model.as_str(), e.size.as_str()].into_iter().filter(|x| !x.is_empty()).collect();
            if !bms.is_empty() {
                sub.push(bms.join(" "));
            }
            if let Some(p) = e.pressure_bar {
                sub.push(f("{value} bar", &[("value", &fmt.num(Some(p), 2))]));
            }
            if let Some(tr) = e.tread_mm {
                sub.push(f("{value} mm tread", &[("value", &fmt.num(Some(tr), 1))]));
            }
            let (w2, id2, eid) = (w.clone(), id.clone(), e.id.clone());
            lb.append(&entry_row(&format!("{} · {}", labels::tyre_position(e.position), labels::tyre_event(e.event)), Some(&sub.join(" · ")), e.odometer.map(|o| fmt.distance(Some(o))).as_deref(), None, Some(Box::new(move || tyre_edit(&w2, &id2, Some(&eid), None, None)))));
        }
        col.append(&g);
    });
    let (w, id) = (win.clone(), vid.to_string());
    sub_page(t("Tyres"), "tyres", &body, vec![square_button("list-add-symbolic", t("Add tyre entry"), move || tyre_edit(&w, &id, None, None, None)).upcast()])
}

pub fn tyre_edit(win: &Window, vid: &str, id: Option<&str>, position: Option<TyrePosition>, event: Option<TyreEvent>) {
    let data = store::data();
    let fmt = Fmt::current();
    let old = id.and_then(|i| data.tyres.iter().find(|x| x.id == i)).cloned();
    let o = old.clone().unwrap_or_default();
    let odo_hint = stats::current_km(&data, vid).map(|c| fmt.distance_input(Some(c)));
    let (cell, save) = save_cell();
    let delete = old.as_ref().and_then(|x| {
        let (w, oid) = (win.clone(), x.id.clone());
        Delete::entry(move || {
            store::update(|d| d.tyres.retain(|e| e.id != oid));
            w.pop();
        })
    });
    let (page, form) = forms::form_page(win, if old.is_none() { t("Add tyre entry") } else { t("Edit tyre entry") }, save, delete);
    let pos0 = old.as_ref().map(|x| x.position).or(position).unwrap_or(TyrePosition::Front);
    let ev0 = old.as_ref().map(|x| x.event).or(event).unwrap_or(TyreEvent::Check);
    let pos = forms::choice(&form, t("Tyre"), TyrePosition::ALL.iter().map(|p| (*p, labels::tyre_position(*p).to_string())).collect(), pos0, |_| {});
    let fitted_box = vbox(12);
    let check_note = note(t("Fill in the pressure, the tread depth or a note. Keep your target pressures in the specs sheet."));
    let (fb, cn) = (fitted_box.clone(), check_note.clone());
    let ev = forms::choice(&form, t("What happened"), TyreEvent::ALL.iter().map(|e| (*e, labels::tyre_event(*e).to_string())).collect(), ev0, move |e| {
        fb.set_visible(*e == TyreEvent::Fitted);
        cn.set_visible(*e != TyreEvent::Fitted);
    });
    let day = forms::date_field(&form, t("Date"), Date::parse(&o.date).or(Some(date::today())), false);
    let odo = forms::number(&form, t("Odometer"), &fmt.distance_input(o.odometer), Some(fmt.distance_unit()), true, odo_hint.as_deref());
    form.add(&odo.b);
    let h = ctrl_label(t("The tyre"));
    h.set_margin_start(4);
    h.set_margin_top(8);
    fitted_box.append(&h);
    let brand = forms::text(&form, t("Brand"), &o.brand, 40, None);
    let model = forms::text(&form, t("Model"), &o.model, 40, None);
    let r = hbox(10);
    r.set_homogeneous(true);
    r.append(&brand.b);
    r.append(&model.b);
    fitted_box.append(&r);
    let size = forms::text(&form, t("Size"), &o.size, 30, Some("120/70-12"));
    let dot = forms::text(&form, t("DOT date code"), &o.dot_code, 12, Some("2423"));
    let r = hbox(10);
    r.set_homogeneous(true);
    r.append(&size.b);
    r.append(&dot.b);
    fitted_box.append(&r);
    fitted_box.append(&note(t("The last four digits of the DOT code on the sidewall: week and year it was made (2423 is week 24 of 2023).")));
    let cost = forms::number(&form, t("Price"), &fmt.money_input(o.cost), Some(&fmt.currency_symbol()), true, None);
    fitted_box.append(&cost.b);
    form.add(&fitted_box);
    fitted_box.set_visible(ev0 == TyreEvent::Fitted);
    form.heading(t("Measured"));
    let pressure = forms::number(&form, t("Pressure"), &o.pressure_bar.map(|p| fmt.plain(p, 2)).unwrap_or_default(), Some(t("bar")), true, None);
    let tread = forms::number(&form, t("Tread depth"), &o.tread_mm.map(|p| fmt.plain(p, 1)).unwrap_or_default(), Some(t("mm")), true, None);
    form.pair(&pressure.b, &tread.b);
    form.add(&check_note);
    check_note.set_visible(ev0 != TyreEvent::Fitted);
    let notes = forms::multiline(&form, t("Notes"), &o.notes, 1000, 2, None);
    {
        let (odo, pressure, tread, cost, notes, ev) = (odo.clone(), pressure.clone(), tread.clone(), cost.clone(), notes.clone(), ev.clone());
        form.set_check(move || {
            let fitted = *ev.borrow() == TyreEvent::Fitted;
            let bar = parse_number(&pressure.text());
            let mm = parse_number(&tread.text());
            (odo.text().trim().is_empty() || parse_number(&odo.text()).is_some())
                && (pressure.text().trim().is_empty() || bar.is_some_and(|b| (0.0..=20.0).contains(&b)))
                && (tread.text().trim().is_empty() || mm.is_some_and(|m| (0.0..=50.0).contains(&m)))
                && (!fitted || cost.text().trim().is_empty() || parse_number(&cost.text()).is_some())
                && (fitted || bar.is_some() || mm.is_some() || !forms::text_of(&notes).trim().is_empty())
        });
    }
    let (w, vid) = (win.clone(), vid.to_string());
    cell.replace(Some(Rc::new(move || {
        let fmt = Fmt::current();
        let fitted = *ev.borrow() == TyreEvent::Fitted;
        let te = TyreEntry {
            id: old.as_ref().map(|x| x.id.clone()).unwrap_or_else(new_id),
            vehicle_id: vid.clone(),
            position: *pos.borrow(),
            event: *ev.borrow(),
            date: day.get().unwrap_or_else(date::today).iso(),
            odometer: parse_number(&odo.text()).map(|k| fmt.user_to_km(k)),
            brand: if fitted { brand.text().trim().to_string() } else { String::new() },
            model: if fitted { model.text().trim().to_string() } else { String::new() },
            size: if fitted { size.text().trim().to_string() } else { String::new() },
            dot_code: if fitted { dot.text().trim().to_string() } else { String::new() },
            cost: if fitted { parse_number(&cost.text()) } else { None },
            pressure_bar: parse_number(&pressure.text()),
            tread_mm: parse_number(&tread.text()),
            notes: forms::text_of(&notes).trim().to_string(),
        };
        let is_new = old.is_none();
        store::update(move |d| {
            if is_new {
                d.tyres.push(te);
            } else if let Some(x) = d.tyres.iter_mut().find(|x| x.id == te.id) {
                *x = te;
            }
        });
        w.pop();
    })));
    win.push(&page);
}

// ---------------------------------------------------------------- Pre-ride checklist

/// Go through the pre-ride checklist: tick what's OK, save the check, and see the earlier ones.
pub fn checklist_page(win: &Window, vid: &str) -> adw::NavigationPage {
    let ticked: Rc<RefCell<BTreeSet<String>>> = Rc::new(RefCell::new(BTreeSet::new()));
    let notes_text = Rc::new(RefCell::new(String::new()));
    let (w, id) = (win.clone(), vid.to_string());
    let body = live_column(move |col| {
        let data = store::data();
        let fmt = Fmt::current();
        let items = stats::checklist_for(&data, &id);
        let mut history: Vec<&PreRideCheck> = data.checks.iter().filter(|c| c.vehicle_id == id).collect();
        history.sort_by(|a, b| b.time.cmp(&a.time));
        // Ticks of items that are gone don't count.
        ticked.borrow_mut().retain(|x| items.iter().any(|i| i.id == *x));
        if items.is_empty() && history.is_empty() {
            let engine = data.vehicle(&id).map(|v| v.engine).unwrap_or_default();
            let id2 = id.clone();
            col.append(&message_view("view-list-bullet-symbolic", t("No checklist yet"), Some(t("Make your own list of things to check before a ride, or start from a basic list for this vehicle and change it.")), Some((t("Start with the basic list"), Box::new(move || {
                let id3 = id2.clone();
                store::update(move |d| {
                    for (i, text) in starter_checklist(engine).into_iter().enumerate() {
                        d.checklist.push(ChecklistItem { id: new_id(), vehicle_id: id3.clone(), text: text.into(), order: i as i32 });
                    }
                });
            })))));
            return;
        }
        if items.is_empty() {
            col.append(&label(t("Your checklist is empty. Add items with Edit checklist."), &["dim-label"]));
        } else {
            let count = ticked.borrow().len();
            let (g, lb) = list_group(Some(&f("Check now · {ok} of {total} OK", &[("ok", &count), ("total", &items.len())])), None);
            let head = g.first_child().and_downcast::<gtk::Label>();
            for item in &items {
                let ok = ticked.borrow().contains(&item.id);
                let img = icon(if ok { "checkbox-checked-symbolic" } else { "checkbox-symbolic" }, 24, &[if ok { "accent" } else { "dim-label" }]);
                img.set_tooltip_text(Some(if ok { t("OK") } else { t("Not checked") }));
                let r = row(&item.text, None, None);
                r.add_suffix(&img);
                r.set_activatable(true);
                let (tk, iid, img2, head, total) = (ticked.clone(), item.id.clone(), img.clone(), head.clone(), items.len());
                r.connect_activated(move |_| {
                    let on = !tk.borrow().contains(&iid);
                    if on {
                        tk.borrow_mut().insert(iid.clone());
                    } else {
                        tk.borrow_mut().remove(&iid);
                    }
                    img2.set_icon_name(Some(if on { "checkbox-checked-symbolic" } else { "checkbox-symbolic" }));
                    if on {
                        img2.add_css_class("accent");
                        img2.remove_css_class("dim-label");
                    } else {
                        img2.remove_css_class("accent");
                        img2.add_css_class("dim-label");
                    }
                    if let Some(h) = &head {
                        h.set_label(&f("Check now · {ok} of {total} OK", &[("ok", &tk.borrow().len()), ("total", &total)]).to_uppercase());
                    }
                });
                lb.append(&r);
            }
            col.append(&g);
            let nb = vbox(0);
            nb.add_css_class("field");
            nb.append(&gtk::Label::builder().label(t("Notes")).xalign(0.0).css_classes(["field-label"]).build());
            let ne = gtk::Entry::builder().text(notes_text.borrow().as_str()).has_frame(false).max_length(500).css_classes(["field-entry"]).build();
            ne.update_property(&[gtk::accessible::Property::Label(t("Notes"))]);
            let nt = notes_text.clone();
            ne.connect_changed(move |e| {
                nt.replace(e.text().to_string());
            });
            nb.append(&ne);
            col.append(&nb);
            let (w2, id2, tk, nt, items2) = (w.clone(), id.clone(), ticked.clone(), notes_text.clone(), items.clone());
            let save = gtk::Button::builder().label(t("Save this check")).css_classes(["accent-button"]).build();
            save.connect_clicked(move |_| {
                let check = PreRideCheck {
                    id: new_id(),
                    vehicle_id: id2.clone(),
                    time: date::now_ms(),
                    items: items2.iter().map(|i| i.text.clone()).collect(),
                    ok: items2.iter().enumerate().filter(|(_, i)| tk.borrow().contains(&i.id)).map(|(n, _)| n as i32).collect(),
                    notes: nt.borrow().trim().to_string(),
                };
                tk.borrow_mut().clear();
                nt.borrow_mut().clear();
                store::update(move |d| d.checks.push(check));
                w2.toast(t("Check saved"));
            });
            col.append(&save);
            col.append(&note(t("Items you didn't tick are saved as not OK.")));
        }
        if !history.is_empty() {
            let (g, lb) = list_group(Some(t("Earlier checks")), Some(t("Tap a check to delete it.")));
            for h in history {
                let missed: Vec<&str> = h.items.iter().enumerate().filter(|(i, _)| !h.ok.contains(&(*i as i32))).map(|(_, s)| s.as_str()).collect();
                let mut sub = vec![if missed.is_empty() { t("Everything OK").to_string() } else { f("Not OK: {items}", &[("items", &missed.join(", "))]) }];
                if !h.notes.is_empty() {
                    sub.push(h.notes.clone());
                }
                let when = fmt.date_time(h.time);
                let (w2, hid) = (w.clone(), h.id.clone());
                let when2 = when.clone();
                lb.append(&entry_row(&when, Some(&sub.join("\n")), Some(&f("{ok}/{total}", &[("ok", &h.ok.len()), ("total", &h.items.len())])), None, Some(Box::new(move || {
                    let hid = hid.clone();
                    confirm(w2.widget(), t("Delete this check?"), &f("The check from {date} is deleted for good.", &[("date", &when2)]), t("Delete"), true, move || {
                        let hid = hid.clone();
                        store::update(move |d| d.checks.retain(|c| c.id != hid));
                    });
                }))));
            }
            col.append(&g);
        }
    });
    let (w, id) = (win.clone(), vid.to_string());
    sub_page(t("Pre-ride checklist"), "checklist", &body, vec![square_button("document-edit-symbolic", t("Edit checklist"), move || w.push(&checklist_edit_page(&w, &id))).upcast()])
}

/// Change the checklist: add, rename, remove and reorder items. Earlier checks keep their wording.
pub fn checklist_edit_page(win: &Window, vid: &str) -> adw::NavigationPage {
    let (w, id) = (win.clone(), vid.to_string());
    let body = live_column(move |col| {
        let data = store::data();
        let items = stats::checklist_for(&data, &id);
        if items.is_empty() {
            let (w2, id2) = (w.clone(), id.clone());
            col.append(&message_view("view-list-bullet-symbolic", t("Your checklist is empty. Add items with Edit checklist."), None, Some((t("Add item"), Box::new(move || add_item(&w2, &id2))))));
            return;
        }
        let (g, lb) = list_group(None, Some(t("Tap an item to rename it. Earlier checks keep the wording they were saved with.")));
        let save_order = |list: Vec<ChecklistItem>| {
            store::update(move |d| {
                for (i, it) in list.iter().enumerate() {
                    if let Some(x) = d.checklist.iter_mut().find(|x| x.id == it.id) {
                        x.order = i as i32;
                    }
                }
            });
        };
        let n = items.len();
        for (i, entry) in items.iter().enumerate() {
            let r = row(&entry.text, None, None);
            r.set_activatable(true);
            let up = gtk::Button::builder().icon_name("go-up-symbolic").tooltip_text(t("Move up")).css_classes(["flat"]).valign(gtk::Align::Center).sensitive(i > 0).build();
            let down = gtk::Button::builder().icon_name("go-down-symbolic").tooltip_text(t("Move down")).css_classes(["flat"]).valign(gtk::Align::Center).sensitive(i + 1 < n).build();
            let del = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text(t("Delete")).css_classes(["flat", "danger-icon"]).valign(gtk::Align::Center).build();
            let it2 = items.clone();
            up.connect_clicked(move |_| {
                let mut l = it2.clone();
                let x = l.remove(i);
                l.insert(i - 1, x);
                save_order(l);
            });
            let it2 = items.clone();
            down.connect_clicked(move |_| {
                let mut l = it2.clone();
                let x = l.remove(i);
                l.insert(i + 1, x);
                save_order(l);
            });
            let (w2, e2) = (w.clone(), entry.clone());
            del.connect_clicked(move |_| {
                let iid = e2.id.clone();
                confirm(w2.widget(), t("Remove this item?"), &f("\"{item}\" is taken off the checklist. Earlier checks keep it.", &[("item", &e2.text)]), t("Delete"), true, move || {
                    let iid = iid.clone();
                    store::update(move |d| d.checklist.retain(|x| x.id != iid));
                });
            });
            r.add_suffix(&up);
            r.add_suffix(&down);
            r.add_suffix(&del);
            let (w2, e2) = (w.clone(), entry.clone());
            r.connect_activated(move |_| {
                let iid = e2.id.clone();
                text_input_dialog(w2.widget(), t("Rename item"), t("Rename item"), t("Save"), &e2.text, move |text| {
                    let text = text.trim().chars().take(120).collect::<String>();
                    if text.is_empty() {
                        return;
                    }
                    let iid = iid.clone();
                    store::update(move |d| {
                        if let Some(x) = d.checklist.iter_mut().find(|x| x.id == iid) {
                            x.text = text;
                        }
                    });
                });
            });
            lb.append(&r);
        }
        col.append(&g);
    });
    let (w, id) = (win.clone(), vid.to_string());
    sub_page(t("Edit checklist"), "checklist-edit", &body, vec![square_button("list-add-symbolic", t("Add item"), move || add_item(&w, &id)).upcast()])
}

fn add_item(win: &Window, vid: &str) {
    let vid = vid.to_string();
    text_input_dialog(win.widget(), t("Add item"), t("Add item"), t("Add"), "", move |text| {
        let text = text.trim().chars().take(120).collect::<String>();
        if text.is_empty() {
            return;
        }
        let vid = vid.clone();
        store::update(move |d| {
            let next = d.checklist.iter().filter(|x| x.vehicle_id == vid).map(|x| x.order).max().unwrap_or(-1) + 1;
            d.checklist.push(ChecklistItem { id: new_id(), vehicle_id: vid, text, order: next });
        });
    });
}
