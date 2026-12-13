// SPDX-License-Identifier: GPL-3.0-only
//! Maintenance (MaintenanceScreens.kt): every service item with its state, the service history,
//! editing a service item, and logging a service.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use adw::prelude::*;

use crate::data::date::{self, Date};
use crate::data::model::*;
use crate::data::stats::{self, DueState};
use crate::data::units::{parse_int, parse_number, Fmt};
use crate::data::{settings, store};
use crate::i18n::{f, plural, t};
use crate::ui::forms::{self, Delete};
use crate::ui::widgets::*;
use crate::ui::window::Window;

/// Maintenance for one vehicle: every service item with its state (OK, soon, overdue), then the
/// service history. Intervals are the user's own; nothing here is a manufacturer figure.
pub fn page(win: &Window, vid: &str) -> adw::NavigationPage {
    let (w, id) = (win.clone(), vid.to_string());
    let body = live_column(move |col| build(&w, col, &id));
    let (w1, id1, w2, id2) = (win.clone(), vid.to_string(), win.clone(), vid.to_string());
    sub_page(
        t("Maintenance"),
        "maintenance",
        &body,
        vec![
            square_button("ridectrl-additem-symbolic", t("Add service item"), move || item_edit(&w1, &id1, None)).upcast(),
            square_button("list-add-symbolic", t("Log service"), move || service_edit(&w2, &id2, None, None)).upcast(),
        ],
    )
}

fn build(win: &Window, col: &gtk::Box, vid: &str) {
    let data = store::data();
    let s = settings::load();
    let fmt = Fmt::new(s.clone());
    let due = stats::due_list(&data, vid, s.warn_days, s.warn_km, date::today());
    let mut records: Vec<&ServiceRecord> = data.services.iter().filter(|r| r.vehicle_id == vid).collect();
    records.sort_by(|a, b| b.date.cmp(&a.date).then(b.odometer.unwrap_or(0.0).total_cmp(&a.odometer.unwrap_or(0.0))));
    let item_names: HashMap<&str, &str> = data.service_items.iter().map(|i| (i.id.as_str(), i.name.as_str())).collect();
    if due.is_empty() && records.is_empty() {
        // A 4-stroke gets the 4-stroke list; every other vehicle the 2-stroke scooter list.
        let engine = data.vehicle(vid).map(|v| v.engine).unwrap_or_default();
        let four = engine == EngineType::FourStroke;
        let id = vid.to_string();
        col.append(&message_view(
            "ridectrl-wrench-symbolic",
            t("No service items"),
            Some(if four { t("Add the things you service, with your own intervals, or start from the 4-stroke scooter list (every interval blank).") } else { t("Add the things you service, with your own intervals, or start from the 2-stroke scooter list (every interval blank).") }),
            Some((
                if four { t("Add the 4-stroke list") } else { t("Add the scooter list") },
                Box::new(move || {
                    let id = id.clone();
                    store::update(move |d| {
                        for (n, note) in starter_list_for(engine) {
                            d.service_items.push(ServiceItem { id: new_id(), vehicle_id: id.clone(), name: n.into(), notes: note.unwrap_or_default().into(), ..Default::default() });
                        }
                    });
                }),
            )),
        ));
        return;
    }
    col.append(&note(&f("Soon means within {days} days or {distance}, counting your average riding. Intervals are your own, not manufacturer figures.", &[("days", &s.warn_days), ("distance", &fmt.distance(Some(s.warn_km)))])));
    let (g, lb) = list_group(Some(t("Service items")), None);
    for d in &due {
        let mut interval = vec![];
        if let Some(k) = d.item.interval_km {
            interval.push(f("Every {distance}", &[("distance", &fmt.distance(Some(k)))]));
        }
        if let Some(n) = d.item.interval_days {
            interval.push(plural(n as i64, "Every {n} day", "Every {n} days", &[]));
        }
        let interval = if interval.is_empty() { t("No interval set").to_string() } else { interval.join(" · ") };
        let status = if d.state == DueState::Unknown && (d.item.interval_km.is_some() || d.item.interval_days.is_some()) {
            t("Not done yet in RideCtrl: log a service or set when it was last done").to_string()
        } else {
            crate::ui::garage::due_line(&fmt, d)
        };
        let sub: Vec<String> = [interval, status].into_iter().filter(|x| !x.is_empty()).collect();
        let (w, id, iid) = (win.clone(), vid.to_string(), d.item.id.clone());
        lb.append(&entry_row(&d.item.name, Some(&sub.join("\n")), None, Some(due_tag(d.state).upcast()), Some(Box::new(move || item_edit(&w, &id, Some(&iid))))));
    }
    col.append(&g);
    let (g, lb) = list_group(Some(t("Service history")), None);
    if records.is_empty() {
        let (w, id) = (win.clone(), vid.to_string());
        lb.append(&entry_row(t("No services logged yet"), Some(t("Tap to log the first one")), None, None, Some(Box::new(move || service_edit(&w, &id, None, None)))));
    }
    for r in records {
        let cost = r.labour_cost.unwrap_or(0.0) + r.other_parts_cost.unwrap_or(0.0) + stats::parts_cost(&data, &r.parts);
        let mut title = vec![fmt.date(Some(&r.date))];
        if let Some(o) = r.odometer {
            title.push(fmt.distance(Some(o)));
        }
        let items: Vec<&str> = r.item_ids.iter().filter_map(|i| item_names.get(i.as_str()).copied()).collect();
        let sub = if items.is_empty() { r.notes.chars().take(80).collect() } else { items.join(", ") };
        let (w, id, rid) = (win.clone(), vid.to_string(), r.id.clone());
        lb.append(&entry_row(&title.join(" · "), Some(&sub), (cost > 0.0).then(|| fmt.money(Some(cost))).as_deref(), None, Some(Box::new(move || service_edit(&w, &id, Some(&rid), None)))));
    }
    col.append(&g);
}

