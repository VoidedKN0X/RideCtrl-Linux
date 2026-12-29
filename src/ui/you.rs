// SPDX-License-Identifier: GPL-3.0-only
//! You (YouScreen.kt), opened from the profile picture on the Garage and Tools tabs. RideCtrl has
//! no accounts, so the card at the top is this phone. Then Backup and Settings, and the About
//! section every Ctrl app ends with.

use adw::prelude::*;

use crate::i18n::{f, t};
use crate::ui::widgets::*;
use crate::ui::window::Window;

const SPONSOR_URL: &str = "https://github.com/sponsors/VoidedKN0X";
const REPO_URL: &str = "https://github.com/VoidedKN0X/RideCtrl-Linux";
const ISSUES_URL: &str = "https://github.com/VoidedKN0X/RideCtrl-Linux/issues";
const LICENCE_URL: &str = "https://www.gnu.org/licenses/gpl-3.0.html";

/// For checking screens on a device (RIDECTRL_PAGE): you, settings, backup, premix, economy,
/// parts, lockon, and vehicle:<n>, fuel:<n>, maintenance:<n>, … for the n-th vehicle.
pub fn open_named(w: &Window, name: &str) {
    let data = crate::data::store::data();
    let nth = |s: &str| data.vehicles.get(s.parse::<usize>().unwrap_or(0)).map(|v| v.id.clone());
    match name {
        "you" => w.push(&page(w)),
        "toast" => w.toast("A message that is long enough to wrap over two lines"),
        "settings" => w.push(&crate::ui::settings::page(w)),
        "backup" => w.push(&crate::ui::backup::page(w)),
        "premix" => w.push(&crate::ui::fuel::premix_page(w, None)),
        "economy" => w.push(&crate::ui::fuel::economy_page(w)),
        "parts" => w.push(&crate::ui::parts::parts_page(w)),
        "lockon" => crate::ui::lock::enable(w),
        "lockoff" => crate::ui::lock::disable(w),
        "camera" => {
            let w2 = w.clone();
            crate::ui::camera::take(w, move |n| w2.toast(&n));
        }
        "addvehicle" => crate::ui::garage::vehicle_edit(w, None),
        n => {
            let Some((what, i)) = n.split_once(':') else { return };
            let Some(id) = nth(i) else { return };
            match what {
                "vehicle" => w.push(&crate::ui::garage::vehicle_page(w, &id)),
                "editvehicle" => crate::ui::garage::vehicle_edit(w, Some(&id)),
                "fuel" => w.push(&crate::ui::fuel::page(w, &id)),
                "addfuel" => crate::ui::fuel::edit(w, &id, None),
                "maintenance" => w.push(&crate::ui::maintenance::page(w, &id)),
                "service" => crate::ui::maintenance::service_edit(w, &id, None, None),
                "mods" => w.push(&crate::ui::parts::mods_page(w, &id)),
                "specs" => w.push(&crate::ui::parts::specs_page(w, &id)),
                "temps" => w.push(&crate::ui::logs::temps_page(w, &id)),
                "odometer" => w.push(&crate::ui::logs::odometer_page(w, &id)),
                "docs" => w.push(&crate::ui::logs::docs_page(w, &id)),
                "notes" => w.push(&crate::ui::logs::notes_page(w, &id)),
                "costs" => w.push(&crate::ui::logs::costs_page(w, &id)),
                "jetting" => w.push(&crate::ui::ridelogs::jetting_page(w, &id)),
                "tyres" => w.push(&crate::ui::ridelogs::tyres_page(w, &id)),
                "checklist" => w.push(&crate::ui::ridelogs::checklist_page(w, &id)),
                "checklistedit" => w.push(&crate::ui::ridelogs::checklist_edit_page(w, &id)),
                _ => {}
            }
        }
    }
}

