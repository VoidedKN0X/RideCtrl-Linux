// SPDX-License-Identifier: GPL-3.0-only
//! Editors (Forms.kt): a full-screen form with a Save button at the bottom (and Delete in the top
//! bar for an existing entry), and its fields: text, numbers that take a comma or a period, dates,
//! date and time, choices, switches, several choices, parts from the inventory, and photos.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::data::date::{self, Date};
use crate::data::model::{Part, PartUse};
use crate::data::units::Fmt;
use crate::i18n::{f, t};
use crate::ui::number;
use crate::ui::widgets::*;
use crate::ui::window::Window;

pub struct Form {
    pub win: Window,
    pub body: gtk::Box,
    save: gtk::Button,
    check: RefCell<Option<Rc<dyn Fn() -> bool>>>,
}

impl Form {
    /// Something changed: Save is enabled when [check] says so.
    pub fn changed(&self) {
        let ok = self.check.borrow().as_ref().map(|c| c()).unwrap_or(true);
        self.save.set_sensitive(ok);
    }
    pub fn set_check(&self, f: impl Fn() -> bool + 'static) {
        self.check.replace(Some(Rc::new(f)));
        self.changed();
    }
    pub fn add(&self, w: &impl IsA<gtk::Widget>) {
        self.body.append(w);
    }
    /// Two fields side by side.
    pub fn pair(&self, a: &impl IsA<gtk::Widget>, b: &impl IsA<gtk::Widget>) {
        self.body.append(&side_by_side(a, b));
    }
    pub fn heading(&self, text: &str) {
        let l = ctrl_label(text);
        l.set_margin_start(4);
        l.set_margin_top(8);
        self.body.append(&l);
    }
    pub fn note(&self, text: &str) -> gtk::Label {
        let n = note(text);
        self.body.append(&n);
        n
    }
}

/// A delete action for an existing entry: confirmation title, body, and what to do.
pub struct Delete {
    pub title: String,
    pub body: String,
    pub on: Box<dyn Fn()>,
}

impl Delete {
    pub fn entry(on: impl Fn() + 'static) -> Option<Delete> {
        Some(Delete { title: t("Delete this entry?").into(), body: t("It's removed from this phone for good. A backup file you made earlier still has it.").into(), on: Box::new(on) })
    }
    pub fn with(title: &str, body: &str, on: impl Fn() + 'static) -> Option<Delete> {
        Some(Delete { title: title.into(), body: body.into(), on: Box::new(on) })
    }
}

/// A full-screen editor: top bar (with Delete for an existing entry), scrolling fields, and Save.
pub fn form_page(win: &Window, title: &str, on_save: impl Fn() + 'static, delete: Option<Delete>) -> (adw::NavigationPage, Rc<Form>) {
    form_page_with(win, title, t("Save"), on_save, delete)
}

/// The same with another word on its button.
pub fn form_page_with(win: &Window, title: &str, save_label: &str, on_save: impl Fn() + 'static, delete: Option<Delete>) -> (adw::NavigationPage, Rc<Form>) {
    let body = vbox(12);
    body.set_margin_start(20);
    body.set_margin_end(20);
    body.set_margin_top(8);
    body.set_margin_bottom(16);
    let save = gtk::Button::builder().label(save_label).css_classes(["accent-button"]).margin_start(20).margin_end(20).margin_top(8).margin_bottom(12).build();
    let form = Rc::new(Form { win: win.clone(), body: body.clone(), save: save.clone(), check: RefCell::new(None) });
    save.connect_clicked(move |_| on_save());
    let mut actions: Vec<gtk::Widget> = vec![];
    if let Some(d) = delete {
        let w = win.clone();
        let d = Rc::new(d);
        let b = square_button("user-trash-symbolic", t("Delete"), move || {
            let d2 = d.clone();
            confirm(w.widget(), &d.title, &d.body, t("Delete"), true, move || (d2.on)());
        });
        b.add_css_class("danger-icon");
        actions.push(b.upcast());
    }
    let tv = adw::ToolbarView::new();
    let bar = BackBar::new(title);
    for a in actions {
        bar.pack_end(&a);
    }
    tv.add_top_bar(&bar.hb);
    tv.set_content(Some(&scrolled(&body)));
    let clamp = adw::Clamp::builder().maximum_size(640).child(&save).build();
    tv.add_bottom_bar(&clamp);
    // (With the keyboard open on its side: the whole line that is typed in, and Save again when the keyboard goes.)
    crate::ui::room::only_with(win.widget(), &clamp);
    let page = adw::NavigationPage::builder().title(title).child(&tv).build();
    (page, form)
}