/// A service item: name, intervals (km and/or days, both optional), when it was last done before RideCtrl.
pub fn item_edit(win: &Window, vid: &str, id: Option<&str>) {
    let data = store::data();
    let fmt = Fmt::current();
    let old = id.and_then(|i| data.service_items.iter().find(|x| x.id == i)).cloned();
    let o = old.clone().unwrap_or_default();
    let save_cell: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let sc = save_cell.clone();
    let delete = old.as_ref().and_then(|x| {
        let (w, oid) = (win.clone(), x.id.clone());
        Delete::entry(move || {
            store::update(|d| {
                d.service_items.retain(|i| i.id != oid);
                for s in &mut d.services {
                    s.item_ids.retain(|i| *i != oid);
                }
            });
            w.pop();
        })
    });
    let (page, form) = forms::form_page(win, if old.is_none() { t("Add service item") } else { t("Edit service item") }, move || {
        if let Some(f) = sc.borrow().clone() {
            f();
        }
    }, delete);
    let name = forms::text(&form, t("Name"), &o.name, 60, None);
    form.add(&name.b);
    form.heading(t("Interval (your own)"));
    let km = forms::number(&form, t("Every (distance)"), &fmt.distance_input(o.interval_km), Some(fmt.distance_unit()), true, None);
    form.add(&km.b);
    let months = forms::number(&form, t("Every (months)"), &o.interval_days.filter(|d| d % 30 == 0).map(|d| (d / 30).to_string()).unwrap_or_default(), None, false, None);
    let days = forms::number(&form, t("or (days)"), &o.interval_days.filter(|d| d % 30 != 0).map(|d| d.to_string()).unwrap_or_default(), None, false, None);
    form.pair(&months.b, &days.b);
    {
        // Months or days: typing one clears the other.
        let d2 = days.clone();
        months.e.connect_changed(move |e| {
            if !e.text().is_empty() && !d2.text().is_empty() {
                d2.e.set_text("");
            }
        });
        let m2 = months.clone();
        days.e.connect_changed(move |e| {
            if !e.text().is_empty() && !m2.text().is_empty() {
                m2.e.set_text("");
            }
        });
    }
    form.note(t("Fill in km, time or both; whichever comes first counts. Leave both empty to just keep a history."));
    form.heading(t("Last done before RideCtrl"));
    let base_date = forms::date_field(&form, t("Date"), date::parse(o.baseline_date.as_deref()), true);
    let base_km = forms::number(&form, t("Odometer"), &fmt.distance_input(o.baseline_km), Some(fmt.distance_unit()), true, None);
    form.add(&base_km.b);
    form.note(t("Only needed until you log a service with this item; the newest service record always wins."));
    let notes = forms::multiline(&form, t("Notes"), &o.notes, 1000, 2, None);
    {
        let name = name.clone();
        form.set_check(move || !name.text().trim().is_empty());
    }
    let (w, vid) = (win.clone(), vid.to_string());
    save_cell.replace(Some(Rc::new(move || {
        let fmt = Fmt::current();
        let interval_days = parse_int(&days.text()).or_else(|| parse_int(&months.text()).map(|m| m * 30));
        let item = ServiceItem {
            id: old.as_ref().map(|x| x.id.clone()).unwrap_or_else(new_id),
            vehicle_id: vid.clone(),
            name: name.text().trim().to_string(),
            interval_km: parse_number(&km.text()).filter(|k| *k > 0.0).map(|k| fmt.user_to_km(k)),
            interval_days: interval_days.filter(|d| *d > 0),
            notes: forms::text_of(&notes).trim().to_string(),
            baseline_date: base_date.get().map(|d| d.iso()),
            baseline_km: parse_number(&base_km.text()).map(|k| fmt.user_to_km(k)),
        };
        let is_new = old.is_none();
        store::update(move |d| {
            if is_new {
                d.service_items.push(item);
            } else if let Some(x) = d.service_items.iter_mut().find(|x| x.id == item.id) {
                *x = item;
            }
        });
        w.pop();
    })));
    win.push(&page);
}

