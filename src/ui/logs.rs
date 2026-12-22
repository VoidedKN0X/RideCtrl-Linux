// SPDX-License-Identifier: GPL-3.0-only
//! The temperature log, odometer and trips, documents, notes and costs with the yearly report
//! (LogScreens.kt).

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::data::date::{self, Date};
use crate::data::model::*;
use crate::data::stats::{self, CostCategory, DueState};
use crate::data::units::{parse_int, parse_number, Fmt};
use crate::data::{paths, store};
use crate::i18n::{f, plural, t};
use crate::ui::forms::{self, Delete};
use crate::ui::widgets::*;
use crate::ui::window::Window;
use crate::ui::{charts, labels};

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

// ---------------------------------------------------------------- Temperature

/// Temperature readings from the dash gauge: a chart over time and min/avg/max per setup.
pub fn temps_page(win: &Window, vid: &str) -> adw::NavigationPage {
    let (w, id) = (win.clone(), vid.to_string());
    let body = live_column(move |col| {
        let data = store::data();
        let fmt = Fmt::current();
        let mut readings: Vec<&TempReading> = data.temps.iter().filter(|x| x.vehicle_id == id).collect();
        readings.sort_by_key(|x| x.time);
        if readings.is_empty() {
            let (w2, id2) = (w.clone(), id.clone());
            col.append(&message_view("ridectrl-thermo-symbolic", t("No readings yet"), Some(t("Log what your temperature gauge shows, with the conditions and your setup, to compare before and after a jetting or exhaust change.")), Some((t("Add temp reading"), Box::new(move || temp_edit(&w2, &id2, None))))));
            return;
        }
        if readings.len() >= 2 {
            let last: Vec<&&TempReading> = readings.iter().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect();
            let c = card();
            c.append(&ctrl_label(&f("Temperature ({unit})", &[("unit", &fmt.temp_unit())])));
            let fm = fmt.clone();
            c.append(&charts::line_chart(
                last.iter().map(|r| fmt.c_to_user(r.temp_c)).collect(),
                move |v| fm.num(Some(v), 0),
                Some(fmt.short_date_of(date::local_date(last[0].time))),
                Some(fmt.short_date_of(date::local_date(readings[readings.len() - 1].time))),
            ));
            col.append(&c);
        }
        let (g, lb) = list_group(Some(t("Per setup")), Some(t("Readings are grouped by the setup you typed with them.")));
        for gr in stats::temp_groups(&data, &id) {
            let title = if gr.setup.is_empty() { t("No setup given").to_string() } else { gr.setup.clone() };
            let sub = f("Min {min} · avg {avg} · max {max}", &[("min", &fmt.temp(Some(gr.min))), ("avg", &fmt.temp(Some(gr.avg))), ("max", &fmt.temp(Some(gr.max)))]);
            lb.append(&entry_row(&title, Some(&sub), Some(&plural(gr.count as i64, "{n} reading", "{n} readings", &[])), None, None));
        }
        col.append(&g);
        let (g, lb) = list_group(Some(t("Readings")), None);
        for r in readings.iter().rev() {
            let mut sub = vec![fmt.date_time(r.time), labels::ride_type(r.ride_type).to_string()];
            if let Some(a) = r.ambient_c {
                sub.push(f("ambient {temp}", &[("temp", &fmt.temp(Some(a)))]));
            }
            if !r.setup.is_empty() {
                sub.push(r.setup.clone());
            }
            let (w2, id2, rid) = (w.clone(), id.clone(), r.id.clone());
            lb.append(&entry_row(&fmt.temp(Some(r.temp_c)), Some(&sub.join(" · ")), r.odometer.map(|o| fmt.distance(Some(o))).as_deref(), None, Some(Box::new(move || temp_edit(&w2, &id2, Some(&rid))))));
        }
        col.append(&g);
    });
    let (w, id) = (win.clone(), vid.to_string());
    sub_page(t("Temperature log"), "temps", &body, vec![square_button("list-add-symbolic", t("Add temp reading"), move || temp_edit(&w, &id, None)).upcast()])
}