// ---------- Text ----------

/// A text view's buffer isn't a widget, so release.rs leaves its handlers, and those hold the form
/// (with every field on it): they go when the view's screen is closed, or each form opened stayed
/// in memory.
pub fn release_buffer(tv: &gtk::TextView) {
    let b = tv.buffer();
    crate::ui::release::on_close(tv, move || {
        // SAFETY: a live GObject; drops its handlers (and the closures they hold).
        unsafe { gtk::glib::gobject_ffi::g_signal_handlers_destroy(b.as_ptr() as *mut gtk::glib::gobject_ffi::GObject) };
    });
}

fn field_box(label_text: &str) -> gtk::Box {
    let b = vbox(0);
    b.add_css_class("field");
    b.append(&gtk::Label::builder().label(label_text).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["field-label"]).build());
    b
}

fn limit(e: &gtk::Entry, max: usize) {
    e.set_max_length(max as i32);
}

/// A text or number field: [e] is read, [b] is laid out.
#[derive(Clone)]
pub struct Field {
    pub e: gtk::Entry,
    pub b: gtk::Box,
}

impl Field {
    pub fn text(&self) -> String {
        self.e.text().to_string()
    }
}

/// A text field. [max] characters at most. Add [Field::b] to the form (or a pair).
pub fn text(form: &Rc<Form>, label_text: &str, value: &str, max: usize, placeholder: Option<&str>) -> Field {
    let b = field_box(label_text);
    let e = gtk::Entry::builder().text(value).has_frame(false).css_classes(["field-entry"]).build();
    e.update_property(&[gtk::accessible::Property::Label(label_text)]);
    if let Some(p) = placeholder {
        e.set_placeholder_text(Some(p));
        crate::ui::hint::fits(&e);
    }
    limit(&e, max);
    b.append(&e);
    let fm = form.clone();
    e.connect_changed(move |_| fm.changed());
    // Enter saves, when Save can.
    let fm = form.clone();
    e.connect_activate(move |_| {
        if fm.save.is_sensitive() {
            fm.save.emit_clicked();
        }
    });
    b.set_hexpand(true);
    Field { e, b }
}

/// A text field that turns what's typed into capitals (plates, frame numbers).
pub fn upper(f: &Field) {
    let e = &f.e;
    let busy = Rc::new(Cell::new(false));
    e.connect_changed(move |e| {
        if busy.get() {
            return;
        }
        let s = e.text().to_string();
        let u = s.to_uppercase();
        if u != s {
            busy.set(true);
            let pos = e.position();
            e.set_text(&u);
            e.set_position(pos);
            busy.set(false);
        }
    });
}

/// A number field: digits with a comma or a period (or only digits), nothing else, and a unit.
pub fn number(form: &Rc<Form>, label_text: &str, value: &str, suffix: Option<&str>, decimals: bool, placeholder: Option<&str>) -> Field {
    let fl = text(form, label_text, value, 14, placeholder);
    let (e, b) = (fl.e.clone(), fl.b.clone());
    e.set_input_purpose(if decimals { gtk::InputPurpose::Number } else { gtk::InputPurpose::Digits });
    if let Some(sfx) = suffix {
        b.remove(&e);
        let r = hbox(6);
        e.set_hexpand(true);
        r.append(&e);
        r.append(&gtk::Label::builder().label(sfx).css_classes(["mono", "dim-label"]).valign(gtk::Align::Center).build());
        b.append(&r);
    }
    let busy = Rc::new(Cell::new(false));
    e.connect_changed(move |e| {
        if busy.get() {
            return;
        }
        let s = e.text().to_string();
        let ok: String = s.chars().filter(|c| c.is_ascii_digit() || (decimals && matches!(c, ',' | '.' | '-'))).collect();
        if ok != s {
            busy.set(true);
            let pos = e.position();
            e.set_text(&ok);
            e.set_position((pos - 1).max(0));
            busy.set(false);
        }
    });
    fl
}

