// SPDX-License-Identifier: GPL-3.0-only
//! The Ctrl building blocks (Ctrl.kt, Ui.kt): grouped rows, switches, choices, cards, chips,
//! dialogs and bottom sheets, on libadwaita.

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::i18n::t;

pub fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder().label(text).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).build();
    for c in classes {
        l.add_css_class(c);
    }
    l
}

pub fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

pub fn hbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

/// A page's scrolling column, clamped to a readable width, with room for the tab bar.
pub fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let clamp = adw::Clamp::builder().maximum_size(640).child(child).build();
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&clamp).build()
}

pub fn column() -> gtk::Box {
    let b = vbox(12);
    // Android's 20 gutter on both sides.
    b.set_margin_start(20);
    b.set_margin_end(20);
    b.set_margin_top(8);
    b.set_margin_bottom(24);
    b
}

pub fn clear(b: &gtk::Box) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
        // Rebuilt content goes for good once it isn't put back (its closures hold it, release.rs).
        crate::ui::release::removed(&c);
    }
}

/// A long heading goes over two lines (GTK's own cuts it off with "…").
fn wrap_title(w: &gtk::Widget) {
    let mut c = w.first_child();
    while let Some(ch) = c {
        match ch.downcast_ref::<gtk::Label>() {
            Some(l) if l.has_css_class("heading") => {
                l.set_ellipsize(gtk::pango::EllipsizeMode::None);
                l.set_wrap(true);
                l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            }
            Some(_) => {}
            None => wrap_title(&ch),
        }
        c = ch.next_sibling();
    }
}

/// The title over a sheet, on two lines when it's long in large text.
fn sheet_title(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).justify(gtk::Justification::Center).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["title"]).build()
}

pub fn group(title: Option<&str>, footer: Option<&str>) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::new();
    if let Some(t) = title {
        // SectionLabel: mono, upper case, in the muted tone.
        g.set_title(&glib::markup_escape_text(&t.to_uppercase()));
        wrap_title(g.upcast_ref());
    }
    g.add_css_class("ctrl-group");
    if let Some(f) = footer {
        let l = label(f, &["dim-label", "caption"]);
        l.set_margin_top(8);
        l.set_margin_start(6);
        l.set_margin_end(6);
        g.add(&l);
    }
    g
}

/// A row's icon in its small rounded tile (GroupRow: 36, corners 12, the raised tone).
pub fn row_tile(name: &str) -> gtk::Image {
    let i = gtk::Image::from_icon_name(name);
    i.add_css_class("row-tile");
    i.set_valign(gtk::Align::Center);
    i
}

fn row_icon(row: &adw::ActionRow, name: Option<&str>, class: Option<&str>) {
    if let Some(n) = name {
        let i = row_tile(n);
        if let Some(c) = class {
            i.add_css_class(c);
        }
        row.add_prefix(&i);
    }
}

/// A row: title, subtitle, optional icon; [on] makes it tappable (with a chevron when [chevron]).
pub fn row(title: &str, subtitle: Option<&str>, icon_name: Option<&str>) -> adw::ActionRow {
    let r = adw::ActionRow::builder().title(glib::markup_escape_text(title)).use_markup(true).build();
    r.set_title_lines(0);
    if let Some(s) = subtitle.filter(|s| !s.is_empty()) {
        r.set_subtitle(&glib::markup_escape_text(s));
        r.set_subtitle_lines(0);
    }
    row_icon(&r, icon_name, None);
    r
}

pub fn nav_row(title: &str, subtitle: Option<&str>, icon_name: Option<&str>, on: impl Fn() + 'static) -> adw::ActionRow {
    let r = row(title, subtitle, icon_name);
    r.set_activatable(true);
    r.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    r.connect_activated(move |_| on());
    r
}

pub fn action_row(title: &str, subtitle: Option<&str>, icon_name: Option<&str>, on: impl Fn() + 'static) -> adw::ActionRow {
    let r = row(title, subtitle, icon_name);
    r.set_activatable(true);
    r.connect_activated(move |_| on());
    r
}