pub fn temp_edit(win: &Window, vid: &str, id: Option<&str>) {
    let data = store::data();
    let fmt = Fmt::current();
    let old = id.and_then(|i| data.temps.iter().find(|x| x.id == i)).cloned();
    let o = old.clone().unwrap_or_default();
    // A new reading starts with the setup of the last one, so readings group without retyping.
    let last_setup = data.temps.iter().filter(|x| x.vehicle_id == vid).max_by_key(|x| x.time).map(|x| x.setup.clone()).unwrap_or_default();
    let (cell, save) = save_cell();
    let delete = old.as_ref().and_then(|x| {
        let (w, oid) = (win.clone(), x.id.clone());
        Delete::entry(move || {
            store::update(|d| d.temps.retain(|e| e.id != oid));
            w.pop();
        })
    });
    let (page, form) = forms::form_page(win, if old.is_none() { t("Add temp reading") } else { t("Edit reading") }, save, delete);
    let temp = forms::number(&form, t("Temperature"), &fmt.temp_input(old.as_ref().map(|x| x.temp_c)), Some(fmt.temp_unit()), true, None);
    form.add(&temp.b);
    let when = forms::date_time_field(&form, t("When"), old.as_ref().map(|x| x.time).unwrap_or_else(date::now_ms));
    let cur = stats::current_km(&data, vid).map(|c| fmt.distance_input(Some(c)));
    let odo = forms::number(&form, t("Odometer"), &fmt.distance_input(o.odometer), Some(fmt.distance_unit()), true, cur.as_deref());
    form.add(&odo.b);
    form.heading(t("Conditions"));
    let ambient = forms::number(&form, t("Outside temperature"), &fmt.temp_input(o.ambient_c), Some(fmt.temp_unit()), true, None);
    form.add(&ambient.b);
    let ride = forms::choice(&form, t("Riding"), RideType::ALL.iter().map(|r| (*r, labels::ride_type(*r).to_string())).collect(), o.ride_type, |_| {});
    let setup = forms::text(&form, t("Setup"), if old.is_some() { &o.setup } else { &last_setup }, 120, Some(t("e.g. MJ 85, clip 3, stock exhaust")));
    form.add(&setup.b);
    form.note(t("A new reading starts with the setup of the last one."));
    let notes = forms::multiline(&form, t("Notes"), &o.notes, 1000, 2, None);
    {
        let (temp, odo) = (temp.clone(), odo.clone());
        form.set_check(move || parse_number(&temp.text()).is_some() && (odo.text().trim().is_empty() || parse_number(&odo.text()).is_some()));
    }
    let (w, vid) = (win.clone(), vid.to_string());
    cell.replace(Some(Rc::new(move || {
        let fmt = Fmt::current();
        let r = TempReading {
            id: old.as_ref().map(|x| x.id.clone()).unwrap_or_else(new_id),
            vehicle_id: vid.clone(),
            time: when.get(),
            temp_c: fmt.user_to_c(parse_number(&temp.text()).unwrap_or(0.0)),
            odometer: parse_number(&odo.text()).map(|k| fmt.user_to_km(k)),
            ambient_c: parse_number(&ambient.text()).map(|a| fmt.user_to_c(a)),
            ride_type: *ride.borrow(),
            setup: setup.text().trim().to_string(),
            notes: forms::text_of(&notes).trim().to_string(),
        };
        let is_new = old.is_none();
        store::update(move |d| {
            if is_new {
                d.temps.push(r);
            } else if let Some(x) = d.temps.iter_mut().find(|x| x.id == r.id) {
                *x = r;
            }
        });
        w.pop();
    })));
    win.push(&page);
}

// ---------------------------------------------------------------- Odometer and trips

