// SPDX-License-Identifier: GPL-3.0-only
//! The fuel log and adding a fill (FuelScreens.kt), the premix calculator (PremixScreen.kt) and
//! fuel economy for every vehicle (EconomyScreens.kt).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

use crate::data::date::{self, Date};
use crate::data::model::*;
use crate::data::stats::{self, FuelSegment};
use crate::data::units::{parse_int, parse_number, Fmt};
use crate::data::store;
use crate::i18n::{f, plural, t};
use crate::ui::forms::{self, Delete};
use crate::ui::widgets::*;
use crate::ui::window::Window;
use crate::ui::charts;

/// The fuel log: consumption, cost per km, spend per month and year, and every fill.
pub fn page(win: &Window, vid: &str) -> adw::NavigationPage {
    let yearly = Rc::new(Cell::new(false));
    let (w, id, y) = (win.clone(), vid.to_string(), yearly.clone());
    let body = live_column(move |col| build(&w, col, &id, &y));
    let ev = is_ev(vid);
    let mut actions: Vec<gtk::Widget> = vec![];
    if store::data().vehicle(vid).is_some_and(|v| v.engine == EngineType::TwoStrokePremix) {
        let (w, id) = (win.clone(), vid.to_string());
        actions.push(square_button("accessories-calculator-symbolic", t("Premix calculator"), move || w.push(&premix_page(&w, Some(&id)))).upcast());
    }
    let (w, id) = (win.clone(), vid.to_string());
    actions.push(square_button("list-add-symbolic", add_label(ev), move || edit(&w, &id, None)).upcast());
    sub_page(if ev { t("Charging log") } else { t("Fuel log") }, "fuel", &body, actions)
}

/// Electric vehicles log charges in kWh in place of fills.
fn is_ev(vid: &str) -> bool {
    store::data().vehicle(vid).is_some_and(|v| v.is_electric())
}

fn add_label(ev: bool) -> &'static str {
    if ev { t("Add charge") } else { t("Add fuel") }
}

/// The pump, or the charger.
pub fn log_icon(ev: bool) -> &'static str {
    if ev { "ridectrl-charge-symbolic" } else { "ridectrl-fuel-symbolic" }
}

