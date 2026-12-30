// SPDX-License-Identifier: GPL-3.0-only
//! The Garage tab (GarageScreen.kt), a vehicle's dashboard (VehicleScreen.kt) and adding or
//! editing a vehicle (VehicleEditScreen.kt).

use std::rc::Rc;

use adw::prelude::*;

use crate::data::date;
use crate::data::model::*;
use crate::data::stats::{self, CostCategory, DueState};
use crate::data::units::{parse_int, parse_number, Fmt};
use crate::data::{settings, store};
use crate::i18n::{f, plural, t};
use crate::ui::forms::{self, Delete};
use crate::ui::widgets::*;
use crate::ui::window::Window;
use crate::ui::{charts, labels, photos};

/// The Garage tab: every vehicle, each opening its own dashboard. The main vehicle is the hero.
pub fn view(win: &Window, trailing: &gtk::Box) -> gtk::Widget {
    let (w, tr) = (win.clone(), trailing.clone());
    live_column(move |col| build(&w, col, &tr)).upcast()
}

fn build(win: &Window, col: &gtk::Box, trailing: &gtk::Box) {
    let data = store::data();
    let s = settings::load();
    let fmt = Fmt::new(s.clone());
    clear(trailing);
    if !data.fuel.is_empty() {
        let w = win.clone();
        trailing.append(&square_button("ridectrl-chart-symbolic", t("Fuel economy"), move || w.push(&crate::ui::fuel::economy_page(&w))));
    }
    let w = win.clone();
    trailing.append(&square_button("list-add-symbolic", t("Add vehicle"), move || vehicle_edit(&w, None)));
    let mut vehicles: Vec<&Vehicle> = data.vehicles.iter().collect();
    vehicles.sort_by(|a, b| (Some(&b.id) == s.main_vehicle_id.as_ref()).cmp(&(Some(&a.id) == s.main_vehicle_id.as_ref())).then(a.created.cmp(&b.created)));
    if vehicles.is_empty() {
        col.append(&crate::ui::home::tab_title(t("Garage"), None));
        let w = win.clone();
        col.append(&message_view("ridectrl-scooter-symbolic", t("Your garage is empty"), Some(t("Add your scooter, motorbike or car to start logging fuel, services, parts, mods and temperatures. Everything stays on this phone.")), Some((t("Add vehicle"), Box::new(move || vehicle_edit(&w, None))))));
        return;
    }
    col.append(&crate::ui::home::tab_title(t("Garage"), Some(&plural(vehicles.len() as i64, "{n} vehicle", "{n} vehicles", &[]))));
    let today = date::today();
    let first = vehicles[0];
    // Pulse: the km left until the next service as one glowing ring, lit for the part of the
    // interval already ridden. Without a km interval: the odometer, with the ring full.
    let due = stats::due_list(&data, &first.id, s.warn_days, s.warn_km, today).into_iter().find(|d| d.state != DueState::Unknown);
    let first_km = stats::current_km(&data, &first.id);
    let km_left = due.as_ref().and_then(|d| d.km_left);
    let span = due.as_ref().and_then(|d| match (d.next_km, d.last_km) {
        (Some(n), Some(l)) => Some(n - l),
        _ => None,
    });
    let used = match (span, km_left) {
        (Some(sp), Some(k)) if sp > 0.0 => Some(((sp - k) / sp).clamp(0.0, 1.0)),
        _ => None,
    };
    let shown = fmt.distance(km_left.or(first_km));
    let (value, unit) = match shown.rsplit_once(' ') {
        Some((v, u)) => (v.to_string(), Some(format!(" {u}"))),
        None => (shown.clone(), None),
    };
    let label_text = match (&due, km_left) {
        (Some(d), Some(_)) => f("Until {item}", &[("item", &d.item.name)]),
        _ => t("Odometer").to_string(),
    };
    let hero = vbox(10);
    hero.add_css_class("ring-hero");
    hero.append(&charts::ring(used.unwrap_or(1.0), value, unit, label_text));
    let line = match (used, &due) {
        (Some(u), _) => f("{percent}% of the interval used", &[("percent", &((u * 100.0) as i32))]),
        (None, None) => t("No maintenance due yet").to_string(),
        (None, Some(d)) => f("Next up: {item}", &[("item", &d.item.name)]),
    };
    hero.append(&gtk::Label::builder().label(&line).justify(gtk::Justification::Center).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(3).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["hero-line"]).build());
    let sub: Vec<&str> = [Some(first.name.as_str()), Some(first.plate.as_str()).filter(|p| !p.is_empty())].into_iter().flatten().collect();
    hero.append(&gtk::Label::builder().label(sub.join(", ")).justify(gtk::Justification::Center).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(3).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["dim-label"]).build());
    let (w, id) = (win.clone(), first.id.clone());
    let hb = gtk::Button::builder().child(&hero).css_classes(["flat", "ring-button"]).build();
    hb.connect_clicked(move |_| w.push(&vehicle_page(&w, &id)));
    col.append(&hb);
    if vehicles.len() > 1 {
        let l = gtk::Label::builder().label(t("Other vehicles")).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["section-title"]).margin_top(10).margin_start(4).build();
        col.append(&l);
        for v in &vehicles[1..] {
            let worst = stats::due_list(&data, &v.id, s.warn_days, s.warn_km, today).first().map(|d| d.state).unwrap_or(DueState::Unknown);
            let km = stats::current_km(&data, &v.id);
            let r = hbox(14);
            match &v.photo {
                Some(p) => r.append(&photos::thumb(p, 52, None)),
                None => r.append(&icon("ridectrl-scooter-symbolic", 28, &["dim-label"])),
            }
            let c = vbox(2);
            c.set_hexpand(true);
            c.set_valign(gtk::Align::Center);
            c.append(&gtk::Label::builder().label(&v.name).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["heading"]).build());
            c.append(&gtk::Label::builder().label(fmt.distance(km)).xalign(0.0).css_classes(["mono", "dim-label"]).build());
            r.append(&c);
            if matches!(worst, DueState::Soon | DueState::Overdue) {
                r.append(&due_tag(worst));
            }
            let (w, id) = (win.clone(), v.id.clone());
            col.append(&card_button(&r, move || w.push(&vehicle_page(&w, &id))));
        }
    }
}