/// Odometer history (from every log), the riding average, and simple trips.
pub fn odometer_page(win: &Window, vid: &str) -> adw::NavigationPage {
    let (w, id) = (win.clone(), vid.to_string());
    let body = live_column(move |col| {
        let data = store::data();
        let fmt = Fmt::current();
        let mut readings: Vec<&OdometerReading> = data.odometer.iter().filter(|x| x.vehicle_id == id).collect();
        readings.sort_by(|a, b| b.date.cmp(&a.date));
        let mut trips: Vec<&Trip> = data.trips.iter().filter(|x| x.vehicle_id == id).collect();
        trips.sort_by(|a, b| b.date.cmp(&a.date));
        let points = stats::odo_points(&data, &id);
        let per_day = stats::km_per_day(&data, &id, date::today());
        col.append(&stat_row(
            stat_tile(t("Odometer"), &fmt.distance(stats::current_km(&data, &id)), None),
            stat_tile(t("Average per day"), &per_day.map(|p| fmt.distance_d(Some(p), 1)).unwrap_or_else(|| "–".into()), per_day.map(|p| f("≈ {distance} per month", &[("distance", &fmt.distance(Some(p * 30.4)))])).as_deref()),
        ));
        col.append(&stat_row(
            stat_tile(t("Ridden"), &fmt.distance(Some(stats::ridden(&points))), Some(t("Since your first log"))),
            stat_tile(t("Trips"), &fmt.distance(Some(trips.iter().map(|x| x.km).sum())), Some(&plural(trips.len() as i64, "{n} trip", "{n} trips", &[]))),
        ));
        col.append(&note(t("The odometer also comes from fuel, service, mod and temperature entries. The average uses the last 90 days, or all history while that's too short; km-based reminders are estimated from it.")));
        if points.len() >= 2 {
            let last: Vec<stats::OdoPoint> = points.iter().rev().take(60).rev().copied().collect();
            let c = card();
            c.append(&ctrl_label(&f("Odometer ({unit})", &[("unit", &fmt.distance_unit())])));
            let fm = fmt.clone();
            c.append(&charts::line_chart(last.iter().map(|p| fmt.km_to_user(p.km)).collect(), move |v| fm.num(Some(v), 0), Some(fmt.short_date_of(last[0].date)), Some(fmt.short_date_of(points[points.len() - 1].date))));
            col.append(&c);
        }
        let (g, lb) = list_group(Some(t("Readings")), None);
        if readings.is_empty() {
            let (w2, id2) = (w.clone(), id.clone());
            lb.append(&entry_row(t("No separate readings yet"), None, None, None, Some(Box::new(move || odometer_edit(&w2, &id2, None)))));
        }
        for r in readings {
            let mut sub = vec![fmt.date(Some(&r.date))];
            if !r.note.is_empty() {
                sub.push(r.note.clone());
            }
            let (w2, id2, rid) = (w.clone(), id.clone(), r.id.clone());
            lb.append(&entry_row(&fmt.distance(Some(r.km)), Some(&sub.join(" · ")), None, None, Some(Box::new(move || odometer_edit(&w2, &id2, Some(&rid))))));
        }
        col.append(&g);
        let (g, lb) = list_group(Some(t("Trips")), None);
        if trips.is_empty() {
            let (w2, id2) = (w.clone(), id.clone());
            lb.append(&entry_row(t("No trips yet"), Some(t("Log a ride with its distance, no GPS needed")), None, None, Some(Box::new(move || trip_edit(&w2, &id2, None)))));
        }
        for tr in trips {
            let (w2, id2, tid) = (w.clone(), id.clone(), tr.id.clone());
            let title = if tr.purpose.is_empty() { t("Trip").to_string() } else { tr.purpose.clone() };
            lb.append(&entry_row(&title, Some(&fmt.date(Some(&tr.date))), Some(&fmt.distance_d(Some(tr.km), 1)), None, Some(Box::new(move || trip_edit(&w2, &id2, Some(&tid))))));
        }
        col.append(&g);
    });
    let (w1, id1, w2, id2) = (win.clone(), vid.to_string(), win.clone(), vid.to_string());
    sub_page(
        t("Odometer and trips"),
        "odometer",
        &body,
        vec![square_button("ridectrl-route-symbolic", t("Add trip"), move || trip_edit(&w1, &id1, None)).upcast(), square_button("list-add-symbolic", t("Update odometer"), move || odometer_edit(&w2, &id2, None)).upcast()],
    )
}