fn build(win: &Window, col: &gtk::Box, vid: &str, yearly: &Rc<Cell<bool>>) {
    let data = store::data();
    let ev = is_ev(vid);
    let fmt = Fmt::current().for_electric(ev);
    let mut entries: Vec<&FuelEntry> = data.fuel.iter().filter(|e| e.vehicle_id == vid).collect();
    entries.sort_by(|a, b| b.date.cmp(&a.date).then(b.odometer.unwrap_or(0.0).total_cmp(&a.odometer.unwrap_or(0.0))));
    if entries.is_empty() {
        let (w, id) = (win.clone(), vid.to_string());
        let (title, text) = if ev {
            (t("No charges yet"), t("Log each charge with the odometer, the kWh and whether the battery was full. Consumption is worked out between two full charges."))
        } else {
            (t("No fills yet"), t("Log each fill with the odometer and whether you filled up. Consumption is worked out between two full tanks."))
        };
        col.append(&message_view(log_icon(ev), title, Some(text), Some((add_label(ev), Box::new(move || edit(&w, &id, None))))));
        return;
    }
    let st = stats::fuel_stats(&data, vid);
    col.append(&stat_row(
        stat_tile(t("Consumption"), &fmt.consumption(st.avg_per100), fmt.economy(st.avg_per100).as_deref()),
        stat_tile(t("Last full-to-full"), &fmt.consumption(st.last_per100), fmt.economy(st.last_per100).as_deref()),
    ));
    if st.segments.len() >= 2
        && let Some((best, worst)) = stats::economy_range(&st.segments) {
            col.append(&stat_row(
                stat_tile(t("Best full-to-full"), &fmt.consumption(Some(best.per100())), Some(&fmt.short_date(Some(&best.to.date)))),
                stat_tile(t("Worst full-to-full"), &fmt.consumption(Some(worst.per100())), Some(&fmt.short_date(Some(&worst.to.date)))),
            ));
        }
    col.append(&stat_row(
        stat_tile(t("Cost per distance"), &fmt.money_per_distance(st.cost_per_km), Some(if ev { t("Charging only") } else { t("Fuel and oil only") })),
        stat_tile(t("Total spent"), &fmt.money(Some(st.total_cost)), Some(&fmt.volume_d(Some(st.total_litres), 1))),
    ));
    if ev {
        let place = |home: bool| stats::charge_place(&entries, home);
        let (home, public) = (place(true), place(false));
        if home.is_some() || public.is_some() {
            let tile = |title: &str, p: Option<stats::ChargePlace>| stat_tile(title, &fmt.money_per_volume(p.and_then(|p| p.per_kwh)), p.map(|p| fmt.volume_d(Some(p.kwh), 1)).as_deref());
            col.append(&stat_row(tile(t("At home"), home), tile(t("Public"), public)));
        }
    }
    if st.segments.is_empty() {
        col.append(&note(if ev { t("Consumption shows after two full charges with the odometer filled in.") } else { t("Consumption shows after two full-tank fills with the odometer filled in.") }));
    }
    if st.segments.len() >= 2 {
        let c = card();
        economy_card(&c, &st.segments, st.avg_per100, &fmt);
        col.append(&c);
    }
    let is_yearly = yearly.get();
    let spend: Vec<(String, f64)> = if is_yearly { st.yearly.clone() } else { st.monthly.iter().rev().take(12).rev().cloned().collect() };
    if !spend.is_empty() {
        let c = vbox(10);
        let head = hbox(8);
        let l = ctrl_label(if is_yearly { t("Spend per year") } else { t("Spend per month") });
        l.set_hexpand(true);
        head.append(&l);
        head.append(&gtk::Label::builder().label(t("Tap to switch")).xalign(1.0).justify(gtk::Justification::Right).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["mono", "dim-label"]).build());
        c.append(&head);
        let fm = fmt.clone();
        let bars = spend.into_iter().map(|(k, v)| (if is_yearly { k } else { k.chars().skip(5).collect() }, v)).collect();
        c.append(&charts::bar_chart(bars, move |v| fm.money_short(v)));
        let y = yearly.clone();
        col.append(&card_button(&c, move || {
            y.set(!y.get());
            crate::events::emit(crate::events::Event::Data);
        }));
    }
    let (g, lb) = list_group(Some(if ev { t("Charges") } else { t("Fills") }), None);
    for e in entries {
        let mut title = vec![fmt.date(Some(&e.date))];
        if !e.station.is_empty() {
            title.push(e.station.clone());
        }
        let mut sub = vec![];
        if let Some(o) = e.odometer {
            sub.push(fmt.distance(Some(o)));
        }
        sub.push(if e.full_tank { t("Full").to_string() } else { t("Partial").to_string() });
        if let Some(r) = e.premix_ratio {
            sub.push(format!("{r}:1"));
        }
        if let Some(home) = e.at_home {
            sub.push(if home { t("At home") } else { t("Public") }.to_string());
        }
        let mut value = vec![fmt.volume(Some(e.litres))];
        if let Some(tt) = e.total {
            value.push(fmt.money(Some(tt)));
        }
        let (w, id, eid) = (win.clone(), vid.to_string(), e.id.clone());
        lb.append(&entry_row(&title.join(" · "), Some(&sub.join(" · ")), Some(&value.join("\n")), None, Some(Box::new(move || edit(&w, &id, Some(&eid))))));
    }
    col.append(&g);
}

/// Consumption over time for one vehicle: one point per full-to-full interval, with the average dashed.
pub fn economy_chart(segments: &[FuelSegment], average: Option<f64>, fmt: &Fmt) -> gtk::DrawingArea {
    let points: Vec<(Date, f64)> = segments.iter().filter_map(|s| Date::parse(&s.to.date).map(|d| (d, fmt.consumption_value(s.per100())))).collect();
    let avg = average.map(|a| fmt.consumption_value(a));
    let (f1, f2) = (fmt.clone(), fmt.clone());
    charts::time_chart(points, avg, avg.map(|a| f("Average {value}", &[("value", &fmt.num(Some(a), 1))])), move |v| f1.num(Some(v), 1), move |d| f2.short_date_of(d))
}