/// A service record: what was done, with which parts, what it cost and who did it. Saving it resets
/// the "next due" of every item done, and takes the inventory parts used out of stock.
pub fn service_edit(win: &Window, vid: &str, id: Option<&str>, item_id: Option<&str>) {
    let data = store::data();
    let fmt = Fmt::current();
    let old = id.and_then(|i| data.services.iter().find(|x| x.id == i)).cloned();
    let o = old.clone().unwrap_or_default();
    let items: Vec<ServiceItem> = data.service_items.iter().filter(|i| i.vehicle_id == vid).cloned().collect();
    let parts: Vec<Part> = data.parts.iter().filter(|p| p.vehicle_ids.is_empty() || p.vehicle_ids.iter().any(|v| v == vid)).cloned().collect();
    let save_cell: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let sc = save_cell.clone();
    let delete = old.as_ref().and_then(|x| {
        let (w, rec) = (win.clone(), x.clone());
        Delete::with(t("Delete this entry?"), t("The record is removed, the items' next due goes back to the previous service, and inventory parts used go back into stock."), move || {
            let rec = rec.clone();
            store::update(move |d| {
                stats::apply_stock_change(d, &rec.parts, &[]);
                d.services.retain(|s| s.id != rec.id);
            });
            w.pop();
        })
    });
    let (page, form) = forms::form_page(win, if old.is_none() { t("Log service") } else { t("Edit service") }, move || {
        if let Some(f) = sc.borrow().clone() {
            f();
        }
    }, delete);
    let day = forms::date_field(&form, t("Date"), Date::parse(&o.date).or(Some(date::today())), false);
    let odo_value = if old.is_some() { o.odometer } else { stats::current_km(&data, vid) };
    let odo = forms::number(&form, t("Odometer"), &fmt.distance_input(odo_value), Some(fmt.distance_unit()), true, None);
    form.add(&odo.b);
    let done_init: BTreeSet<String> = if old.is_some() { o.item_ids.iter().cloned().collect() } else { item_id.map(|i| i.to_string()).into_iter().collect() };
    let done = forms::multi_select(&form, t("Items done"), items.iter().map(|i| (i.id.clone(), i.name.clone())).collect(), done_init, t("None picked"));
    if items.is_empty() {
        form.note(t("Add service items in Maintenance to tick them here."));
    }
    let used = forms::part_uses(&form, t("Parts from your inventory"), parts, o.parts.clone());
    form.heading(t("Cost"));
    let other = forms::number(&form, t("Other parts"), &fmt.money_input(o.other_parts_cost), Some(&fmt.currency_symbol()), true, None);
    let labour = forms::number(&form, t("Labour"), &fmt.money_input(o.labour_cost), Some(&fmt.currency_symbol()), true, None);
    form.pair(&other.b, &labour.b);
    let total_note = form.note("");
    let shop_cell = Rc::new(RefCell::new(None::<forms::Field>));
    let shop = forms::text(&form, t("Shop"), &o.shop, 60, None);
    let by_cell = Rc::new(RefCell::new(o.done_by));
    let shop_b = shop.b.clone();
    let bc = by_cell.clone();
    forms::choice(&form, t("Done by"), vec![(DoneBy::Me, t("Me").to_string()), (DoneBy::Shop, t("A shop").to_string())], o.done_by, move |v| {
        bc.replace(*v);
        shop_b.set_visible(*v == DoneBy::Shop);
    });
    form.add(&shop.b);
    shop.b.set_visible(o.done_by == DoneBy::Shop);
    shop_cell.replace(Some(shop.clone()));
    let photos = forms::photo_strip(&form, t("Photos"), o.photos.clone(), false);
    let notes = forms::multiline(&form, t("Notes"), &o.notes, 2000, 3, None);
    {
        let (done, notes, odo, other, labour, used, total_note) = (done.clone(), notes.clone(), odo.clone(), other.clone(), labour.clone(), used.clone(), total_note.clone());
        let fmt = fmt.clone();
        form.set_check(move || {
            let d = store::data();
            let total = parse_number(&labour.text()).unwrap_or(0.0) + parse_number(&other.text()).unwrap_or(0.0) + stats::parts_cost(&d, &used.borrow());
            total_note.set_label(&f("Total {amount}, including inventory parts at their price.", &[("amount", &fmt.money(Some(total)))]));
            let o = odo.text();
            (!done.borrow().is_empty() || !forms::text_of(&notes).trim().is_empty()) && (o.trim().is_empty() || parse_number(&o).is_some())
        });
    }
    let (w, vid) = (win.clone(), vid.to_string());
    save_cell.replace(Some(Rc::new(move || {
        let fmt = Fmt::current();
        let by = *by_cell.borrow();
        let rec = ServiceRecord {
            id: old.as_ref().map(|x| x.id.clone()).unwrap_or_else(new_id),
            vehicle_id: vid.clone(),
            date: day.get().unwrap_or_else(date::today).iso(),
            odometer: parse_number(&odo.text()).map(|k| fmt.user_to_km(k)),
            item_ids: items.iter().filter(|i| done.borrow().contains(&i.id)).map(|i| i.id.clone()).collect(),
            parts: used.borrow().clone(),
            other_parts_cost: parse_number(&other.text()),
            labour_cost: parse_number(&labour.text()),
            done_by: by,
            shop: if by == DoneBy::Shop { shop_cell.borrow().as_ref().map(|s| s.text().trim().to_string()).unwrap_or_default() } else { String::new() },
            photos: photos.borrow().clone(),
            notes: forms::text_of(&notes).trim().to_string(),
        };
        let before = old.as_ref().map(|x| x.parts.clone()).unwrap_or_default();
        let is_new = old.is_none();
        store::update(move |d| {
            stats::apply_stock_change(d, &before, &rec.parts);
            if is_new {
                d.services.push(rec);
            } else if let Some(x) = d.services.iter_mut().find(|x| x.id == rec.id) {
                *x = rec;
            }
        });
        w.pop();
    })));
    win.push(&page);
}