/// A switch row that only calls [on] when the user flips it (not when set from code).
pub fn switch_row(title: &str, subtitle: Option<&str>, icon_name: Option<&str>, active: bool, on: impl Fn(bool) + 'static) -> adw::SwitchRow {
    let r = adw::SwitchRow::builder().title(glib::markup_escape_text(title)).active(active).build();
    r.set_title_lines(0);
    if let Some(s) = subtitle.filter(|s| !s.is_empty()) {
        r.set_subtitle(&glib::markup_escape_text(s));
        r.set_subtitle_lines(0);
    }
    if let Some(n) = icon_name {
        r.add_prefix(&row_tile(n));
    }
    r.connect_active_notify(move |r| {
        if r.widget_name() != "quiet" {
            // A light tick when flipped, like the system switches (islandToggle).
            crate::app::haptic(if r.is_active() { crate::haptic::ON } else { crate::haptic::OFF });
            on(r.is_active());
        }
    });
    r
}

pub fn flat(text: &str, on: impl Fn(&gtk::Button) + 'static) -> gtk::Button {
    let b = gtk::Button::builder().label(text).css_classes(["flat"]).build();
    b.connect_clicked(on);
    b
}

/// The buttons of a question show their whole text, on two lines when it's long in large text.
fn whole_buttons(w: &gtk::Widget) {
    if let Some(l) = w.downcast_ref::<gtk::Button>().and_then(|b| b.child()).and_downcast::<gtk::Label>() {
        l.set_ellipsize(gtk::pango::EllipsizeMode::None);
        l.set_wrap(true);
        l.set_justify(gtk::Justification::Center);
        // (The dialog counts with one line: the room for a second one is asked for when its width is known.)
        l.add_tick_callback(|l, _| {
            if l.width() == 0 {
                return gtk::glib::ControlFlow::Continue;
            }
            l.set_height_request(-1); // (what was asked for a longer text)
            l.set_height_request(l.measure(gtk::Orientation::Vertical, l.width()).1);
            gtk::glib::ControlFlow::Break
        });
        return;
    }
    let mut c = w.first_child();
    while let Some(ch) = c {
        whole_buttons(&ch);
        c = ch.next_sibling();
    }
}

/// A confirmation dialog (ConfirmDialog in Ui.kt).
pub fn confirm(parent: &impl IsA<gtk::Widget>, title: &str, body: &str, confirm_label: &str, danger: bool, on: impl Fn() + 'static) {
    let d = adw::AlertDialog::new(Some(title), Some(body));
    d.add_responses(&[("cancel", t("Cancel")), ("ok", confirm_label)]);
    d.connect_map(|d| whole_buttons(d.upcast_ref()));
    d.set_response_appearance("ok", if danger { adw::ResponseAppearance::Destructive } else { adw::ResponseAppearance::Suggested });
    d.set_default_response(Some("cancel"));
    d.connect_response(None, move |_, r| {
        if r == "ok" {
            on();
        }
    });
    d.present(Some(parent));
    auto_respond(&d);
}

/// A bottom sheet on the phone (CtrlSheet): a dialog with a title and scrolling content.
pub fn sheet(parent: &impl IsA<gtk::Widget>, title: &str, content: &impl IsA<gtk::Widget>) -> adw::Dialog {
    let tv = adw::ToolbarView::new();
    let hb = adw::HeaderBar::new();
    hb.set_title_widget(Some(&sheet_title(title)));
    tv.add_top_bar(&hb);
    let s = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(content).build();
    tv.set_content(Some(&s));
    let d = adw::Dialog::builder().child(&tv).build();
    crate::ui::sheet::follow(&d, 480);
    d.present(Some(parent));
    d
}

/// Opens a link in the browser (doesn't count as leaving for the app lock).
pub fn open_uri(parent: &impl IsA<gtk::Window>, uri: &str) {
    crate::data::lock::expect_return();
    gtk::UriLauncher::new(uri).launch(Some(parent), gtk::gio::Cancellable::NONE, |_| {});
}

/// For checking flows on a device: RIDECTRL_AUTO=ok answers the next dialog with "ok" after 3 seconds.
pub fn auto_respond(d: &adw::AlertDialog) {
    if crate::hook!("RIDECTRL_AUTO").as_deref() != Ok("ok") {
        return;
    }
    unsafe { std::env::remove_var("RIDECTRL_AUTO") };
    let d = d.clone();
    glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
        d.emit_by_name::<()>("response", &[&"ok"]);
        d.close();
    });
}

// ---------- RideCtrl additions ----------