/// The fuel log's chart card: heading with the unit, then the chart.
fn economy_card(c: &gtk::Box, segments: &[FuelSegment], average: Option<f64>, fmt: &Fmt) {
    c.append(&ctrl_label(&f("Consumption ({unit})", &[("unit", &fmt.consumption_unit())])));
    c.append(&economy_chart(segments, average, fmt));
}

/// Add or edit a fill. Type the price per litre or the total and the other is worked out. For
/// premix vehicles the oil to add is shown straight away from the ratio.
pub fn edit(win: &Window, vid: &str, id: Option<&str>) {
    let data = store::data();
    let vehicle = data.vehicle(vid).cloned();
    let ev = vehicle.as_ref().is_some_and(|v| v.is_electric());
    let fmt = Fmt::current().for_electric(ev);
    let old = id.and_then(|i| data.fuel.iter().find(|x| x.id == i)).cloned();
    let premix = vehicle.as_ref().is_some_and(|v| v.engine == EngineType::TwoStrokePremix);
    let o = old.clone().unwrap_or_default();
    let current = stats::current_km(&data, vid);
    let save_cell: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let sc = save_cell.clone();
    let delete = old.as_ref().and_then(|x| {
        let (w, oid) = (win.clone(), x.id.clone());
        Delete::entry(move || {
            store::update(|d| d.fuel.retain(|e| e.id != oid));
            w.pop();
        })
    });
    let (page, form) = forms::form_page(win, if old.is_none() { add_label(ev) } else if ev { t("Edit charge") } else { t("Edit fill") }, move || {
        if let Some(f) = sc.borrow().clone() {
            f();
        }
    }, delete);
    let day = forms::date_field(&form, t("Date"), Date::parse(&o.date).or(Some(date::today())), false);
    let odo = forms::number(&form, t("Odometer"), &fmt.distance_input(o.odometer), Some(fmt.distance_unit()), true, current.map(|c| fmt.distance_input(Some(c))).as_deref());
    form.add(&odo.b);
    let back_note = form.note(&f("Lower than the current odometer ({distance}). That's fine after a gauge swap; otherwise check the number.", &[("distance", &fmt.distance(current))]));
    back_note.add_css_class("warning-text");
    let litres = forms::number(&form, t("Amount"), &fmt.volume_input(old.as_ref().map(|x| x.litres)), Some(fmt.volume_unit()), true, None);
    // Price per user volume unit (per litre with litres).
    let price = forms::number(&form, &f("Price per {unit}", &[("unit", &fmt.volume_unit())]), &o.price_per_litre.map(|p| fmt.plain(p / fmt.litres_to_user(1.0), 3)).unwrap_or_default(), Some(&fmt.currency_symbol()), true, None);
    form.pair(&litres.b, &price.b);
    let total = forms::number(&form, t("Total paid"), &fmt.money_input(o.total), Some(&fmt.currency_symbol()), true, None);
    form.add(&total.b);
    // Which of price/total was typed last; the other one follows.
    let last_typed = Rc::new(RefCell::new(if old.as_ref().is_some_and(|x| x.total.is_some() && x.price_per_litre.is_none()) { "total" } else { "price" }));
    let full = Rc::new(Cell::new(old.as_ref().map(|x| x.full_tank).unwrap_or(true)));
    let fl = full.clone();
    let (full_title, full_sub) = if ev {
        (t("Charged to full"), t("Only full charges count as the end of a consumption measurement"))
    } else {
        (t("Filled up"), t("Only fills to the top count as the end of a consumption measurement"))
    };
    forms::switch(&form, full_title, Some(full_sub), full.get(), move |v| fl.set(v));
    // Kept as it is on a vehicle that isn't electric (any more).
    let at_home = if ev {
        forms::choice(&form, t("Where"), vec![(None, t("Not said").to_string()), (Some(true), t("At home").to_string()), (Some(false), t("Public").to_string())], o.at_home, |_| {})
    } else {
        Rc::new(RefCell::new(o.at_home))
    };
    let station = forms::text(&form, if ev { t("Charger") } else { t("Station") }, &o.station, 60, None);
    form.add(&station.b);
    let ratio = forms::number(&form, t("Premix ratio"), &o.premix_ratio.or(if old.is_none() && premix { vehicle.as_ref().and_then(|v| v.premix_ratio) } else { None }).map(|r| r.to_string()).unwrap_or_default(), Some(":1"), false, None);
    let oil_cost = forms::number(&form, t("Oil cost"), &fmt.money_input(o.oil_cost), Some(&fmt.currency_symbol()), true, None);
    let oil_card = card();
    let oil_value = gtk::Label::builder().xalign(0.0).css_classes(["readout", "accent"]).build();
    if premix || o.premix_ratio.is_some() {
        form.heading(t("Premix calculator"));
        form.pair(&ratio.b, &oil_cost.b);
        oil_card.append(&ctrl_label(t("Oil to add")));
        oil_card.append(&oil_value);
        if let Some(b) = vehicle.as_ref().map(|v| v.oil_brand.clone()).filter(|b| !b.is_empty()) {
            oil_card.append(&gtk::Label::builder().label(b).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["mono", "dim-label"]).build());
        }
        form.add(&oil_card);
    }
    let notes = forms::multiline(&form, t("Notes"), &o.notes, 1000, 2, None);

    // Busy while one of price/total is filled in from the other.
    let filling = Rc::new(Cell::new(false));
    let follow = {
        let (litres, price, total, lt, filling) = (litres.clone(), price.clone(), total.clone(), last_typed.clone(), filling.clone());
        let fmt = fmt.clone();
        move || {
            let vol = parse_number(&litres.text());
            filling.set(true);
            if *lt.borrow() == "price" {
                if let (Some(p), Some(v)) = (parse_number(&price.text()), vol) {
                    total.e.set_text(&fmt.plain(p * v, 2));
                }
            } else if let (Some(tt), Some(v)) = (parse_number(&total.text()), vol)
                && v > 0.0 {
                    price.e.set_text(&fmt.plain(tt / v, 3));
                }
            filling.set(false);
        }
    };
    let follow = Rc::new(follow);
    {
        let (lt, fo, fi) = (last_typed.clone(), follow.clone(), filling.clone());
        price.e.connect_changed(move |_| {
            if !fi.get() {
                *lt.borrow_mut() = "price";
                fo();
            }
        });
        let (lt, fo, fi) = (last_typed.clone(), follow.clone(), filling.clone());
        total.e.connect_changed(move |_| {
            if !fi.get() {
                *lt.borrow_mut() = "total";
                fo();
            }
        });
        let fo = follow.clone();
        litres.e.connect_changed(move |_| fo());
    }
    follow();
    {
        let (odo, litres, ratio, oil_card, oil_value, back_note) = (odo.clone(), litres.clone(), ratio.clone(), oil_card.clone(), oil_value.clone(), back_note.clone());
        let fmt = fmt.clone();
        let is_new = old.is_none();
        form.set_check(move || {
            let l = parse_number(&litres.text()).map(|v| fmt.user_to_litres(v));
            let odo_km = parse_number(&odo.text()).map(|v| fmt.user_to_km(v));
            back_note.set_visible(is_new && odo_km.zip(current).is_some_and(|(a, c)| a < c));
            let r = parse_int(&ratio.text()).filter(|r| (10..=200).contains(r));
            oil_card.set_visible(l.is_some() && r.is_some());
            if let (Some(l), Some(r)) = (l, r) {
                oil_value.set_label(&f("{amount} ml", &[("amount", &fmt.num(Some(stats::oil_for(l, r as f64)), 0))]));
            }
            l.is_some_and(|x| x > 0.0) && (odo.text().trim().is_empty() || odo_km.is_some())
        });
    }
    let w = win.clone();
    let vid = vid.to_string();
    save_cell.replace(Some(Rc::new(move || {
        let fmt = Fmt::current().for_electric(ev);
        let vol_user = parse_number(&litres.text()).unwrap_or(0.0);
        let l = fmt.user_to_litres(vol_user);
        let r = parse_int(&ratio.text()).filter(|r| (10..=200).contains(r));
        let entry = FuelEntry {
            id: old.as_ref().map(|x| x.id.clone()).unwrap_or_else(new_id),
            vehicle_id: vid.clone(),
            date: day.get().unwrap_or_else(date::today).iso(),
            odometer: parse_number(&odo.text()).map(|v| fmt.user_to_km(v)),
            litres: l,
            // Stored per litre whatever unit was typed.
            price_per_litre: parse_number(&price.text()).map(|p| p * fmt.litres_to_user(1.0)),
            total: parse_number(&total.text()),
            station: station.text().trim().to_string(),
            full_tank: full.get(),
            premix_ratio: r,
            oil_ml: r.map(|r| stats::oil_for(l, r as f64)),
            oil_cost: parse_number(&oil_cost.text()),
            notes: forms::text_of(&notes).trim().to_string(),
            at_home: *at_home.borrow(),
        };
        let is_new = old.is_none();
        store::update(move |d| {
            if is_new {
                d.fuel.push(entry);
            } else if let Some(x) = d.fuel.iter_mut().find(|x| x.id == entry.id) {
                *x = entry;
            }
        });
        w.pop();
    })));
    win.push(&page);
}