/// A text area of [min_lines] lines or more.
pub fn multiline(form: &Rc<Form>, label_text: &str, value: &str, max: usize, min_lines: i32, placeholder: Option<&str>) -> gtk::TextView {
    let b = field_box(label_text);
    let tv = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).accepts_tab(false).css_classes(["field-text"]).build();
    tv.set_size_request(-1, 24 * min_lines);
    tv.buffer().set_text(value);
    if let Some(p) = placeholder {
        b.set_tooltip_text(Some(p));
        if value.is_empty() {
            let hint = gtk::Label::builder().label(p).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["dim-label", "field-hint"]).build();
            let ov = gtk::Overlay::new();
            ov.set_child(Some(&tv));
            hint.set_can_target(false);
            hint.set_valign(gtk::Align::Start);
            ov.add_overlay(&hint);
            // (Large text: the hint takes more lines than the empty field has.)
            ov.set_measure_overlay(&hint, true);
            let h2 = hint.clone();
            tv.buffer().connect_changed(move |buf| h2.set_visible(buf.char_count() == 0));
            b.append(&ov);
        } else {
            b.append(&tv);
        }
    } else {
        b.append(&tv);
    }
    release_buffer(&tv);
    crate::ui::widgets::follows_cursor(&tv);
    let fm = form.clone();
    let busy = Rc::new(Cell::new(false));
    tv.buffer().connect_changed(move |buf| {
        if busy.get() {
            return;
        }
        if buf.char_count() as usize > max {
            busy.set(true);
            let mut s = buf.end_iter();
            let e = buf.end_iter();
            s.set_offset(max as i32);
            let mut s2 = s;
            buf.delete(&mut s2, &mut e.clone());
            busy.set(false);
        }
        fm.changed();
    });
    form.add(&b);
    tv
}

pub fn text_of(tv: &gtk::TextView) -> String {
    let b = tv.buffer();
    b.text(&b.start_iter(), &b.end_iter(), false).to_string()
}

// ---------- Pickers ----------

/// A tappable field in the field style (dates, choices); returns the button and its value label.
pub fn picker(label_text: &str, value: &str, icon_name: Option<&str>) -> (gtk::Button, gtk::Label, gtk::Box) {
    let inner = hbox(8);
    let col = vbox(0);
    col.set_hexpand(true);
    col.append(&gtk::Label::builder().label(label_text).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["field-label"]).build());
    let v = gtk::Label::builder().label(value).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["field-value"]).build();
    col.append(&v);
    inner.append(&col);
    if let Some(i) = icon_name {
        inner.append(&icon(i, 18, &["dim-label"]));
    }
    let b = gtk::Button::builder().child(&inner).css_classes(["field", "picker"]).hexpand(true).build();
    let outer = hbox(6);
    outer.append(&b);
    (b, v, outer)
}

/// A month to pick a day from, with `day` picked.
fn month_of(day: Date) -> Option<super::month::Month> {
    let day = glib::DateTime::new(&glib::TimeZone::local(), day.y, day.m as i32, day.d as i32, 12, 0, 0.0).ok()?;
    Some(super::month::Month::new(&day, crate::i18n::format_date, [t("Previous year"), t("Previous month"), t("Next month"), t("Next year")], t("Today")))
}

/// A dialog with a calendar; [on] gets the picked day.
pub fn pick_date(parent: &impl IsA<gtk::Widget>, title: &str, initial: Date, on: impl Fn(Date) + 'static) {
    let Some(cal) = month_of(initial) else { return };
    let d = adw::AlertDialog::new(Some(title), None);
    d.set_extra_child(Some(cal.widget()));
    d.add_responses(&[("cancel", t("Cancel")), ("ok", t("OK"))]);
    d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("ok"));
    d.set_close_response("cancel");
    d.connect_response(None, move |_, r| {
        if r == "ok" {
            let dt = cal.date();
            if let Some(x) = Date::new(dt.year(), dt.month() as u32, dt.day_of_month() as u32) {
                on(x);
            }
        }
    });
    d.present(Some(parent));
}