fn quick_add(icon_name: &str, text: &str, on: impl Fn() + 'static) -> gtk::Button {
    let b = vbox(6);
    let tile = gtk::Box::builder().css_classes(["quick-tile"]).halign(gtk::Align::Center).build();
    let i = icon(icon_name, 24, &[]);
    i.set_hexpand(true);
    tile.append(&i);
    b.append(&tile);
    b.append(&gtk::Label::builder().label(text).css_classes(["mono", "dim-label"]).build());
    let btn = gtk::Button::builder().child(&b).css_classes(["flat", "quick-add"]).build();
    btn.set_size_request(76, -1);
    btn.connect_clicked(move |_| on());
    btn
}

/// A vehicle's dashboard: odometer, what's due next, the key numbers, quick-add buttons and every log.
pub fn vehicle_page(win: &Window, id: &str) -> adw::NavigationPage {
    let name = store::data().vehicle(id).map(|v| v.name.clone()).unwrap_or_else(|| t("Vehicle").to_string());
    let title = BackBar::new(&name);
    let show_vin = Rc::new(std::cell::Cell::new(false));
    let (w, vid, tl, sv) = (win.clone(), id.to_string(), title.clone(), show_vin.clone());
    let body = live_column(move |col| dashboard(&w, col, &vid, &tl, &sv));
    let tv = adw::ToolbarView::new();
    let (w, vid) = (win.clone(), id.to_string());
    title.pack_end(&square_button("document-edit-symbolic", t("Edit vehicle"), move || vehicle_edit(&w, Some(&vid))));
    tv.add_top_bar(&title.hb);
    tv.set_content(Some(&body));
    adw::NavigationPage::builder().title(name).child(&tv).build()
}