const PRESETS: [i32; 4] = [25, 32, 40, 50];

/// The premix calculator, made for the pump: big numbers and big targets. Fuel to oil, or
/// (reverse) how much fuel the oil you have is good for. It starts from the vehicle's own ratio.
pub fn premix_page(_win: &Window, vid: Option<&str>) -> adw::NavigationPage {
    let data = store::data();
    let fmt = Fmt::current();
    let premix_vehicles: Vec<Vehicle> = data.vehicles.iter().filter(|v| v.engine == EngineType::TwoStrokePremix).cloned().collect();
    let vehicle_id: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(vid.map(|s| s.to_string()).or_else(|| premix_vehicles.first().map(|v| v.id.clone()))));
    let cur = |id: &Option<String>| id.as_ref().and_then(|i| store::data().vehicle(i).cloned());
    let v0 = cur(&vehicle_id.borrow());
    let reverse = Rc::new(Cell::new(false));
    let col = column();
    col.set_spacing(14);

    // One line; two when the text is large.
    let presets = adw::WrapBox::builder().child_spacing(8).line_spacing(8).justify(adw::JustifyMode::Fill).justify_last_line(true).build();
    let ratio = gtk::Entry::builder().text((v0.as_ref().and_then(|v| v.premix_ratio).unwrap_or(40)).to_string()).input_purpose(gtk::InputPurpose::Digits).max_length(3).xalign(1.0).css_classes(["big-field"]).build();
    let amount = gtk::Entry::builder().input_purpose(gtk::InputPurpose::Number).max_length(8).xalign(1.0).css_classes(["big-field"]).build();
    let oil_brand = gtk::Entry::builder().text(v0.as_ref().map(|v| v.oil_brand.clone()).unwrap_or_default()).max_length(40).has_frame(false).css_classes(["field-entry"]).build();
    let result = gtk::Label::builder().xalign(0.0).css_classes(["premix-result"]).ellipsize(gtk::pango::EllipsizeMode::End).build();
    let result_brand = gtk::Label::builder().xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["title-4"]).build();
    let input_label = ctrl_label(t("Fuel to mix"));
    let amount_label = gtk::Label::builder().xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["field-label"]).build();
    let amount_unit = gtk::Label::builder().css_classes(["title-3", "dim-label"]).build();
    let save_btn = gtk::Button::builder().css_classes(["outline-button"]).build();
    let hero_label = gtk::Label::builder().xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).hexpand(true).css_classes(["mono-strong"]).build();
    let hero_meta = gtk::Label::builder().css_classes(["mono-strong"]).build();
    let mut preset_buttons = vec![];
    for p in PRESETS {
        let b = gtk::Button::builder().label(format!("{p}:1")).css_classes(["preset"]).build();
        let r = ratio.clone();
        b.connect_clicked(move |_| r.set_text(&p.to_string()));
        presets.append(&b);
        preset_buttons.push((p, b));
    }
    let update = {
        let (ratio, amount, oil_brand, result, result_brand, reverse, vehicle_id, save_btn, hero_label, hero_meta, input_label, amount_label, amount_unit) =
            (ratio.clone(), amount.clone(), oil_brand.clone(), result.clone(), result_brand.clone(), reverse.clone(), vehicle_id.clone(), save_btn.clone(), hero_label.clone(), hero_meta.clone(), input_label.clone(), amount_label.clone(), amount_unit.clone());
        let fmt = fmt.clone();
        move || {
            let r = parse_int(&ratio.text()).filter(|r| (10..=200).contains(r));
            let a = parse_number(&amount.text());
            let rev = reverse.get();
            for (p, b) in &preset_buttons {
                if r == Some(*p) {
                    b.add_css_class("on");
                } else {
                    b.remove_css_class("on");
                }
            }
            let value = match (a, r) {
                (Some(a), Some(r)) => {
                    if !rev {
                        fmt.num(Some(stats::oil_for(fmt.user_to_litres(a), r as f64)), 0)
                    } else {
                        fmt.num(Some(fmt.litres_to_user(stats::fuel_for(a, r as f64))), 2)
                    }
                }
                _ => "–".to_string(),
            };
            result.set_label(&if rev { format!("{value} {}", fmt.volume_unit()) } else { f("{amount} ml", &[("amount", &value)]) });
            let brand = oil_brand.text().to_string();
            result_brand.set_label(&brand);
            result_brand.set_visible(!brand.trim().is_empty() && !rev);
            hero_label.set_label(&(if rev { t("Mix with this much fuel") } else { t("Oil to add") }).to_uppercase());
            hero_meta.set_label(&r.map(|r| format!("{r}:1")).unwrap_or_default());
            input_label.set_label(&(if rev { t("Oil you have") } else { t("Fuel to mix") }).to_uppercase());
            amount.update_property(&[gtk::accessible::Property::Label(if rev { t("Oil you have") } else { t("Fuel to mix") })]);
            amount_label.set_label(&if rev { t("Oil (ml)").to_string() } else { f("Fuel ({unit})", &[("unit", &fmt.volume_unit())]) });
            amount_unit.set_label(if rev { "ml" } else { fmt.volume_unit() });
            let v = vehicle_id.borrow().as_ref().and_then(|i| store::data().vehicle(i).cloned());
            match v {
                Some(v) => {
                    let changed = r != v.premix_ratio || brand.trim() != v.oil_brand;
                    save_btn.set_visible(changed);
                    save_btn.set_label(&f("Save as {vehicle}'s ratio and oil", &[("vehicle", &v.name)]));
                    if let Some(l) = save_btn.child().and_downcast::<gtk::Label>() {
                        l.set_wrap(true);
                        l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                        l.set_justify(gtk::Justification::Center);
                    }
                }
                None => save_btn.set_visible(false),
            }
        }
    };
    let update = Rc::new(update);
    if premix_vehicles.len() > 1 || (v0.is_none() && !premix_vehicles.is_empty()) {
        let options: Vec<(Option<String>, String)> = premix_vehicles.iter().map(|v| (Some(v.id.clone()), v.name.clone())).collect();
        let name = |id: &Option<String>| options.iter().find(|(x, _)| x == id).map(|(_, n)| n.clone()).unwrap_or_default();
        let (b, vl, outer) = forms::picker(t("Vehicle"), &name(&vehicle_id.borrow()), Some("pan-down-symbolic"));
        let (vi, r, ob, up) = (vehicle_id.clone(), ratio.clone(), oil_brand.clone(), update.clone());
        b.connect_clicked(move |b| {
            let (vi, r, ob, up, vl, opts) = (vi.clone(), r.clone(), ob.clone(), up.clone(), vl.clone(), options.clone());
            let cur = vi.borrow().clone();
            choice_sheet(b, t("Vehicle"), options.clone(), Some(cur), move |picked| {
                vl.set_label(&opts.iter().find(|(x, _)| *x == picked).map(|(_, n)| n.clone()).unwrap_or_default());
                if let Some(v) = picked.as_ref().and_then(|i| store::data().vehicle(i).cloned()) {
                    r.set_text(&v.premix_ratio.unwrap_or(40).to_string());
                    ob.set_text(&v.oil_brand);
                }
                vi.replace(picked);
                up();
            });
        });
        col.append(&outer);
    }
    let l = ctrl_label(t("Ratio"));
    l.set_margin_start(4);
    col.append(&l);
    col.append(&presets);
    let rb = vbox(0);
    rb.add_css_class("field");
    rb.append(&gtk::Label::builder().label(t("Ratio")).xalign(0.0).css_classes(["field-label"]).build());
    let rr = hbox(6);
    ratio.set_hexpand(true);
    rr.append(&ratio);
    rr.append(&gtk::Label::builder().label(":1").css_classes(["title-3", "dim-label"]).build());
    rb.append(&rr);
    col.append(&rb);
    let head = hbox(8);
    input_label.set_hexpand(true);
    input_label.set_valign(gtk::Align::Center);
    input_label.set_margin_start(4);
    head.append(&input_label);
    let rev_btn = gtk::Button::builder().child(&adw::ButtonContent::builder().icon_name("ridectrl-swap-symbolic").label(t("Reverse")).build()).css_classes(["outline-button"]).build();
    head.append(&rev_btn);
    col.append(&head);
    let ab = vbox(0);
    ab.add_css_class("field");
    ab.append(&amount_label);
    let ar = hbox(6);
    amount.set_hexpand(true);
    ar.append(&amount);
    ar.append(&amount_unit);
    ab.append(&ar);
    col.append(&ab);
    let hero_inner = vbox(4);
    hero_inner.append(&result);
    hero_inner.append(&result_brand);
    let hero = vbox(12);
    hero.add_css_class("hero-card");
    let top = hbox(8);
    top.append(&hero_label);
    top.append(&hero_meta);
    hero.append(&top);
    hero.append(&hero_inner);
    col.append(&hero);
    let ob_box = vbox(0);
    ob_box.add_css_class("field");
    ob_box.append(&gtk::Label::builder().label(t("2-stroke oil")).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["field-label"]).build());
    ob_box.append(&oil_brand);
    for (e, name) in [(&ratio, t("Ratio")), (&oil_brand, t("2-stroke oil"))] {
        e.update_property(&[gtk::accessible::Property::Label(name)]);
    }
    col.append(&ob_box);
    col.append(&save_btn);
    col.append(&note(t("Use the ratio your oil and engine call for. RideCtrl only does the arithmetic: ml of oil = litres × 1000 ÷ ratio.")));
    {
        let (vi, r, ob, up) = (vehicle_id.clone(), ratio.clone(), oil_brand.clone(), update.clone());
        save_btn.connect_clicked(move |_| {
            let Some(id) = vi.borrow().clone() else { return };
            let ratio = parse_int(&r.text()).filter(|x| (10..=200).contains(x));
            let brand = ob.text().trim().to_string();
            store::update(move |d| {
                if let Some(v) = d.vehicles.iter_mut().find(|v| v.id == id) {
                    v.premix_ratio = ratio;
                    v.oil_brand = brand;
                }
            });
            up();
        });
    }
    {
        let (rv, a, up) = (reverse.clone(), amount.clone(), update.clone());
        rev_btn.connect_clicked(move |_| {
            rv.set(!rv.get());
            a.set_text("");
            up();
        });
    }
    // Only digits (and a comma or period for the amount).
    let filter = |e: &gtk::Entry, decimals: bool, up: Rc<dyn Fn()>| {
        let busy = Rc::new(Cell::new(false));
        e.connect_changed(move |e| {
            if busy.get() {
                return;
            }
            let s = e.text().to_string();
            let ok: String = s.chars().filter(|c| c.is_ascii_digit() || (decimals && matches!(c, ',' | '.'))).collect();
            if ok != s {
                busy.set(true);
                e.set_text(&ok);
                e.set_position(-1);
                busy.set(false);
            }
            up();
        });
    };
    filter(&ratio, false, update.clone());
    filter(&amount, true, update.clone());
    let up = update.clone();
    oil_brand.connect_changed(move |_| up());
    update();
    sub_page(t("Premix calculator"), "premix", &scrolled(&col), vec![])
}