fn device_name() -> String {
    // The phone's name as the system knows it (hostnamectl's pretty name), else its model.
    let pretty = std::fs::read_to_string("/etc/machine-info").ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("PRETTY_HOSTNAME=").map(|v| v.trim_matches('"').to_string())));
    let model = std::fs::read_to_string("/proc/device-tree/model").ok().map(|s| s.trim_matches(char::from(0)).trim().to_string());
    pretty.filter(|s| !s.is_empty()).or(model.filter(|s| !s.is_empty())).unwrap_or_else(|| t("This phone").to_string())
}

pub fn page(win: &Window) -> adw::NavigationPage {
    let col = column();
    let card = hbox(16);
    card.set_margin_top(10);
    card.set_margin_bottom(14);
    card.set_margin_start(4);
    let tile = gtk::Box::builder().css_classes(["avatar-tile"]).hexpand(false).valign(gtk::Align::Center).build();
    let i = icon("phone-symbolic", 30, &[]);
    i.set_hexpand(true);
    tile.append(&i);
    card.append(&tile);
    let who = vbox(4);
    who.set_valign(gtk::Align::Center);
    who.append(&gtk::Label::builder().label(device_name()).xalign(0.0).wrap(true).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["title-2"]).build());
    who.append(&label(t("Offline · everything stays on this phone"), &["mono", "dim-label"]));
    card.append(&who);
    col.append(&card);

    let g = group(Some(t("App")), None);
    let w = win.clone();
    g.add(&nav_row(t("Backup and export"), Some(t("One file with every log and photo, or CSV for spreadsheets")), Some("document-save-symbolic"), move || w.push(&crate::ui::backup::page(&w))));
    let w = win.clone();
    g.add(&nav_row(t("Settings"), Some(t("Privacy, reminders, units and currency")), Some("emblem-system-symbolic"), move || w.push(&crate::ui::settings::page(&w))));
    col.append(&g);

    let g = group(Some(t("About")), None);
    let w = win.clone();
    g.add(&nav_row(t("Report a bug"), Some(t("Found a problem or have an idea? Open an issue on GitHub")), Some("ridectrl-bug-symbolic"), move || open_uri(w.widget(), ISSUES_URL)));
    let w = win.clone();
    g.add(&nav_row(t("Source code"), Some("github.com/VoidedKN0X/RideCtrl-Linux"), Some("ridectrl-code-symbolic"), move || open_uri(w.widget(), REPO_URL)));
    let w = win.clone();
    let lic = action_row(t("Licence"), Some(t("GNU General Public License v3.0")), Some("ridectrl-gavel-symbolic"), move || open_uri(w.widget(), LICENCE_URL));
    lic.add_suffix(&gtk::Label::builder().label("GPL-3.0").css_classes(["mono", "dim-label"]).build());
    g.add(&lic);
    col.append(&g);

    let foot = vbox(12);
    foot.set_margin_top(18);
    let w = win.clone();
    foot.append(&wide_button("ridectrl-heart-symbolic", t("Support RideCtrl"), true, move || open_uri(w.widget(), SPONSOR_URL)));
    foot.append(&gtk::Label::builder().label(t("Google-free · Telemetry-free · arm64").to_uppercase()).justify(gtk::Justification::Center).wrap(true).css_classes(["footer-badges"]).build());
    foot.append(&gtk::Label::builder().label(f("RideCtrl {version} · VKNXWorks", &[("version", &env!("CARGO_PKG_VERSION"))])).justify(gtk::Justification::Center).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["mono", "dim-label"]).build());
    col.append(&foot);

    // A close button and a mono PROFILE label, like every Ctrl app's profile page.
    let tv = adw::ToolbarView::new();
    let bar = BackBar::with_icon("", "window-close-symbolic", t("Close"));
    let head = ctrl_label(t("Profile"));
    head.set_xalign(0.5);
    // (One word: whole, never broken beside the button.)
    head.set_wrap(false);
    bar.hb.set_title_widget(Some(&head));
    tv.add_top_bar(&bar.hb);
    tv.set_content(Some(&scrolled(&col)));
    adw::NavigationPage::builder().title(t("You")).child(&tv).build()
}