fn dashboard(win: &Window, col: &gtk::Box, id: &str, title: &BackBar, show_vin: &Rc<std::cell::Cell<bool>>) {
    let data = store::data();
    let s = settings::load();
    let fmt = Fmt::new(s.clone());
    let Some(v) = data.vehicle(id).cloned() else {
        title.set_title(t("Vehicle"));
        col.append(&message_view("ridectrl-speed-symbolic", t("This vehicle was deleted."), None, None));
        return;
    };
    title.set_title(&v.name);
    let today = date::today();
    let due = stats::due_list(&data, id, s.warn_days, s.warn_km, today);
    let fuel = stats::fuel_stats(&data, id);
    let lines = stats::cost_lines(&data, id);
    let running: f64 = lines.iter().filter(|c| c.category != CostCategory::Purchase).map(|c| c.amount).sum();
    let per_km = stats::running_cost_per_km(&data, id);
    let last_temp = data.temps.iter().filter(|x| x.vehicle_id == id).max_by_key(|x| x.time);
    let last_check = data.checks.iter().filter(|x| x.vehicle_id == id).max_by_key(|x| x.time);
    let docs_due = data.docs.iter().filter(|d| d.vehicle_id == id && matches!(stats::doc_state(d, today), DueState::Soon | DueState::Overdue)).count();
    let km = stats::current_km(&data, id);

    // The hero card: the odometer, opening Odometer and trips.
    let ident: Vec<String> = [Some(v.make.clone()).filter(|x| !x.is_empty()), Some(v.model.clone()).filter(|x| !x.is_empty()), v.year.map(|y| y.to_string())].into_iter().flatten().collect();
    let hero_label = if ident.is_empty() { labels::engine(v.engine).to_string() } else { ident.join(" ") };
    let inner = hbox(12);
    let left = vbox(2);
    left.set_hexpand(true);
    left.append(&ctrl_label(t("Odometer")));
    left.append(&readout(&fmt.distance(km)));
    // Easter eggs: a trophy past 10,000 km and a badge for anything two-stroke.
    let mut badges = vec![];
    if km.unwrap_or(0.0) >= 10_000.0 {
        badges.push(t("🏆 10,000 km club"));
    }
    if v.engine.is_two_stroke() {
        badges.push(t("💨 Two-stroke hero"));
    }
    if !badges.is_empty() {
        left.append(&gtk::Label::builder().label(badges.join("  ·  ")).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["accent", "caption-heading"]).build());
    }
    inner.append(&left);
    let hero = hero_card(&hero_label, Some(&v.plate).filter(|p| !p.is_empty()).map(|x| x.as_str()), &inner);
    let (w, vid) = (win.clone(), id.to_string());
    let hero_btn = gtk::Button::builder().child(&hero).css_classes(["flat", "hero-button"]).hexpand(true).build();
    hero_btn.connect_clicked(move |_| w.push(&crate::ui::logs::odometer_page(&w, &vid)));
    let top = hbox(12);
    top.append(&hero_btn);
    if let Some(p) = &v.photo {
        let (w, pn) = (win.clone(), p.clone());
        top.append(&photos::thumb(p, 92, Some(Box::new(move || photos::viewer(&w, &pn, None)))));
    }
    col.append(&top);

    // Quick add.
    let qa = hbox(8);
    let add = |icon_name: &str, text: &str, f: Rc<dyn Fn()>| quick_add(icon_name, text, move || f());
    let (w, vid) = (win.clone(), id.to_string());
    let ev = v.is_electric();
    let fuel_fmt = fmt.for_electric(ev);
    let fuel_icon = crate::ui::fuel::log_icon(ev);
    qa.append(&add(fuel_icon, if ev { t("Charge") } else { t("Fuel") }, Rc::new(move || crate::ui::fuel::edit(&w, &vid, None))));
    let (w, vid) = (win.clone(), id.to_string());
    qa.append(&add("ridectrl-speed-symbolic", t("Odometer"), Rc::new(move || crate::ui::logs::odometer_edit(&w, &vid, None))));
    let (w, vid) = (win.clone(), id.to_string());
    qa.append(&add("ridectrl-wrench-symbolic", t("Service"), Rc::new(move || crate::ui::maintenance::service_edit(&w, &vid, None, None))));
    let (w, vid) = (win.clone(), id.to_string());
    qa.append(&add("ridectrl-thermo-symbolic", t("Temp"), Rc::new(move || crate::ui::logs::temp_edit(&w, &vid, None))));
    let (w, vid) = (win.clone(), id.to_string());
    qa.append(&add("ridectrl-notes-symbolic", t("Note"), Rc::new(move || crate::ui::logs::note_edit(&w, &vid, None))));
    let qs = gtk::ScrolledWindow::builder().vscrollbar_policy(gtk::PolicyType::Never).child(&qa).build();
    col.append(&qs);

    // Next maintenance.
    let upcoming: Vec<&stats::Due> = due.iter().filter(|d| d.state != DueState::Unknown).take(3).collect();
    let mc = vbox(8);
    mc.append(&ctrl_label(t("Next maintenance")));
    if upcoming.is_empty() {
        mc.append(&label(if due.is_empty() { t("No service items yet. Open Maintenance to add your own or start from the scooter list.") } else { t("Give your service items an interval (km or time) and RideCtrl tracks when they're due.") }, &["dim-label"]));
    }
    for d in upcoming {
        let r = hbox(8);
        let c = vbox(0);
        c.set_hexpand(true);
        c.append(&gtk::Label::builder().label(&d.item.name).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).build());
        c.append(&gtk::Label::builder().label(due_line(&fmt, d)).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["mono", "dim-label"]).build());
        r.append(&c);
        r.append(&due_tag(d.state));
        mc.append(&r);
    }
    let (w, vid) = (win.clone(), id.to_string());
    col.append(&card_button(&mc, move || w.push(&crate::ui::maintenance::page(&w, &vid))));

    col.append(&stat_row(
        stat_tile(t("Consumption"), &fuel_fmt.consumption(fuel.avg_per100), fuel_fmt.economy(fuel.avg_per100).as_deref()),
        stat_tile(t("Cost per distance"), &fmt.money_per_distance(per_km), None),
    ));
    col.append(&stat_row(
        stat_tile(t("Running cost"), &fmt.money(Some(running)), Some(t("Everything but the purchase"))),
        stat_tile(t("Last temp"), &fmt.temp(last_temp.map(|x| x.temp_c)), last_temp.map(|x| fmt.date_time(x.time)).as_deref()),
    ));

    let (g, lb) = list_group(Some(t("Logs")), None);
    let nav = |lb: &gtk::ListBox, title: &str, sub: Option<String>, icon_name: &str, f: Box<dyn Fn()>| {
        lb.append(&nav_row(title, sub.as_deref(), Some(icon_name), f));
    };
    let (w, vid) = (win.clone(), id.to_string());
    nav(&lb, if ev { t("Charging log") } else { t("Fuel log") }, fuel.last_per100.map(|p| f("Last: {consumption}", &[("consumption", &fuel_fmt.consumption(Some(p)))])), fuel_icon, Box::new(move || w.push(&crate::ui::fuel::page(&w, &vid))));
    let overdue = due.iter().filter(|d| d.state == DueState::Overdue).count();
    let soon = due.iter().filter(|d| d.state == DueState::Soon).count();
    let msub = if overdue > 0 { Some(f("{count} overdue", &[("count", &overdue)])) } else if soon > 0 { Some(f("{count} due soon", &[("count", &soon)])) } else { None };
    let (w, vid) = (win.clone(), id.to_string());
    nav(&lb, t("Maintenance"), msub, "ridectrl-wrench-symbolic", Box::new(move || w.push(&crate::ui::maintenance::page(&w, &vid))));
    let (w, vid) = (win.clone(), id.to_string());
    nav(&lb, t("Mods"), None, "ridectrl-tune-symbolic", Box::new(move || w.push(&crate::ui::parts::mods_page(&w, &vid))));
    let (w, vid) = (win.clone(), id.to_string());
    nav(&lb, t("Temperature log"), None, "ridectrl-thermo-symbolic", Box::new(move || w.push(&crate::ui::logs::temps_page(&w, &vid))));
    if v.engine != EngineType::Electric {
        let (w, vid) = (win.clone(), id.to_string());
        nav(&lb, t("Jetting"), Some(t("Jets, needle, weather and plug colour").into()), "applications-science-symbolic", Box::new(move || w.push(&crate::ui::ridelogs::jetting_page(&w, &vid))));
    }
    let (w, vid) = (win.clone(), id.to_string());
    nav(&lb, t("Tyres"), None, "ridectrl-tyre-symbolic", Box::new(move || w.push(&crate::ui::ridelogs::tyres_page(&w, &vid))));
    let (w, vid) = (win.clone(), id.to_string());
    nav(&lb, t("Pre-ride checklist"), last_check.map(|c| f("Last check {date}", &[("date", &fmt.date_time(c.time))])), "view-list-bullet-symbolic", Box::new(move || w.push(&crate::ui::ridelogs::checklist_page(&w, &vid))));
    let (w, vid) = (win.clone(), id.to_string());
    nav(&lb, t("Odometer and trips"), None, "ridectrl-speed-symbolic", Box::new(move || w.push(&crate::ui::logs::odometer_page(&w, &vid))));
    let (w, vid) = (win.clone(), id.to_string());
    nav(&lb, t("Documents"), (docs_due > 0).then(|| f("{count} expiring or expired", &[("count", &docs_due)])), "x-office-document-symbolic", Box::new(move || w.push(&crate::ui::logs::docs_page(&w, &vid))));
    let (w, vid) = (win.clone(), id.to_string());
    nav(&lb, t("Notes"), None, "ridectrl-notes-symbolic", Box::new(move || w.push(&crate::ui::logs::notes_page(&w, &vid))));
    col.append(&g);

    let (g, lb) = list_group(Some(t("Vehicle")), None);
    let (w, vid) = (win.clone(), id.to_string());
    nav(&lb, t("Specs sheet"), Some(t("Your own values, with where they came from").into()), "view-list-symbolic", Box::new(move || w.push(&crate::ui::parts::specs_page(&w, &vid))));
    let (w, vid) = (win.clone(), id.to_string());
    nav(&lb, t("Costs"), Some(fmt.money(Some(lines.iter().map(|c| c.amount).sum()))), "ridectrl-money-symbolic", Box::new(move || w.push(&crate::ui::logs::costs_page(&w, &vid))));
    let w = win.clone();
    nav(&lb, t("Parts inventory"), None, "package-x-generic-symbolic", Box::new(move || w.push(&crate::ui::parts::parts_page(&w))));
    if v.engine == EngineType::TwoStrokePremix {
        let sub = v.premix_ratio.map(|r| if v.oil_brand.is_empty() { format!("{r}:1") } else { format!("{r}:1 · {}", v.oil_brand) });
        let (w, vid) = (win.clone(), id.to_string());
        nav(&lb, t("Premix calculator"), sub, "accessories-calculator-symbolic", Box::new(move || w.push(&crate::ui::fuel::premix_page(&w, Some(&vid)))));
    }
    if !v.vin.is_empty() {
        let shown = if show_vin.get() { v.vin.clone() } else { t("Hidden · tap to show").to_string() };
        let sv = show_vin.clone();
        let vin = v.vin.clone();
        let r = action_row(t("VIN / frame number"), Some(&shown), Some("view-reveal-symbolic"), || {});
        let r2 = r.clone();
        r.connect_activated(move |_| {
            sv.set(!sv.get());
            r2.set_subtitle(&gtk::glib::markup_escape_text(if sv.get() { &vin } else { t("Hidden · tap to show") }));
        });
        lb.append(&r);
    }
    if data.vehicles.len() > 1 {
        let main = s.main_vehicle_id.as_deref() == Some(id) || (s.main_vehicle_id.is_none() && data.vehicles.iter().min_by_key(|x| x.created).map(|x| x.id.as_str()) == Some(id));
        let vid = id.to_string();
        lb.append(&switch_row(t("Main vehicle"), Some(t("Shown first in the Garage and used by the shortcuts")), Some("starred-symbolic"), main, move |on| {
            let vid = vid.clone();
            settings::update(move |s| s.main_vehicle_id = if on { Some(vid) } else { None });
            crate::events::emit(crate::events::Event::Settings);
        }));
    }
    col.append(&g);
    if !v.notes.trim().is_empty() {
        let c = card();
        c.append(&ctrl_label(t("Notes")));
        c.append(&label(&v.notes, &[]));
        col.append(&c);
    }
}