/// A big message in the middle of a page (MessageView): an icon tile, a title, a body and an
/// optional button.
pub fn message_view(icon_name: &str, title: &str, body: Option<&str>, action: Option<(&str, Box<dyn Fn()>)>) -> gtk::Box {
    let b = vbox(12);
    b.set_valign(gtk::Align::Center);
    b.set_halign(gtk::Align::Center);
    b.set_vexpand(true);
    b.set_margin_top(32);
    b.set_margin_bottom(32);
    b.set_margin_start(32);
    b.set_margin_end(32);
    let tile = gtk::Box::builder().css_classes(["message-tile"]).halign(gtk::Align::Center).build();
    let i = icon(icon_name, 30, &["dim-label"]);
    i.set_hexpand(true);
    tile.append(&i);
    b.append(&tile);
    let tl = gtk::Label::builder().label(title).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).justify(gtk::Justification::Center).max_width_chars(28).css_classes(["title-3"]).build();
    tl.set_margin_top(4);
    b.append(&tl);
    if let Some(body) = body {
        b.append(&gtk::Label::builder().label(body).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).justify(gtk::Justification::Center).max_width_chars(36).css_classes(["dim-label"]).build());
    }
    if let Some((l, on)) = action {
        // Wraps: at large text a long German label pushed the page off the screen.
        let text = gtk::Label::builder().label(l).wrap(true).justify(gtk::Justification::Center).build();
        let btn = gtk::Button::builder().child(&text).css_classes(["pill", "suggested-action"]).halign(gtk::Align::Center).build();
        btn.connect_clicked(move |_| on());
        b.append(&btn);
    }
    b
}

/// Picks one of [options] in a bottom sheet (ChoiceSheet); the current one has a check mark.
pub fn choice_sheet<T: Clone + PartialEq + 'static>(parent: &impl IsA<gtk::Widget>, title: &str, options: Vec<(T, String)>, selected: Option<T>, on: impl Fn(T) + 'static) -> adw::Dialog {
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).margin_start(12).margin_end(12).margin_bottom(16).build();
    let d = adw::Dialog::builder().content_width(480).title(title).build();
    let tv = adw::ToolbarView::new();
    let hb = adw::HeaderBar::new();
    hb.set_title_widget(Some(&sheet_title(title)));
    tv.add_top_bar(&hb);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(560).child(&list).build();
    tv.set_content(Some(&sc));
    d.set_child(Some(&tv));
    let on = Rc::new(on);
    for (v, name) in options {
        let r = adw::ActionRow::builder().title(glib::markup_escape_text(&name)).activatable(true).build();
        r.set_title_lines(0);
        if selected.as_ref() == Some(&v) {
            r.add_suffix(&gtk::Image::from_icon_name("object-select-symbolic"));
        }
        let (d2, on) = (d.clone(), on.clone());
        r.connect_activated(move |_| {
            d2.close();
            on(v.clone());
        });
        list.append(&r);
    }
    d.present(Some(parent));
    d
}

/// A dialog with one text field (TextInputDialog).
pub fn text_input_dialog(parent: &impl IsA<gtk::Widget>, title: &str, field: &str, confirm_label: &str, initial: &str, on: impl Fn(String) + 'static) {
    let e = adw::EntryRow::builder().title(field).text(initial).activates_default(true).build();
    crate::ui::hint::fits(&e);
    let lb = gtk::ListBox::builder().css_classes(["boxed-list"]).selection_mode(gtk::SelectionMode::None).build();
    lb.append(&e);
    let d = adw::AlertDialog::new(Some(title), None);
    d.set_extra_child(Some(&lb));
    d.add_responses(&[("cancel", t("Cancel")), ("ok", confirm_label)]);
    d.connect_map(|d| whole_buttons(d.upcast_ref()));
    d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("ok"));
    d.set_close_response("cancel");
    d.connect_response(None, move |_, r| {
        if r == "ok" {
            on(e.text().to_string());
        }
    });
    d.present(Some(parent));
    lb.grab_focus();
}

/// A section label (SectionLabel): the system monospace font, upper case, muted.
pub fn ctrl_label(text: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(text.to_uppercase()).xalign(0.0).css_classes(["ctrl-label"]).build();
    l.set_wrap(true);
    // Also within a word that alone is wider than the page (large text); else it breaks between words.
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    l
}