/// A date field (stored as yyyy-MM-dd). With [optional], it can be cleared.
pub fn date_field(form: &Rc<Form>, label_text: &str, value: Option<Date>, optional: bool) -> Rc<Cell<Option<Date>>> {
    let fmt = Fmt::current();
    let cell = Rc::new(Cell::new(value));
    let shown = |d: Option<Date>, fmt: &Fmt| d.map(|x| fmt.date_of(x)).unwrap_or_else(|| t("Not set").to_string());
    let (b, v, outer) = picker(label_text, &shown(value, &fmt), Some("x-office-calendar-symbolic"));
    let clear = gtk::Button::builder().icon_name("edit-clear-symbolic").tooltip_text(t("Clear")).css_classes(["flat", "circular"]).valign(gtk::Align::Center).build();
    clear.set_visible(optional && value.is_some());
    outer.append(&clear);
    {
        let (c, v, fm, cl, lt) = (cell.clone(), v.clone(), form.clone(), clear.clone(), label_text.to_string());
        let fmt = fmt.clone();
        b.connect_clicked(move |b| {
            let (c2, v2, fm2, cl2, fmt2) = (c.clone(), v.clone(), fm.clone(), cl.clone(), fmt.clone());
            pick_date(b, &lt, c.get().unwrap_or_else(date::today), move |d| {
                c2.set(Some(d));
                v2.set_label(&fmt2.date_of(d));
                cl2.set_visible(optional);
                fm2.changed();
            });
        });
    }
    {
        let (c, v, fm) = (cell.clone(), v.clone(), form.clone());
        clear.connect_clicked(move |b| {
            c.set(None);
            v.set_label(t("Not set"));
            b.set_visible(false);
            fm.changed();
        });
    }
    form.add(&outer);
    cell
}

/// A date and time field (epoch millis): a calendar, then the hour and minute.
pub fn date_time_field(form: &Rc<Form>, label_text: &str, ms: i64) -> Rc<Cell<i64>> {
    let fmt = Fmt::current();
    let cell = Rc::new(Cell::new(ms));
    let (b, v, outer) = picker(label_text, &fmt.date_time(ms), Some("x-office-calendar-symbolic"));
    let (c, fm, lt) = (cell.clone(), form.clone(), label_text.to_string());
    b.connect_clicked(move |b| {
        let (d0, h0, m0) = date::local_parts(c.get());
        let Some(cal) = month_of(d0) else { return };
        let (hour, h) = number::clock(0.0, 23.0, h0 as f64);
        let (minute, m) = number::clock(0.0, 59.0, m0 as f64);
        [&hour, &minute].into_iter().for_each(crate::ui::passing::by);
        let time = hbox(8);
        time.set_halign(gtk::Align::Center);
        time.append(&hour);
        time.append(&gtk::Label::builder().label(":").css_classes(["title-2"]).build());
        time.append(&minute);
        let bx = vbox(12);
        bx.append(cal.widget());
        bx.append(&time);
        let d = adw::AlertDialog::new(Some(&lt), None);
        d.set_extra_child(Some(&bx));
        d.add_responses(&[("cancel", t("Cancel")), ("ok", t("OK"))]);
        d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
        d.set_close_response("cancel");
        let d2 = d.downgrade();
        bx.append(&says_time(&h, &m, move |ok| {
            if let Some(d) = d2.upgrade() {
                d.set_response_enabled("ok", ok)
            }
        }));
        let (c2, v2, fm2, fmt3) = (c.clone(), v.clone(), fm.clone(), fmt.clone());
        d.connect_response(None, move |_, r| {
            if let ("ok", Ok((hour, minute))) = (r, number::time(&h, &m)) {
                let dt = cal.date();
                if let Some(day) = Date::new(dt.year(), dt.month() as u32, dt.day_of_month() as u32) {
                    let ms = date::local_ms(day, hour, minute);
                    c2.set(ms);
                    v2.set_label(&fmt3.date_time(ms));
                    fm2.changed();
                }
            }
        });
        d.present(Some(b));
    });
    form.add(&outer);
    cell
}