/// "200 km left · Due 12 Jan 2027" for a service item.
pub fn due_line(fmt: &Fmt, d: &stats::Due) -> String {
    let mut parts = vec![];
    if let Some(k) = d.km_left {
        parts.push(if k <= 0.0 { f("{distance} over", &[("distance", &fmt.distance(Some(-k)))]) } else { f("{distance} left", &[("distance", &fmt.distance(Some(k)))]) });
    }
    if let Some(dd) = d.due_date() {
        parts.push(f("Due {date}", &[("date", &fmt.date_of(dd))]));
    }
    parts.join(" · ")
}

/// Add or edit a vehicle. A new 2-stroke or 4-stroke vehicle can start with its service list.
pub fn vehicle_edit(win: &Window, id: Option<&str>) {
    let data = store::data();
    let fmt = Fmt::current();
    let old = id.and_then(|i| data.vehicle(i)).cloned();
    let is_new = old.is_none();
    let o = old.clone().unwrap_or_default();
    let engine = Rc::new(std::cell::Cell::new(if is_new { EngineType::TwoStrokePremix } else { o.engine }));
    let template = Rc::new(std::cell::Cell::new(true));

    let fields: Rc<std::cell::RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(std::cell::RefCell::new(None));
    let save = {
        let fields = fields.clone();
        move || {
            if let Some(f) = fields.borrow().clone() {
                f();
            }
        }
    };
    let delete = old.as_ref().and_then(|v| {
        let (w, vid) = (win.clone(), v.id.clone());
        Delete::with(t("Delete this vehicle?"), t("Its fuel log, services, mods, temperature readings, documents, notes and photos are deleted from this phone. Parts in your inventory stay."), move || {
            store::update(|d| d.remove_vehicle(&vid));
            w.to_garage();
        })
    });
    let (page, form) = forms::form_page(win, if is_new { t("Add vehicle") } else { t("Edit vehicle") }, save, delete);
    let photo = forms::photo_strip(&form, t("Photo"), o.photo.clone().into_iter().collect(), true);
    let name = forms::text(&form, t("Name"), &o.name, 40, Some(t("e.g. Booster")));
    form.add(&name.b);
    let make = forms::text(&form, t("Make"), &o.make, 40, None);
    let model = forms::text(&form, t("Model"), &o.model, 40, None);
    form.pair(&make.b, &model.b);
    let year = forms::number(&form, t("Year"), &o.year.map(|y| y.to_string()).unwrap_or_default(), None, false, None);
    let odo = forms::number(&form, t("Odometer"), &fmt.distance_input(old.as_ref().and_then(|v| stats::current_km(&data, &v.id))), Some(fmt.distance_unit()), true, None);
    form.pair(&year.b, &odo.b);
    // What shows depends on the engine: the starting list (new vehicles) and premix.
    let tpl_list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    let tpl_row = switch_row(t("Start with the scooter service list"), Some(t("Spark plug, belt, rollers, clutch, gear oil, filters, brakes, tyres, carb, decoke, cables and battery. Every interval starts blank: you fill in your own.")), None, true, {
        let tp = template.clone();
        move |v| tp.set(v)
    });
    tpl_list.append(&tpl_row);
    let premix_box = vbox(12);
    let ratio_f = forms::number(&form, t("Premix ratio"), &o.premix_ratio.map(|r| r.to_string()).unwrap_or_default(), Some(":1"), false, None);
    let oil_f = forms::text(&form, t("2-stroke oil"), &o.oil_brand, 40, None);
    {
        premix_box.append(&{
            let l = ctrl_label(t("Premix calculator"));
            l.set_margin_start(4);
            l.set_margin_top(8);
            l
        });
        premix_box.append(&side_by_side(&ratio_f.b, &oil_f.b));
    }
    let refresh = {
        let (e, tl, tr, pb) = (engine.clone(), tpl_list.clone(), tpl_row.clone(), premix_box.clone());
        move || {
            let en = e.get();
            tl.set_visible(is_new && en.has_starter_list());
            if en == EngineType::FourStroke {
                tr.set_title(t("Start with the 4-stroke scooter service list"));
                tr.set_subtitle(t("Engine oil, oil strainer, valve clearance, spark plug, belt, rollers, clutch, gear oil, filters, brakes, tyres, carb, cables and battery. Every interval starts blank: you fill in your own."));
            } else {
                tr.set_title(t("Start with the scooter service list"));
                tr.set_subtitle(t("Spark plug, belt, rollers, clutch, gear oil, filters, brakes, tyres, carb, decoke, cables and battery. Every interval starts blank: you fill in your own."));
            }
            pb.set_visible(en == EngineType::TwoStrokePremix);
        }
    };
    let refresh = Rc::new(refresh);
    let r2 = refresh.clone();
    let e2 = engine.clone();
    forms::choice(&form, t("Engine"), EngineType::ALL.iter().map(|e| (*e, labels::engine(*e).to_string())).collect(), engine.get(), move |e| {
        e2.set(*e);
        r2();
    });
    form.add(&tpl_list);
    form.add(&premix_box);
    refresh();
    form.heading(t("Plate and frame"));
    let plate = forms::text(&form, t("Plate"), &o.plate, 20, None);
    forms::upper(&plate);
    form.add(&plate.b);
    let vin = forms::text(&form, t("VIN / frame number"), &o.vin, 40, None);
    forms::upper(&vin);
    form.add(&vin.b);
    form.note(t("The frame number stays hidden on the dashboard until you tap it."));
    form.heading(t("Purchase"));
    let pdate = forms::date_field(&form, t("Purchase date"), crate::data::date::parse(o.purchase_date.as_deref()), true);
    let price = forms::number(&form, t("Purchase price"), &fmt.money_input(o.purchase_price), Some(&fmt.currency_symbol()), true, None);
    form.add(&price.b);
    let notes = forms::multiline(&form, t("Notes"), &o.notes, 2000, 3, None);

    {
        let (name, year, odo) = (name.clone(), year.clone(), odo.clone());
        form.set_check(move || {
            let y = year.text();
            let yok = y.trim().is_empty() || parse_int(&y).is_some_and(|v| (1885..=2100).contains(&v));
            let o = odo.text();
            let ook = o.trim().is_empty() || parse_number(&o).is_some_and(|v| v >= 0.0);
            !name.text().trim().is_empty() && yok && ook
        });
    }
    let w = win.clone();
    fields.replace(Some(Rc::new(move || {
        let vid = old.as_ref().map(|v| v.id.clone()).unwrap_or_else(new_id);
        let base = old.clone().unwrap_or_else(|| Vehicle { id: vid.clone(), created: date::now_ms(), ..Default::default() });
        let en = engine.get();
        let vehicle = Vehicle {
            name: name.text().trim().to_string(),
            make: make.text().trim().to_string(),
            model: model.text().trim().to_string(),
            year: parse_int(&year.text()),
            engine: en,
            plate: plate.text().trim().to_string(),
            vin: vin.text().trim().to_string(),
            purchase_date: pdate.get().map(|d| d.iso()),
            purchase_price: parse_number(&price.text()),
            photo: photo.borrow().last().cloned(),
            premix_ratio: parse_int(&ratio_f.text()).filter(|r| (10..=200).contains(r)),
            oil_brand: oil_f.text().trim().to_string(),
            notes: forms::text_of(&notes).trim().to_string(),
            ..base
        };
        let fmt = Fmt::current();
        let km = parse_number(&odo.text()).map(|v| fmt.user_to_km(v));
        let tpl = template.get();
        let vid2 = vid.clone();
        store::update(move |d| {
            let current = stats::current_km(d, &vid2);
            if is_new {
                d.vehicles.push(vehicle);
            } else if let Some(x) = d.vehicles.iter_mut().find(|x| x.id == vid2) {
                *x = vehicle;
            }
            // A new odometer value is logged as a reading, so the history stays complete.
            if let Some(k) = km
                && Some(k) != current {
                    d.odometer.push(OdometerReading { id: new_id(), vehicle_id: vid2.clone(), date: date::today().iso(), km: k, note: t("Set on the vehicle").into() });
                }
            if is_new && tpl && en.has_starter_list() {
                for (n, note) in crate::data::model::starter_list_for(en) {
                    d.service_items.push(ServiceItem { id: new_id(), vehicle_id: vid2.clone(), name: n.into(), notes: note.unwrap_or_default().into(), ..Default::default() });
                }
            }
        });
        w.pop();
        if is_new {
            w.push(&vehicle_page(&w, &vid));
        }
    })));
    win.push(&page);
}