pub fn icon(name: &str, size: i32, classes: &[&str]) -> gtk::Image {
    let i = gtk::Image::from_icon_name(name);
    i.set_pixel_size(size);
    for c in classes {
        i.add_css_class(c);
    }
    i
}

/// A square icon button (CtrlSquareButton): 44 px, a hairline border, a tooltip.
pub fn square_button(icon_name: &str, tooltip: &str, on: impl Fn() + 'static) -> gtk::Button {
    let b = gtk::Button::builder().icon_name(icon_name).tooltip_text(tooltip).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    b.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    b.connect_clicked(move |_| on());
    b
}

/// A full-width button with an icon and a label: [accent] for the main action, else outlined.
pub fn wide_button(icon_name: &str, text: &str, accent: bool, on: impl Fn() + 'static) -> gtk::Button {
    let content = adw::ButtonContent::builder().icon_name(icon_name).label(text).build();
    let b = gtk::Button::builder().child(&content).css_classes([if accent { "accent-button" } else { "outline-button" }]).build();
    crate::ui::fit::button(&b);
    b.connect_clicked(move |_| on());
    b
}

/// A small, muted note under a form (FieldNote).
pub fn note(text: &str) -> gtk::Label {
    let l = label(text, &["dim-label", "caption"]);
    l.set_margin_start(4);
    l.set_margin_end(4);
    l
}

// ---------- RideCtrl screens ----------

/// The title of a top bar: up to three lines at large text, two else, then "…". A word that alone is wider than the room
/// the buttons leave gets smaller letters first, and breaks only when they'd be too small. `bar`: what stands in the bar.
pub fn title_fits(title: &gtk::Label, bar: &adw::HeaderBar) {
    fn fit(l: &gtk::Label, room: i32) {
        use gtk::pango::{AttrFloat, AttrList, EllipsizeMode, WrapMode};
        l.set_attributes(None);
        if room <= 0 {
            return;
        }
        l.set_lines(if gtk::Settings::default().is_some_and(|s| s.gtk_xft_dpi() > 98304) { 3 } else { 2 });
        l.set_ellipsize(EllipsizeMode::None);
        l.set_wrap_mode(WrapMode::Word);
        let mut scale = 1.0;
        for _ in 0..3 {
            let word = l.measure(gtk::Orientation::Horizontal, -1).0;
            if word <= room {
                break;
            }
            scale = f64::max(scale * room as f64 / word as f64 * 0.98, 0.65);
            let small = AttrList::new();
            small.insert(AttrFloat::new_scale(scale));
            l.set_attributes(Some(&small));
        }
        l.set_wrap_mode(WrapMode::WordChar);
        l.set_ellipsize(EllipsizeMode::End);
    }
    // (The bar's own padding, and the gaps between what stands in it.)
    fn beside(l: &gtk::Label, bar: &adw::HeaderBar) -> i32 {
        fn walk(w: &gtk::Widget, title: &gtk::Widget) -> i32 {
            if w == title || !w.is_visible() {
                return 0;
            }
            if w.is::<gtk::Button>() || w.is::<gtk::MenuButton>() {
                return w.measure(gtk::Orientation::Horizontal, -1).1 + 7;
            }
            let (mut sum, mut c) = (0, w.first_child());
            while let Some(x) = c {
                sum += walk(&x, title);
                c = x.next_sibling();
            }
            sum
        }
        walk(bar.upcast_ref(), l.upcast_ref()) + 40
    }
    let b = bar.downgrade();
    let again = move |l: &gtk::Label, width: i32| {
        if let Some(b) = b.upgrade().filter(|_| width > 0) {
            fit(l, width - beside(l, &b));
        }
    };
    let b2 = again.clone();
    crate::ui::fit::when_sized(title, move |l, width| again(l, width));
    title.connect_label_notify(move |l| {
        if l.is_mapped() {
            b2(l, l.root().map_or(0, |r| r.width()));
        }
    });
}

/// A sub screen's top bar (ScreenTopBar): a 44 square back button with a thin edge, then the title
/// on the left (titleLarge), and square actions on the right (pack_end).
#[derive(Clone)]
pub struct BackBar {
    pub hb: adw::HeaderBar,
    title: gtk::Label,
}

impl BackBar {
    pub fn new(title: &str) -> BackBar {
        Self::with_icon(title, "go-previous-symbolic", t("Back"))
    }