/// Below the hour and the minute: why what stands there is no time. `ok` hears whether it is one.
fn says_time(hour: &number::Field<gtk::SpinButton>, minute: &number::Field<gtk::SpinButton>, ok: impl Fn(bool) + 'static) -> gtk::Label {
    let below = gtk::Label::builder().css_classes(["error"]).wrap(true).justify(gtk::Justification::Center).build();
    let (h, m, l) = (hour.clone(), minute.clone(), below.clone());
    let look = std::rc::Rc::new(move || {
        let wrong = number::time(&h, &m).err();
        l.set_visible(wrong.is_some());
        l.set_label(&wrong.as_ref().map(|typed| crate::i18n::f("There is no time {time}.", &[("time", typed)])).unwrap_or_default());
        ok(wrong.is_none());
    });
    look();
    for field in [hour, minute] {
        let look = look.clone();
        field.on_change(move || look());
    }
    below
}

/// A choice field that opens a sheet with the options.
pub fn choice<T: Clone + PartialEq + 'static>(form: &Rc<Form>, label_text: &str, options: Vec<(T, String)>, selected: T, on_pick: impl Fn(&T) + 'static) -> Rc<RefCell<T>> {
    let cell = Rc::new(RefCell::new(selected.clone()));
    let name = |v: &T, o: &[(T, String)]| o.iter().find(|(x, _)| x == v).map(|(_, n)| n.clone()).unwrap_or_default();
    let (b, v, outer) = picker(label_text, &name(&selected, &options), Some("pan-down-symbolic"));
    let (c, fm, lt) = (cell.clone(), form.clone(), label_text.to_string());
    let on_pick = Rc::new(on_pick);
    b.connect_clicked(move |b| {
        let (c2, v2, fm2, opts, op) = (c.clone(), v.clone(), fm.clone(), options.clone(), on_pick.clone());
        let cur = c.borrow().clone();
        choice_sheet(b, &lt, options.clone(), Some(cur), move |x| {
            v2.set_label(&name(&x, &opts));
            c2.replace(x.clone());
            op(&x);
            fm2.changed();
        });
    });
    form.add(&outer);
    cell
}

/// A switch in a card, for forms (SwitchInput).
pub fn switch(form: &Rc<Form>, title: &str, subtitle: Option<&str>, active: bool, on: impl Fn(bool) + 'static) -> adw::SwitchRow {
    let fm = form.clone();
    let r = switch_row(title, subtitle, None, active, move |v| {
        on(v);
        fm.changed();
    });
    let lb = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    lb.append(&r);
    form.add(&lb);
    r
}

/// Pick any number of options (service items done, vehicles a part fits).
pub fn multi_select(form: &Rc<Form>, label_text: &str, options: Vec<(String, String)>, selected: BTreeSet<String>, empty_text: &str) -> Rc<RefCell<BTreeSet<String>>> {
    let cell = Rc::new(RefCell::new(selected));
    let summary = {
        let options = options.clone();
        let empty = empty_text.to_string();
        move |s: &BTreeSet<String>| {
            let n: Vec<&str> = options.iter().filter(|(id, _)| s.contains(id)).map(|(_, n)| n.as_str()).collect();
            if n.is_empty() { empty.clone() } else { n.join(", ") }
        }
    };
    let (b, v, outer) = picker(label_text, &summary(&cell.borrow()), Some("pan-down-symbolic"));
    let (c, fm, lt, empty) = (cell.clone(), form.clone(), label_text.to_string(), empty_text.to_string());
    let summary = Rc::new(summary);
    b.connect_clicked(move |b| {
        let picked = Rc::new(RefCell::new(c.borrow().clone()));
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).margin_start(12).margin_end(12).build();
        let col = vbox(12);
        col.set_margin_bottom(12);
        if options.is_empty() {
            let l = label(&empty, &["dim-label"]);
            l.set_margin_start(24);
            col.append(&l);
        } else {
            col.append(&list);
        }
        for (id, name) in &options {
            let chk = gtk::CheckButton::new();
            chk.set_active(picked.borrow().contains(id));
            let r = adw::ActionRow::builder().title(glib::markup_escape_text(name)).activatable_widget(&chk).build();
            r.add_prefix(&chk);
            let (p, id) = (picked.clone(), id.clone());
            chk.connect_toggled(move |k| {
                if k.is_active() {
                    p.borrow_mut().insert(id.clone());
                } else {
                    p.borrow_mut().remove(&id);
                }
            });
            list.append(&r);
        }
        let done = gtk::Button::builder().label(t("Done")).css_classes(["accent-button"]).margin_start(12).margin_end(12).build();
        col.append(&done);
        let d = sheet(b, &lt, &col);
        let apply = {
            let (c, v, fm, p, sm) = (c.clone(), v.clone(), fm.clone(), picked.clone(), summary.clone());
            move || {
                c.replace(p.borrow().clone());
                v.set_label(&sm(&c.borrow()));
                fm.changed();
            }
        };
        let apply = Rc::new(apply);
        let (a, d2) = (apply.clone(), d.clone());
        done.connect_clicked(move |_| {
            a();
            d2.close();
        });
        d.connect_closed(move |_| apply());
    });
    form.add(&outer);
    cell
}