/// Fuel economy for every vehicle: the averages side by side, then each vehicle's consumption over
/// time with its average. Only full-to-full intervals count. Tapping a vehicle opens its fuel log.
pub fn economy_page(win: &Window) -> adw::NavigationPage {
    let w = win.clone();
    let body = live_column(move |col| {
        let data = store::data();
        let fmt = Fmt::current();
        let mut vehicles: Vec<&Vehicle> = data.vehicles.iter().collect();
        vehicles.sort_by_key(|v| v.created);
        let rows: Vec<(&Vehicle, Vec<FuelSegment>, Option<f64>)> = vehicles
            .into_iter()
            .map(|v| {
                let segs = stats::fuel_segments(&stats::vehicle_fuel(&data, &v.id));
                let avg = stats::average_per100(&segs);
                (v, segs, avg)
            })
            .filter(|r| !r.1.is_empty())
            .collect();
        if rows.is_empty() {
            col.append(&message_view("ridectrl-fuel-symbolic", t("No fuel economy yet"), Some(t("Log at least two full tanks with the odometer for a vehicle to see its consumption here.")), None));
            return;
        }
        let ev_fmt = fmt.for_electric(true);
        let mut units = vec![];
        for (fm, ev) in [(&fmt, false), (&ev_fmt, true)] {
            if rows.iter().any(|r| r.0.is_electric() == ev) {
                units.push(fm.consumption_unit());
            }
        }
        col.append(&note(&f("Measured from full tank to full tank only, in {unit}. The dashed line is the average over all the distance.", &[("unit", &units.join(" / "))])));
        // Litres and kilowatt-hours can't share an axis: one comparison each.
        for (fmt, ev) in [(&fmt, false), (&ev_fmt, true)] {
            let group: Vec<_> = rows.iter().filter(|r| r.0.is_electric() == ev).collect();
            if group.len() < 2 {
                continue;
            }
            let c = card();
            c.append(&ctrl_label(&f("Average per vehicle ({unit})", &[("unit", &fmt.consumption_unit())])));
            let fm = fmt.clone();
            c.append(&charts::bar_chart(group.iter().map(|(v, _, a)| (v.name.clone(), a.map(|x| fmt.consumption_value(x)).unwrap_or(0.0))).collect(), move |v| fm.num(Some(v), 1)));
            col.append(&c);
        }
        for (v, segs, avg) in rows {
            let fmt = if v.is_electric() { &ev_fmt } else { &fmt };
            let c = vbox(12);
            let top = hbox(8);
            let left = vbox(2);
            left.set_hexpand(true);
            left.append(&gtk::Label::builder().label(&v.name).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["heading"]).build());
            let km: f64 = segs.iter().map(|s| s.km).sum();
            left.append(&gtk::Label::builder().label(format!("{} · {}", plural(segs.len() as i64, "{n} full-tank interval", "{n} full-tank intervals", &[]), fmt.distance(Some(km)))).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["mono", "dim-label"]).build());
            top.append(&left);
            let right = vbox(2);
            let word = ctrl_label(t("Average"));
            wrap_when_large(&word);
            right.append(&word);
            right.append(&gtk::Label::builder().label(fmt.consumption(avg)).xalign(0.0).css_classes(["mono-strong", "accent"]).build());
            top.append(&right);
            stack_when_large(&top);
            c.append(&top);
            if segs.len() >= 2 {
                c.append(&economy_chart(&segs, avg, fmt));
            }
            let (w2, id) = (w.clone(), v.id.clone());
            col.append(&card_button(&c, move || w2.push(&page(&w2, &id))));
        }
    });
    sub_page(t("Fuel economy"), "economy", &body, vec![])
}