    pub fn with_icon(title: &str, icon_name: &str, tooltip: &str) -> BackBar {
        let hb = adw::HeaderBar::builder().show_back_button(false).show_start_title_buttons(false).show_end_title_buttons(false).css_classes(["ctrl-backbar"]).build();
        hb.set_title_widget(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
        let back = gtk::Button::builder().icon_name(icon_name).tooltip_text(tooltip).css_classes(["square-button"]).valign(gtk::Align::Center).action_name("navigation.pop").build();
        back.update_property(&[gtk::accessible::Property::Label(tooltip)]);
        hb.pack_start(&back);
        let tl = gtk::Label::builder().xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).natural_wrap_mode(gtk::NaturalWrapMode::None).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["back-title"]).valign(gtk::Align::Center).build();
        hb.pack_start(&crate::ui::title_slot::Slot::around(&tl));
        title_fits(&tl, &hb);
        let me = BackBar { hb, title: tl };
        me.set_title(title);
        me
    }

    pub fn set_title(&self, text: &str) {
        self.title.set_label(text);
        self.title.set_visible(!text.is_empty());
    }

    pub fn pack_end(&self, w: &impl IsA<gtk::Widget>) {
        self.hb.pack_end(w);
    }
}

/// A pushed screen (ScreenTopBar): back button, title, square action buttons on the right.
pub fn sub_page(title: &str, tag: &str, content: &impl IsA<gtk::Widget>, actions: Vec<gtk::Widget>) -> adw::NavigationPage {
    let tv = adw::ToolbarView::new();
    let bar = BackBar::new(title);
    for a in actions.into_iter().rev() {
        bar.pack_end(&a);
    }
    tv.add_top_bar(&bar.hb);
    tv.set_content(Some(content));
    adw::NavigationPage::builder().title(title).tag(tag).child(&tv).build()
}

/// A card (CtrlCard): a solid block in the surface tone, 28 px corners (Island).
pub fn card() -> gtk::Box {
    let b = vbox(6);
    b.add_css_class("ctrl-card");
    b
}

/// A card that opens something when tapped.
pub fn card_button(content: &impl IsA<gtk::Widget>, on: impl Fn() + 'static) -> gtk::Button {
    let b = gtk::Button::builder().child(content).css_classes(["ctrl-card", "card-button"]).build();
    b.connect_clicked(move |_| on());
    b
}

/// A small stat (StatTile): mono label above a value, with an optional line under it.
pub fn stat_tile(label_text: &str, value: &str, sub: Option<&str>) -> gtk::Box {
    let c = card();
    c.add_css_class("stat-tile");
    c.set_hexpand(true);
    let l = ctrl_label(label_text);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    c.append(&l);
    // A tile too narrow for "5.23 L/100 km" wraps before the unit, never leaving "km" alone below.
    let value = value.replace("L/100 km", "L/\u{2060}100\u{a0}km");
    // "13.8 kWh/100 km" gets smaller letters: at the usual size its "km" would sit alone below.
    let value = value.replace("kWh/100 km", "kWh/\u{2060}100\u{a0}km");
    let classes: &[&str] = if value.contains("kWh/") { &["stat-value", "long"] } else { &["stat-value"] };
    let v = gtk::Label::builder().label(&value).xalign(0.0).css_classes(classes).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build();
    c.append(&v);
    if let Some(s) = sub {
        c.append(&gtk::Label::builder().label(s).xalign(0.0).css_classes(["mono", "dim-label"]).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build());
    }
    c
}

/// Two stat tiles side by side (StatRow).
pub fn stat_row(a: gtk::Box, b: gtk::Box) -> gtk::Box {
    side_by_side(&a, &b)
}

/// Two equal halves side by side; one under the other when the text is large.
pub fn side_by_side(a: &impl IsA<gtk::Widget>, b: &impl IsA<gtk::Widget>) -> gtk::Box {
    let r = hbox(10);
    r.append(a);
    r.append(b);
    if let Some(s) = gtk::Settings::default() {
        s.bind_property("gtk-xft-dpi", &r, "homogeneous").transform_to(move |_, d: i32| Some(!large(d))).sync_create().build();
    }
    stack_when_large(&r);
    r
}

fn large(dpi: i32) -> bool {
    dpi as f64 > 1.5 * 98304.0
}

