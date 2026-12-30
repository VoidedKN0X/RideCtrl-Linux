// SPDX-License-Identifier: GPL-3.0-only
//! The parts inventory, the mods log and the specs sheet (PartsScreens.kt).

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use adw::prelude::*;

use crate::data::date::{self, Date};
use crate::data::model::*;
use crate::data::stats;
use crate::data::units::{parse_int, parse_number, Fmt};
use crate::data::store;
use crate::i18n::{f, t};
use crate::ui::forms::{self, Delete};
use crate::ui::widgets::*;
use crate::ui::window::Window;
use crate::ui::photos;

/// The parts inventory, shared by every vehicle: low-stock parts first.
pub fn parts_page(win: &Window) -> adw::NavigationPage {
    let w = win.clone();
    let body = live_column(move |col| {
        let data = store::data();
        let fmt = Fmt::current();
        let names: HashMap<&str, &str> = data.vehicles.iter().map(|v| (v.id.as_str(), v.name.as_str())).collect();
        let mut parts: Vec<&Part> = data.parts.iter().collect();
        parts.sort_by(|a, b| b.is_low().cmp(&a.is_low()).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        if parts.is_empty() {
            let w2 = w.clone();
            col.append(&message_view("package-x-generic-symbolic", t("No parts yet"), Some(t("Keep spares and bought parts here with their part number and price. Use them in a service or mod and they come out of stock.")), Some((t("Add part"), Box::new(move || part_edit(&w2, None, None))))));
            return;
        }
        let (g, lb) = list_group(None, None);
        for p in parts {
            let mut sub = vec![];
            let bn: Vec<&str> = [p.brand.as_str(), p.part_number.as_str()].into_iter().filter(|x| !x.is_empty()).collect();
            if !bn.is_empty() {
                sub.push(bn.join(" "));
            }
            let fits: Vec<&str> = p.vehicle_ids.iter().filter_map(|i| names.get(i.as_str()).copied()).collect();
            sub.push(if fits.is_empty() { t("Any vehicle").to_string() } else { fits.join(", ") });
            let tag = status_tag(&f("{count} left", &[("count", &p.quantity)]), if p.is_low() { "warning" } else { "" });
            let (w2, pid) = (w.clone(), p.id.clone());
            lb.append(&entry_row(&p.name, Some(&sub.join("\n")), None, Some(tag.upcast()), Some(Box::new(move || part_edit(&w2, Some(&pid), None)))));
        }
        col.append(&g);
        col.append(&note(&f("Stock value {amount}", &[("amount", &fmt.money(Some(data.parts.iter().map(|p| p.price.unwrap_or(0.0) * p.quantity as f64).sum())))])));
    });
    let w = win.clone();
    sub_page(t("Parts inventory"), "parts", &body, vec![square_button("list-add-symbolic", t("Add part"), move || part_edit(&w, None, None)).upcast()])
}

pub fn part_edit(win: &Window, id: Option<&str>, vid: Option<&str>) {
    let data = store::data();
    let fmt = Fmt::current();
    let old = id.and_then(|i| data.parts.iter().find(|x| x.id == i)).cloned();
    let o = old.clone().unwrap_or_default();
    let save_cell: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let sc = save_cell.clone();
    let delete = old.as_ref().and_then(|x| {
        let (w, oid) = (win.clone(), x.id.clone());
        // Records keep their history; the part just no longer counts towards stock or costs.
        Delete::with(t("Delete this entry?"), t("The part leaves the inventory. Services and mods that used it keep their notes, but its price no longer counts in their cost."), move || {
            store::update(|d| d.parts.retain(|p| p.id != oid));
            w.pop();
        })
    });
    let (page, form) = forms::form_page(win, if old.is_none() { t("Add part") } else { t("Edit part") }, move || {
        if let Some(f) = sc.borrow().clone() {
            f();
        }
    }, delete);
    let name = forms::text(&form, t("Name"), &o.name, 80, None);
    form.add(&name.b);
    let brand = forms::text(&form, t("Brand"), &o.brand, 40, None);
    let number = forms::text(&form, t("Part number"), &o.part_number, 40, None);
    form.pair(&brand.b, &number.b);
    let wher = forms::text(&form, t("Where bought"), &o.where_bought, 80, None);
    form.add(&wher.b);
    let price = forms::number(&form, t("Price each"), &fmt.money_input(o.price), Some(&fmt.currency_symbol()), true, None);
    let qty = forms::number(&form, t("In stock"), &old.as_ref().map(|p| p.quantity).unwrap_or(1).to_string(), None, false, None);
    form.pair(&price.b, &qty.b);
    let fits_init: BTreeSet<String> = if old.is_some() { o.vehicle_ids.iter().cloned().collect() } else { vid.map(|v| v.to_string()).into_iter().collect() };
    let fits = forms::multi_select(&form, t("Fits"), data.vehicles.iter().map(|v| (v.id.clone(), v.name.clone())).collect(), fits_init, t("Any vehicle"));
    let low_on = Rc::new(std::cell::Cell::new(o.low_stock_at.is_some()));
    let low_at = forms::number(&form, t("Warn at or below"), &o.low_stock_at.unwrap_or(1).to_string(), None, false, None);
    let (lo, lb) = (low_on.clone(), low_at.b.clone());
    forms::switch(&form, t("Low-stock warning"), Some(t("Mark the part when the stock runs low")), low_on.get(), move |v| {
        lo.set(v);
        lb.set_visible(v);
    });
    form.add(&low_at.b);
    low_at.b.set_visible(low_on.get());
    let notes = forms::multiline(&form, t("Notes"), &o.notes, 1000, 2, None);
    {
        let (name, qty) = (name.clone(), qty.clone());
        form.set_check(move || !name.text().trim().is_empty() && parse_int(&qty.text()).is_some_and(|q| q >= 0));
    }
    let w = win.clone();
    save_cell.replace(Some(Rc::new(move || {
        let d0 = store::data();
        let p = Part {
            id: old.as_ref().map(|x| x.id.clone()).unwrap_or_else(new_id),
            name: name.text().trim().to_string(),
            brand: brand.text().trim().to_string(),
            part_number: number.text().trim().to_string(),
            where_bought: wher.text().trim().to_string(),
            price: parse_number(&price.text()),
            quantity: parse_int(&qty.text()).unwrap_or(0),
            vehicle_ids: d0.vehicles.iter().filter(|v| fits.borrow().contains(&v.id)).map(|v| v.id.clone()).collect(),
            low_stock_at: if low_on.get() { parse_int(&low_at.text()).map(|x| x.max(0)) } else { None },
            notes: forms::text_of(&notes).trim().to_string(),
        };
        let is_new = old.is_none();
        store::update(move |d| {
            if is_new {
                d.parts.push(p);
            } else if let Some(x) = d.parts.iter_mut().find(|x| x.id == p.id) {
                *x = p;
            }
        });
        w.pop();
    })));
    win.push(&page);
}

/// The mods log: what changed on the vehicle, and how it rides since.
pub fn mods_page(win: &Window, vid: &str) -> adw::NavigationPage {
    let (w, id) = (win.clone(), vid.to_string());
    let body = live_column(move |col| {
        let data = store::data();
        let fmt = Fmt::current();
        let mut mods: Vec<&Mod> = data.mods.iter().filter(|m| m.vehicle_id == id).collect();
        mods.sort_by(|a, b| b.date.cmp(&a.date));
        if mods.is_empty() {
            let (w2, id2) = (w.clone(), id.clone());
            col.append(&message_view("ridectrl-tune-symbolic", t("No mods yet"), Some(t("Log every change: a gauge, jetting, variator weights, an exhaust. Add before and after photos and how it rides since.")), Some((t("Add mod"), Box::new(move || mod_edit(&w2, &id2, None))))));
            return;
        }
        for m in mods {
            let c = vbox(6);
            let mut head = vec![fmt.date(Some(&m.date))];
            if let Some(o) = m.odometer {
                head.push(fmt.distance(Some(o)));
            }
            c.append(&ctrl_label(&head.join(" · ")));
            c.append(&gtk::Label::builder().label(&m.title).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(3).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["heading"]).build());
            if !m.description.is_empty() {
                let l = label(&m.description, &[]);
                l.set_lines(3);
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                c.append(&l);
            }
            let cost = m.cost.unwrap_or(0.0) + stats::parts_cost(&data, &m.parts);
            if cost > 0.0 {
                c.append(&label(&fmt.money(Some(cost)), &["dim-label", "caption"]));
            }
            let all: Vec<&String> = m.before_photos.iter().chain(m.after_photos.iter()).collect();
            if !all.is_empty() {
                let r = hbox(6);
                r.set_margin_top(4);
                for p in all.into_iter().take(4) {
                    r.append(&photos::thumb(p, 56, None));
                }
                c.append(&r);
            }
            let (w2, id2, mid) = (w.clone(), id.clone(), m.id.clone());
            col.append(&card_button(&c, move || mod_edit(&w2, &id2, Some(&mid))));
        }
    });
    let (w, id) = (win.clone(), vid.to_string());
    sub_page(t("Mods"), "mods", &body, vec![square_button("list-add-symbolic", t("Add mod"), move || mod_edit(&w, &id, None)).upcast()])
}