pub fn odometer_edit(win: &Window, vid: &str, id: Option<&str>) {
    let data = store::data();
    let fmt = Fmt::current();
    let old = id.and_then(|i| data.odometer.iter().find(|x| x.id == i)).cloned();
    let o = old.clone().unwrap_or_default();
    let current = stats::current_km(&data, vid);
    let (cell, save) = save_cell();
    let delete = old.as_ref().and_then(|x| {
        let (w, oid) = (win.clone(), x.id.clone());
        Delete::entry(move || {
            store::update(|d| d.odometer.retain(|e| e.id != oid));
            w.pop();
        })
    });
    let (page, form) = forms::form_page(win, if old.is_none() { t("Update odometer") } else { t("Edit odometer reading") }, save, delete);
    let km = forms::number(&form, t("Odometer"), &fmt.distance_input(old.as_ref().map(|x| x.km)), Some(fmt.distance_unit()), true, current.map(|c| fmt.distance_input(Some(c))).as_deref());
    form.add(&km.b);
    let back = card();
    back.append(&gtk::Label::builder().label(t("Lower than before")).xalign(0.0).css_classes(["heading", "warning-text"]).build());
    back.append(&label(&f("The current odometer is {distance}. You can still save this, for example after a gauge swap: ridden distance only counts increases, so it isn't thrown off.", &[("distance", &fmt.distance(current))]), &[]));
    form.add(&back);
    let day = forms::date_field(&form, t("Date"), Date::parse(&o.date).or(Some(date::today())), false);
    let note_f = forms::text(&form, t("Note"), &o.note, 120, Some(t("e.g. New gauge fitted")));
    form.add(&note_f.b);
    {
        let (km, back) = (km.clone(), back.clone());
        let is_new = old.is_none();
        let fmt = fmt.clone();
        form.set_check(move || {
            let v = parse_number(&km.text()).map(|x| fmt.user_to_km(x));
            back.set_visible(is_new && v.zip(current).is_some_and(|(a, c)| a < c));
            v.is_some_and(|x| x >= 0.0)
        });
    }
    let (w, vid) = (win.clone(), vid.to_string());
    cell.replace(Some(Rc::new(move || {
        let fmt = Fmt::current();
        let r = OdometerReading {
            id: old.as_ref().map(|x| x.id.clone()).unwrap_or_else(new_id),
            vehicle_id: vid.clone(),
            date: day.get().unwrap_or_else(date::today).iso(),
            km: fmt.user_to_km(parse_number(&km.text()).unwrap_or(0.0)),
            note: note_f.text().trim().to_string(),
        };
        let is_new = old.is_none();
        store::update(move |d| {
            if is_new {
                d.odometer.push(r);
            } else if let Some(x) = d.odometer.iter_mut().find(|x| x.id == r.id) {
                *x = r;
            }
        });
        w.pop();
    })));
    win.push(&page);
}

pub fn trip_edit(win: &Window, vid: &str, id: Option<&str>) {
    let data = store::data();
    let fmt = Fmt::current();
    let old = id.and_then(|i| data.trips.iter().find(|x| x.id == i)).cloned();
    let o = old.clone().unwrap_or_default();
    let (cell, save) = save_cell();
    let delete = old.as_ref().and_then(|x| {
        let (w, oid) = (win.clone(), x.id.clone());
        Delete::entry(move || {
            store::update(|d| d.trips.retain(|e| e.id != oid));
            w.pop();
        })
    });
    let (page, form) = forms::form_page(win, if old.is_none() { t("Add trip") } else { t("Edit trip") }, save, delete);
    let km = forms::number(&form, t("Distance"), &fmt.distance_input(old.as_ref().map(|x| x.km)), Some(fmt.distance_unit()), true, None);
    form.add(&km.b);
    let day = forms::date_field(&form, t("Date"), Date::parse(&o.date).or(Some(date::today())), false);
    let purpose = forms::multiline(&form, t("Purpose / notes"), &o.purpose, 200, 2, None);
    form.note(t("Trips are just a log; RideCtrl doesn't track your location."));
    {
        let km = km.clone();
        form.set_check(move || parse_number(&km.text()).is_some_and(|x| x > 0.0));
    }
    let (w, vid) = (win.clone(), vid.to_string());
    cell.replace(Some(Rc::new(move || {
        let fmt = Fmt::current();
        let tr = Trip {
            id: old.as_ref().map(|x| x.id.clone()).unwrap_or_else(new_id),
            vehicle_id: vid.clone(),
            date: day.get().unwrap_or_else(date::today).iso(),
            km: fmt.user_to_km(parse_number(&km.text()).unwrap_or(0.0)),
            purpose: forms::text_of(&purpose).trim().to_string(),
        };
        let is_new = old.is_none();
        store::update(move |d| {
            if is_new {
                d.trips.push(tr);
            } else if let Some(x) = d.trips.iter_mut().find(|x| x.id == tr.id) {
                *x = tr;
            }
        });
        w.pop();
    })));
    win.push(&page);
}

// ---------------------------------------------------------------- Documents