/// Parts used from the inventory, with a quantity each.
pub fn part_uses(form: &Rc<Form>, label_text: &str, parts: Vec<Part>, uses: Vec<PartUse>) -> Rc<RefCell<Vec<PartUse>>> {
    let cell = Rc::new(RefCell::new(uses));
    let parts = Rc::new(parts);
    let summary = {
        let parts = parts.clone();
        move |u: &[PartUse]| {
            let s: Vec<String> = u.iter().filter_map(|x| parts.iter().find(|p| p.id == x.part_id).map(|p| format!("{} ×{}", p.name, x.quantity))).collect();
            if s.is_empty() { t("None").to_string() } else { s.join(", ") }
        }
    };
    let (b, v, outer) = picker(label_text, &summary(&cell.borrow()), Some("pan-down-symbolic"));
    let (c, fm, lt) = (cell.clone(), form.clone(), label_text.to_string());
    let summary = Rc::new(summary);
    b.connect_clicked(move |b| {
        let fmt = Fmt::current();
        let picked: Rc<RefCell<Vec<(String, i32)>>> = Rc::new(RefCell::new(c.borrow().iter().map(|u| (u.part_id.clone(), u.quantity)).collect()));
        let col = vbox(12);
        col.set_margin_bottom(12);
        if parts.is_empty() {
            let l = label(t("Your parts inventory is empty. Add parts under Tools > Parts inventory."), &["dim-label"]);
            l.set_margin_start(24);
            l.set_margin_end(24);
            col.append(&l);
        }
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).margin_start(12).margin_end(12).build();
        if !parts.is_empty() {
            col.append(&list);
        }
        for p in parts.iter() {
            let q0 = picked.borrow().iter().find(|x| x.0 == p.id).map(|x| x.1).unwrap_or(0);
            let mut sub = vec![];
            if !p.brand.is_empty() {
                sub.push(p.brand.clone());
            }
            if let Some(pr) = p.price {
                sub.push(fmt.money(Some(pr)));
            }
            sub.push(f("{count} in stock", &[("count", &p.quantity)]));
            let r = row(&p.name, Some(&sub.join(" · ")), None);
            let qty = gtk::Label::builder().label(q0.to_string()).width_chars(3).css_classes(["mono-strong"]).build();
            let less = gtk::Button::builder().icon_name("list-remove-symbolic").tooltip_text(t("Fewer")).css_classes(["square-button"]).valign(gtk::Align::Center).sensitive(q0 > 0).build();
            let more = gtk::Button::builder().icon_name("list-add-symbolic").tooltip_text(t("More")).css_classes(["square-button"]).valign(gtk::Align::Center).build();
            let set = {
                let (pk, id, ql, ls) = (picked.clone(), p.id.clone(), qty.clone(), less.clone());
                move |delta: i32| {
                    let mut v = pk.borrow_mut();
                    let cur = v.iter().find(|x| x.0 == id).map(|x| x.1).unwrap_or(0);
                    let n = (cur + delta).max(0);
                    v.retain(|x| x.0 != id);
                    v.push((id.clone(), n));
                    ql.set_label(&n.to_string());
                    ls.set_sensitive(n > 0);
                }
            };
            let set = Rc::new(set);
            let s2 = set.clone();
            less.connect_clicked(move |_| s2(-1));
            more.connect_clicked(move |_| set(1));
            r.add_suffix(&less);
            r.add_suffix(&qty);
            r.add_suffix(&more);
            list.append(&r);
        }
        let done = gtk::Button::builder().label(t("Done")).css_classes(["accent-button"]).margin_start(12).margin_end(12).build();
        col.append(&done);
        let d = sheet(b, &lt, &col);
        let apply = {
            let (c, v, fm, pk, sm, parts) = (c.clone(), v.clone(), fm.clone(), picked.clone(), summary.clone(), parts.clone());
            move || {
                // In the inventory's order, as on Android (a map keyed by part).
                let chosen: Vec<PartUse> = parts.iter().filter_map(|p| pk.borrow().iter().find(|x| x.0 == p.id && x.1 > 0).map(|x| PartUse { part_id: x.0.clone(), quantity: x.1 })).collect();
                c.replace(chosen);
                v.set_label(&sm(&c.borrow()));
                fm.changed();
            }
        };
        let apply = Rc::new(apply);
        let (a, d2) = (apply.clone(), d.clone());
        done.connect_clicked(move |_| {
            a();
            d2.close();
        });
        d.connect_closed(move |_| apply());
    });
    form.add(&outer);
    cell
}