pub fn mod_edit(win: &Window, vid: &str, id: Option<&str>) {
    let data = store::data();
    let fmt = Fmt::current();
    let old = id.and_then(|i| data.mods.iter().find(|x| x.id == i)).cloned();
    let o = old.clone().unwrap_or_default();
    let parts: Vec<Part> = data.parts.iter().filter(|p| p.vehicle_ids.is_empty() || p.vehicle_ids.iter().any(|v| v == vid)).cloned().collect();
    let save_cell: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let sc = save_cell.clone();
    let delete = old.as_ref().and_then(|x| {
        let (w, rec) = (win.clone(), x.clone());
        Delete::entry(move || {
            let rec = rec.clone();
            store::update(move |d| {
                stats::apply_stock_change(d, &rec.parts, &[]);
                d.mods.retain(|m| m.id != rec.id);
            });
            w.pop();
        })
    });
    let (page, form) = forms::form_page(win, if old.is_none() { t("Add mod") } else { t("Edit mod") }, move || {
        if let Some(f) = sc.borrow().clone() {
            f();
        }
    }, delete);
    let title = forms::text(&form, t("What changed"), &o.title, 80, Some(t("e.g. Main jet 80 → 85")));
    form.add(&title.b);
    let day = forms::date_field(&form, t("Date"), Date::parse(&o.date).or(Some(date::today())), false);
    let odo_value = if old.is_some() { o.odometer } else { stats::current_km(&data, vid) };
    let odo = forms::number(&form, t("Odometer"), &fmt.distance_input(odo_value), Some(fmt.distance_unit()), true, None);
    form.add(&odo.b);
    let desc = forms::multiline(&form, t("Description"), &o.description, 4000, 3, None);
    let used = forms::part_uses(&form, t("Parts from your inventory"), parts, o.parts.clone());
    let cost = forms::number(&form, t("Other cost"), &fmt.money_input(o.cost), Some(&fmt.currency_symbol()), true, None);
    form.add(&cost.b);
    let before = forms::photo_strip(&form, t("Before"), o.before_photos.clone(), false);
    let after = forms::photo_strip(&form, t("After"), o.after_photos.clone(), false);
    let tuning = forms::multiline(&form, t("Tuning results"), &o.tuning_notes, 4000, 3, Some(t("Top speed, pull, temperatures, plug colour…")));
    {
        let (title, odo) = (title.clone(), odo.clone());
        form.set_check(move || !title.text().trim().is_empty() && (odo.text().trim().is_empty() || parse_number(&odo.text()).is_some()));
    }
    let (w, vid) = (win.clone(), vid.to_string());
    save_cell.replace(Some(Rc::new(move || {
        let fmt = Fmt::current();
        let m = Mod {
            id: old.as_ref().map(|x| x.id.clone()).unwrap_or_else(new_id),
            vehicle_id: vid.clone(),
            date: day.get().unwrap_or_else(date::today).iso(),
            odometer: parse_number(&odo.text()).map(|k| fmt.user_to_km(k)),
            title: title.text().trim().to_string(),
            description: forms::text_of(&desc).trim().to_string(),
            parts: used.borrow().clone(),
            cost: parse_number(&cost.text()),
            before_photos: before.borrow().clone(),
            after_photos: after.borrow().clone(),
            tuning_notes: forms::text_of(&tuning).trim().to_string(),
        };
        let prev = old.as_ref().map(|x| x.parts.clone()).unwrap_or_default();
        let is_new = old.is_none();
        store::update(move |d| {
            stats::apply_stock_change(d, &prev, &m.parts);
            if is_new {
                d.mods.push(m);
            } else if let Some(x) = d.mods.iter_mut().find(|x| x.id == m.id) {
                *x = m;
            }
        });
        w.pop();
    })));
    win.push(&page);
}