pub fn docs_page(win: &Window, vid: &str) -> adw::NavigationPage {
    let (w, id) = (win.clone(), vid.to_string());
    let body = live_column(move |col| {
        let data = store::data();
        let fmt = Fmt::current();
        let today = date::today();
        let mut docs: Vec<&VehicleDoc> = data.docs.iter().filter(|d| d.vehicle_id == id).collect();
        docs.sort_by(|a, b| a.expiry.clone().unwrap_or_else(|| "9999".into()).cmp(&b.expiry.clone().unwrap_or_else(|| "9999".into())));
        if docs.is_empty() {
            let (w2, id2) = (w.clone(), id.clone());
            col.append(&message_view("x-office-document-symbolic", t("No documents yet"), Some(t("Keep insurance, registration and inspection papers here with their expiry date and photos, and get a reminder before they run out.")), Some((t("Add document"), Box::new(move || doc_edit(&w2, &id2, None))))));
            return;
        }
        let (g, lb) = list_group(None, None);
        for d in docs {
            let days = stats::doc_days_left(d, today);
            let mut sub = vec![];
            if !d.title.is_empty() {
                sub.push(labels::doc_type(d.kind).to_string());
            }
            sub.push(match days {
                None => t("No expiry date").to_string(),
                Some(x) if x < 0 => f("Expired {date}", &[("date", &fmt.date(d.expiry.as_deref()))]),
                Some(x) => plural(x, "Expires in {n} day ({date})", "Expires in {n} days ({date})", &[("date", &fmt.date(d.expiry.as_deref()))]),
            });
            let title = if d.title.is_empty() { labels::doc_type(d.kind).to_string() } else { d.title.clone() };
            let st = stats::doc_state(d, today);
            let tag = (st != DueState::Unknown).then(|| due_tag(st).upcast());
            let (w2, id2, did) = (w.clone(), id.clone(), d.id.clone());
            lb.append(&entry_row(&title, Some(&sub.join(" · ")), None, tag, Some(Box::new(move || doc_edit(&w2, &id2, Some(&did))))));
        }
        col.append(&g);
    });
    let (w, id) = (win.clone(), vid.to_string());
    sub_page(t("Documents"), "docs", &body, vec![square_button("list-add-symbolic", t("Add document"), move || doc_edit(&w, &id, None)).upcast()])
}

pub fn doc_edit(win: &Window, vid: &str, id: Option<&str>) {
    let data = store::data();
    let fmt = Fmt::current();
    let old = id.and_then(|i| data.docs.iter().find(|x| x.id == i)).cloned();
    let o = old.clone().unwrap_or(VehicleDoc { warn_days: 30, ..Default::default() });
    let (cell, save) = save_cell();
    let delete = old.as_ref().and_then(|x| {
        let (w, oid) = (win.clone(), x.id.clone());
        Delete::entry(move || {
            store::update(|d| d.docs.retain(|e| e.id != oid));
            w.pop();
        })
    });
    let (page, form) = forms::form_page(win, if old.is_none() { t("Add document") } else { t("Edit document") }, save, delete);
    let kind = forms::choice(&form, t("Type"), DocType::ALL.iter().map(|d| (*d, labels::doc_type(*d).to_string())).collect(), o.kind, |_| {});
    let title = forms::text(&form, t("Title"), &o.title, 80, Some(t("e.g. Insurer and policy")));
    form.add(&title.b);
    let expiry = forms::date_field(&form, t("Expires on"), date::parse(o.expiry.as_deref()), true);
    let warn = forms::number(&form, t("Remind before"), &o.warn_days.to_string(), Some(t("days")), false, None);
    let cost = forms::number(&form, t("Cost"), &fmt.money_input(o.cost), Some(&fmt.currency_symbol()), true, None);
    form.pair(&warn.b, &cost.b);
    form.note(t("The cost counts under Documents in this vehicle's costs, on the expiry date."));
    let photos = forms::photo_strip(&form, t("Photos of the document"), o.photos.clone(), false);
    let notes = forms::multiline(&form, t("Notes"), &o.notes, 2000, 3, None);
    let (w, vid) = (win.clone(), vid.to_string());
    cell.replace(Some(Rc::new(move || {
        let d = VehicleDoc {
            id: old.as_ref().map(|x| x.id.clone()).unwrap_or_else(new_id),
            vehicle_id: vid.clone(),
            kind: *kind.borrow(),
            title: title.text().trim().to_string(),
            expiry: expiry.get().map(|x| x.iso()),
            cost: parse_number(&cost.text()),
            warn_days: parse_int(&warn.text()).map(|x| x.clamp(0, 365)).unwrap_or(30),
            photos: photos.borrow().clone(),
            notes: forms::text_of(&notes).trim().to_string(),
        };
        let is_new = old.is_none();
        store::update(move |data| {
            if is_new {
                data.docs.push(d);
            } else if let Some(x) = data.docs.iter_mut().find(|x| x.id == d.id) {
                *x = d;
            }
        });
        w.pop();
    })));
    win.push(&page);
}