/// What is in the row stands one under the other when the text is large.
pub fn stack_when_large(r: &gtk::Box) {
    if let Some(s) = gtk::Settings::default() {
        s.bind_property("gtk-xft-dpi", r, "orientation").transform_to(move |_, d: i32| Some(if large(d) { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal })).sync_create().build();
    }
}

/// A short text beside another one goes on in a second line in large text only. Else it is one whole
/// line: GTK gives spaced-out letters slightly too little width, and a text that may wrap then breaks.
pub fn wrap_when_large(l: &gtk::Label) {
    use gtk::pango::EllipsizeMode as E;
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    if let Some(s) = gtk::Settings::default() {
        s.bind_property("gtk-xft-dpi", l, "wrap").transform_to(move |_, d: i32| Some(large(d))).sync_create().build();
        s.bind_property("gtk-xft-dpi", l, "ellipsize").transform_to(move |_, d: i32| Some(if large(d) { E::End } else { E::None })).sync_create().build();
    }
}

/// Mono status text with its square (StatusTag); [kind] is "", "warning", "error" or "inactive".
pub fn status_tag(text: &str, kind: &str) -> gtk::Box {
    let b = hbox(8);
    b.set_valign(gtk::Align::Center);
    b.add_css_class("status-tag");
    if !kind.is_empty() {
        b.add_css_class(kind);
    }
    b.append(&gtk::Label::builder().label(text.to_uppercase()).css_classes(["mono-strong", "status-text"]).build());
    let dot = gtk::Box::builder().css_classes(["status-dot"]).valign(gtk::Align::Center).build();
    b.append(&dot);
    b
}

/// OK / soon / overdue as a tag (DueTag).
pub fn due_tag(state: crate::data::stats::DueState) -> gtk::Box {
    use crate::data::stats::DueState;
    match state {
        DueState::Ok => status_tag(t("OK"), ""),
        DueState::Soon => status_tag(t("Soon"), "warning"),
        DueState::Overdue => status_tag(t("Overdue"), "error"),
        DueState::Unknown => status_tag(t("No interval"), "inactive"),
    }
}

/// A row in a log list (EntryRow): title and details on the left, a value on the right.
pub fn entry_row(title: &str, subtitle: Option<&str>, value: Option<&str>, trailing: Option<gtk::Widget>, on: Option<Box<dyn Fn()>>) -> adw::ActionRow {
    let r = row(title, subtitle, None);
    if let Some(v) = value.filter(|v| !v.is_empty()) {
        r.add_suffix(&gtk::Label::builder().label(v).justify(gtk::Justification::Right).xalign(1.0).css_classes(["row-value"]).build());
    }
    let chevron = trailing.is_none() && value.is_none();
    if let Some(t) = trailing {
        r.add_suffix(&t);
    }
    if let Some(on) = on {
        r.set_activatable(true);
        if chevron {
            r.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        }
        r.connect_activated(move |_| on());
    }
    r
}

/// A boxed list of rows (Group), with an optional mono heading above and a note below.
pub fn list_group(title: Option<&str>, footer: Option<&str>) -> (gtk::Box, gtk::ListBox) {
    let b = vbox(8);
    if let Some(tl) = title {
        let l = ctrl_label(tl);
        l.set_margin_start(16);
        l.set_margin_top(10);
        b.append(&l);
    }
    let lb = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    b.append(&lb);
    if let Some(f) = footer {
        let n = note(f);
        n.set_margin_start(16);
        b.append(&n);
    }
    (b, lb)
}

/// The hero card (CtrlHeroCard): a mono label row on top ([label] left, [meta] right) and big content.
pub fn hero_card(label_text: &str, meta: Option<&str>, content: &impl IsA<gtk::Widget>) -> gtk::Box {
    let b = vbox(12);
    b.add_css_class("hero-card");
    let top = hbox(8);
    // (Large text: the plate stands under the name.)
    stack_when_large(&top);
    let l = gtk::Label::builder().label(label_text.to_uppercase()).xalign(0.0).hexpand(true).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["mono-strong"]).build();
    top.append(&l);
    if let Some(m) = meta {
        let l = gtk::Label::builder().label(m.to_uppercase()).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).valign(gtk::Align::Start).css_classes(["mono-strong"]).build();
        // (The field of the plate takes any text: a long one mustn't make the page wider than the window.)
        if m.chars().count() <= 18 {
            wrap_when_large(&l);
        }
        top.append(&l);
    }
    b.append(&top);
    b.append(content);
    b
}