// ---------- Photos ----------

/// Photos attached to an entry: thumbnails, then Gallery (a file chooser) and Camera.
pub fn photo_strip(form: &Rc<Form>, label_text: &str, photos: Vec<String>, single: bool) -> Rc<RefCell<Vec<String>>> {
    let cell = Rc::new(RefCell::new(photos));
    let b = vbox(8);
    let l = ctrl_label(label_text);
    l.set_margin_start(4);
    b.append(&l);
    let strip = hbox(8);
    let sc = gtk::ScrolledWindow::builder().vscrollbar_policy(gtk::PolicyType::Never).child(&strip).build();
    b.append(&sc);
    form.add(&b);
    let rebuild: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let add_name = {
        let (c, rb, fm) = (cell.clone(), rebuild.clone(), form.clone());
        Rc::new(move |name: String| {
            if single {
                c.replace(vec![name]);
            } else {
                c.borrow_mut().push(name);
            }
            if let Some(r) = rb.borrow().clone() {
                r();
            }
            fm.changed();
        })
    };
    let build: Rc<dyn Fn()> = {
        let (c, strip, rb, fm, add_name) = (cell.clone(), strip.clone(), rebuild.clone(), form.clone(), add_name.clone());
        Rc::new(move || {
            clear(&strip);
            for name in c.borrow().iter() {
                let (c2, rb2, fm2, n2) = (c.clone(), rb.clone(), fm.clone(), name.clone());
                let th = crate::ui::photos::thumb(name, 84, Some(Box::new(move || {
                    let (c3, rb3, fm3, n3) = (c2.clone(), rb2.clone(), fm2.clone(), n2.clone());
                    crate::ui::photos::viewer(&fm2.win, &n2, Some(Box::new(move || {
                        c3.borrow_mut().retain(|x| *x != n3);
                        if let Some(r) = rb3.borrow().clone() {
                            r();
                        }
                        fm3.changed();
                    })));
                })));
                strip.append(&th);
            }
            let (w, an) = (fm.win.clone(), add_name.clone());
            strip.append(&photo_button("insert-image-symbolic", t("Gallery"), move || {
                let an = an.clone();
                crate::ui::photos::pick(&w, move |name| an(name));
            }));
            let (w, an) = (fm.win.clone(), add_name.clone());
            strip.append(&photo_button("camera-photo-symbolic", t("Camera"), move || {
                let an = an.clone();
                crate::ui::camera::take(&w, move |name| an(name));
            }));
        })
    };
    rebuild.replace(Some(build.clone()));
    // build holds rebuild and rebuild holds build: without this the whole form stayed in memory
    // after it was closed (release.rs).
    let rb = rebuild.clone();
    crate::ui::release::on_close(&strip, move || drop(rb.take()));
    build();
    cell
}

fn photo_button(icon_name: &str, text: &str, on: impl Fn() + 'static) -> gtk::Button {
    let b = vbox(4);
    b.set_valign(gtk::Align::Center);
    b.append(&icon(icon_name, 24, &[]));
    b.append(&gtk::Label::builder().label(text).css_classes(["mono", "dim-label"]).build());
    let btn = gtk::Button::builder().child(&b).css_classes(["photo-button"]).build();
    btn.set_size_request(84, 84);
    btn.connect_clicked(move |_| on());
    btn
}