// ---------------------------------------------------------------- Notes

pub fn notes_page(win: &Window, vid: &str) -> adw::NavigationPage {
    let (w, id) = (win.clone(), vid.to_string());
    let body = live_column(move |col| {
        let data = store::data();
        let fmt = Fmt::current();
        let mut notes: Vec<&VehicleNote> = data.notes.iter().filter(|n| n.vehicle_id == id).collect();
        notes.sort_by(|a, b| b.date.cmp(&a.date));
        if notes.is_empty() {
            let (w2, id2) = (w.clone(), id.clone());
            col.append(&message_view("ridectrl-notes-symbolic", t("No notes yet"), Some(t("Anything worth remembering about this vehicle.")), Some((t("Add note"), Box::new(move || note_edit(&w2, &id2, None))))));
            return;
        }
        for n in notes {
            let c = vbox(6);
            c.append(&ctrl_label(&fmt.date(Some(&n.date))));
            c.append(&label(&n.text, &[]));
            let (w2, id2, nid) = (w.clone(), id.clone(), n.id.clone());
            col.append(&card_button(&c, move || note_edit(&w2, &id2, Some(&nid))));
        }
    });
    let (w, id) = (win.clone(), vid.to_string());
    sub_page(t("Notes"), "notes", &body, vec![square_button("list-add-symbolic", t("Add note"), move || note_edit(&w, &id, None)).upcast()])
}

pub fn note_edit(win: &Window, vid: &str, id: Option<&str>) {
    let data = store::data();
    let old = id.and_then(|i| data.notes.iter().find(|x| x.id == i)).cloned();
    let o = old.clone().unwrap_or_default();
    let (cell, save) = save_cell();
    let delete = old.as_ref().and_then(|x| {
        let (w, oid) = (win.clone(), x.id.clone());
        Delete::entry(move || {
            store::update(|d| d.notes.retain(|e| e.id != oid));
            w.pop();
        })
    });
    let (page, form) = forms::form_page(win, if old.is_none() { t("Add note") } else { t("Edit note") }, save, delete);
    let day = forms::date_field(&form, t("Date"), Date::parse(&o.date).or(Some(date::today())), false);
    let text = forms::multiline(&form, t("Note"), &o.text, 8000, 6, None);
    {
        let text = text.clone();
        form.set_check(move || !forms::text_of(&text).trim().is_empty());
    }
    let (w, vid) = (win.clone(), vid.to_string());
    cell.replace(Some(Rc::new(move || {
        let n = VehicleNote { id: old.as_ref().map(|x| x.id.clone()).unwrap_or_else(new_id), vehicle_id: vid.clone(), date: day.get().unwrap_or_else(date::today).iso(), text: forms::text_of(&text).trim().to_string() };
        let is_new = old.is_none();
        store::update(move |d| {
            if is_new {
                d.notes.push(n);
            } else if let Some(x) = d.notes.iter_mut().find(|x| x.id == n.id) {
                *x = n;
            }
        });
        w.pop();
    })));
    win.push(&page);
}

// ---------------------------------------------------------------- Costs