/// The specs sheet: the user's own values (tyres, plug, jetting, rollers...), each with where it
/// came from. Nothing is pre-filled or presented as official.
pub fn specs_page(win: &Window, vid: &str) -> adw::NavigationPage {
    let data = store::data();
    let v = data.vehicle(vid).cloned().unwrap_or_default();
    let col = column();
    col.append(&note(t("Nothing here is filled in for you or presented as official. Write down the values you use and where each came from (manual, forum, measured…).")));
    let save = gtk::Button::builder().label(t("Save")).css_classes(["accent-button"]).margin_start(20).margin_end(20).margin_top(8).margin_bottom(12).sensitive(false).build();
    let mut fields: Vec<(&'static str, Rc<dyn Fn() -> String>, gtk::Entry)> = vec![];
    for (key, lbl) in spec_keys() {
        let existing = v.specs.iter().find(|s| s.key == key).cloned().unwrap_or_default();
        let h = ctrl_label(lbl);
        h.set_margin_start(4);
        h.set_margin_top(8);
        col.append(&h);
        let multi = key == "torques" || key == "other";
        let value: Rc<dyn Fn() -> String> = if multi {
            let b = vbox(0);
            b.add_css_class("field");
            b.append(&gtk::Label::builder().label(t("Value")).xalign(0.0).css_classes(["field-label"]).build());
            let tv = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).css_classes(["field-text"]).build();
            tv.set_size_request(-1, 72);
            tv.buffer().set_text(&existing.value);
            let s2 = save.clone();
            forms::release_buffer(&tv);
            crate::ui::widgets::follows_cursor(&tv);
            tv.buffer().connect_changed(move |_| s2.set_sensitive(true));
            b.append(&tv);
            col.append(&b);
            Rc::new(move || forms::text_of(&tv))
        } else {
            let b = vbox(0);
            b.add_css_class("field");
            b.append(&gtk::Label::builder().label(t("Value")).xalign(0.0).css_classes(["field-label"]).build());
            let e = gtk::Entry::builder().text(&existing.value).has_frame(false).max_length(400).css_classes(["field-entry"]).build();
            e.update_property(&[gtk::accessible::Property::Label(t("Value"))]);
            let s2 = save.clone();
            e.connect_changed(move |_| s2.set_sensitive(true));
            b.append(&e);
            col.append(&b);
            Rc::new(move || e.text().to_string())
        };
        let b = vbox(0);
        b.add_css_class("field");
        b.append(&gtk::Label::builder().label(t("Source / notes")).xalign(0.0).css_classes(["field-label"]).build());
        let src = gtk::Entry::builder().text(&existing.source).has_frame(false).max_length(200).placeholder_text(t("Where it came from")).css_classes(["field-entry"]).build();
        crate::ui::hint::fits(&src);
        src.update_property(&[gtk::accessible::Property::Label(t("Source / notes"))]);
        let s2 = save.clone();
        src.connect_changed(move |_| s2.set_sensitive(true));
        b.append(&src);
        col.append(&b);
        fields.push((key, value, src));
    }
    let (w, id) = (win.clone(), vid.to_string());
    save.connect_clicked(move |_| {
        let specs: Vec<SpecField> = fields.iter().map(|(k, v, s)| SpecField { key: k.to_string(), value: v().trim().to_string(), source: s.text().trim().to_string() }).filter(|s| !s.value.is_empty() || !s.source.is_empty()).collect();
        let id = id.clone();
        store::update(move |d| {
            if let Some(v) = d.vehicles.iter_mut().find(|v| v.id == id) {
                v.specs = specs;
            }
        });
        w.pop();
    });
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&BackBar::new(t("Specs sheet")).hb);
    tv.set_content(Some(&scrolled(&col)));
    let foot = adw::Clamp::builder().maximum_size(640).child(&save).build();
    tv.add_bottom_bar(&foot);
    crate::ui::room::only_with(win.widget(), &foot);
    adw::NavigationPage::builder().title(t("Specs sheet")).child(&tv).build()
}