/// A big readout number (CtrlType.Readout).
pub fn readout(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).xalign(0.0).css_classes(["readout"]).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build()
}

/// A page body: a clamped scrolling column. [build] fills it, and runs again when the logs or
/// settings change (keeping the scroll position).
pub fn live_column(build: impl Fn(&gtk::Box) + 'static) -> gtk::ScrolledWindow {
    let col = column();
    build(&col);
    let sc = scrolled(&col);
    let build = std::rc::Rc::new(build);
    for e in [crate::events::Event::Data, crate::events::Event::Settings, crate::events::Event::Backup] {
        let (c, s, b) = (col.clone(), sc.clone(), build.clone());
        crate::events::on(e, &col, move || {
            let v = s.vadjustment().value();
            clear(&c);
            b(&c);
            let s2 = s.clone();
            glib::idle_add_local_once(move || s2.vadjustment().set_value(v));
        });
    }
    sc
}

/// A button with an icon and a label in the outline style (CtrlSecondaryButton).
pub fn secondary_button(text: &str, on: impl Fn() + 'static) -> gtk::Button {
    let b = gtk::Button::builder().label(text).css_classes(["outline-button"]).build();
    b.connect_clicked(move |_| on());
    b
}

/// A text view without a scroller of its own only knows its own lines: while you type past the edge, its page stays where it
/// is and you no longer see what you write. So after each change you make, the page follows the line with the cursor, if that
/// is out of sight or under the floating tab bar.
pub fn follows_cursor(view: &gtk::TextView) {
    use gtk::prelude::*;
    let (view, asked) = (view.downgrade(), std::rc::Rc::new(std::cell::Cell::new(false)));
    let Some(buffer) = view.upgrade().map(|v| v.buffer()) else { return };
    // (Typing, Enter, deleting and pasting; not a text the app puts in.)
    buffer.connect_end_user_action(move |_| {
        let Some(v) = view.upgrade().filter(|v| v.has_focus() && !asked.replace(true)) else { return };
        // The text, and with it the page, gets its new height in the frames after this.
        let (asked, height, frames) = (asked.clone(), std::cell::Cell::new(-1.0), std::cell::Cell::new(0));
        v.add_tick_callback(move |v, _| {
            frames.set(frames.get() + 1);
            let page = v.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>();
            let upper = page.as_ref().map_or(0.0, |p| p.vadjustment().upper());
            if frames.get() < 3 || (height.replace(upper) != upper && frames.get() < 12) {
                return gtk::glib::ControlFlow::Continue;
            }
            asked.set(false);
            if let Some(page) = page {
                line_in_sight(v, &page);
            }
            gtk::glib::ControlFlow::Break
        });
    });
}

fn line_in_sight(v: &gtk::TextView, page: &gtk::ScrolledWindow) {
    use gtk::prelude::*;
    let line = v.cursor_locations(None).0;
    let (x, y) = v.buffer_to_window_coords(gtk::TextWindowType::Widget, line.x(), line.y());
    let at = |w: &gtk::Widget, x: i32, y: i32| v.compute_point(w, &gtk::graphene::Point::new(x as f32, y as f32));
    let Some(top) = at(page.upcast_ref(), x, y).map(|p| f64::from(p.y())) else { return };
    let (a, bottom) = (page.vadjustment(), top + f64::from(line.height()));
    let room = a.page_size();
    // The tab bar lies over the middle of the end of the page.
    let covered = || {
        let root = v.root()?.upcast::<gtk::Widget>();
        let p = at(&root, v.width() / 2, y + line.height() / 2)?;
        let on = root.pick(f64::from(p.x()), f64::from(p.y()), gtk::PickFlags::INSENSITIVE)?;
        Some(on != *v.upcast_ref::<gtk::Widget>() && !on.is_ancestor(v) && !v.is_ancestor(&on))
    };
    let by = if top < 0.0 {
        top - 8.0
    } else if bottom > room {
        bottom + 8.0 - room
    } else if top > room / 2.0 && covered().unwrap_or(false) {
        (bottom + 96.0 - room).clamp(0.0, top)
    } else {
        return;
    };
    a.set_value(a.value() + by);
}