/// Total cost of ownership: per category, per year, and per km ridden; and the yearly report.
pub fn costs_page(win: &Window, vid: &str) -> adw::NavigationPage {
    let (w, id) = (win.clone(), vid.to_string());
    let body = live_column(move |col| {
        let data = store::data();
        let fmt = Fmt::current();
        let lines = stats::cost_lines(&data, &id);
        let electric = data.vehicle(&id).is_some_and(|v| v.is_electric());
        if lines.is_empty() {
            let (w2, id2) = (w.clone(), id.clone());
            col.append(&message_view("ridectrl-money-symbolic", t("No costs yet"), Some(t("Purchase price, fuel, oil, services, parts, mods and documents add up here.")), Some((t("Yearly report (PDF)"), Box::new(move || pick_report_year(&w2, &id2))))));
            return;
        }
        let total: f64 = lines.iter().map(|l| l.amount).sum();
        let running: f64 = lines.iter().filter(|l| l.category != CostCategory::Purchase).map(|l| l.amount).sum();
        let km = stats::ridden(&stats::odo_points(&data, &id));
        let by_cat: Vec<(CostCategory, f64)> = CostCategory::ALL.iter().map(|c| (*c, lines.iter().filter(|l| l.category == *c).map(|l| l.amount).sum::<f64>())).filter(|x| x.1 > 0.0).collect();
        let mut by_year: std::collections::BTreeMap<String, f64> = Default::default();
        for l in lines.iter().filter(|l| l.category != CostCategory::Purchase) {
            if let Some(d) = &l.date {
                *by_year.entry(d.chars().take(4).collect()).or_default() += l.amount;
            }
        }
        col.append(&stat_row(stat_tile(t("Total cost of ownership"), &fmt.money(Some(total)), Some(t("Including the purchase"))), stat_tile(t("Running cost"), &fmt.money(Some(running)), Some(t("Everything but the purchase")))));
        col.append(&stat_row(stat_tile(t("Cost per distance"), &fmt.money_per_distance((km > 0.0).then(|| running / km)), Some(t("Running cost over distance ridden"))), stat_tile(t("Ridden"), &fmt.distance(Some(km)), None)));
        let (g, lb) = list_group(Some(t("By category")), None);
        for (c, sum) in &by_cat {
            lb.append(&entry_row(labels::cost_for(*c, electric), (total > 0.0).then(|| format!("{} %", fmt.num(Some(sum / total * 100.0), 0))).as_deref(), Some(&fmt.money(Some(*sum))), None, None));
        }
        col.append(&g);
        if by_cat.len() > 1 {
            let c = card();
            c.append(&ctrl_label(t("By category")));
            let fm = fmt.clone();
            c.append(&charts::bar_chart(by_cat.iter().map(|(c, v)| (labels::cost_for(*c, electric).chars().take(5).collect(), *v)).collect(), move |v| fm.money_short(v)));
            col.append(&c);
        }
        if !by_year.is_empty() {
            let c = card();
            c.append(&ctrl_label(t("Per year (running)")));
            let fm = fmt.clone();
            c.append(&charts::bar_chart(by_year.into_iter().collect(), move |v| fm.money_short(v)));
            col.append(&c);
        }
        col.append(&note(t("Inventory parts count when they're used in a service or mod, at their price. Documents count on their expiry date.")));
    });
    let (w, id) = (win.clone(), vid.to_string());
    sub_page(t("Costs"), "costs", &body, vec![square_button("ridectrl-pdf-symbolic", t("Yearly report (PDF)"), move || pick_report_year(&w, &id)).upcast()])
}

/// The yearly report as a PDF, made on the phone and saved where you choose.
fn pick_report_year(win: &Window, vid: &str) {
    let data = store::data();
    let years = stats::logged_years(&data, vid, date::today());
    let name = data.vehicle(vid).map(|v| v.name.clone()).unwrap_or_default();
    let (w, id) = (win.clone(), vid.to_string());
    choice_sheet(win.widget(), t("Report for which year?"), years.iter().map(|y| (*y, y.to_string())).collect(), None, move |y| {
        let file_name = format!("RideCtrl-{}-{y}.pdf", paths::safe_part(&name, "vehicle"));
        let (w2, id2) = (w.clone(), id.clone());
        save_file(&w, &file_name, "application/pdf", move |path| {
            let Some(report) = stats::year_report(&store::data(), &id2, y) else { return };
            let fmt = Fmt::current();
            let w3 = w2.clone();
            crate::rt::spawn(move || crate::pdf::write(&report, &fmt, &path), move |ok| w3.toast(if ok { t("Report saved") } else { t("Couldn't make the report") }));
        });
    });
}

/// Asks where to save a file with the file chooser; [on] gets the path.
pub fn save_file(win: &Window, name: &str, mime: &str, on: impl Fn(std::path::PathBuf) + 'static) {
    crate::data::lock::expect_return();
    let filter = gtk::FileFilter::new();
    filter.add_mime_type(mime);
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let fd = gtk::FileDialog::builder().initial_name(name).modal(true).filters(&filters).build();
    if let Some(dir) = glib::user_special_dir(glib::UserDirectory::Documents) {
        fd.set_initial_folder(Some(&gio::File::for_path(dir)));
    }
    fd.save(Some(win.widget()), gio::Cancellable::NONE, move |r| {
        if let Ok(file) = r
            && let Some(p) = file.path() {
                on(p);
            }
    });
}
