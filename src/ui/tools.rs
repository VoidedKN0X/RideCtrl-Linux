// SPDX-License-Identifier: GPL-3.0-only
//! The Tools tab (ToolsScreen.kt): the premix calculator, the shared parts inventory and backup.

use adw::prelude::*;

use crate::data::store;
use crate::i18n::{f, t};
use crate::ui::widgets::*;
use crate::ui::window::Window;

pub fn view(win: &Window) -> gtk::Widget {
    let w = win.clone();
    live_column(move |col| {
        let data = store::data();
        col.append(&crate::ui::home::tab_title(t("Tools"), None));
        let inner = vbox(4);
        inner.append(&gtk::Label::builder().label(t("Fuel ⇄ oil")).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["title-1"]).build());
        inner.append(&label(t("Big numbers for the pump, and the reverse: how much fuel the oil you have is good for."), &[]));
        let hero = hero_card(t("Premix calculator"), Some("25 · 32 · 40 · 50"), &inner);
        let w2 = w.clone();
        let b = gtk::Button::builder().child(&hero).css_classes(["flat", "hero-button"]).build();
        b.connect_clicked(move |_| w2.push(&crate::ui::fuel::premix_page(&w2, None)));
        col.append(&b);
        let low = data.parts.iter().filter(|p| p.is_low()).count();
        let (g, lb) = list_group(None, None);
        let w2 = w.clone();
        let sub = if low > 0 { f("{count} low on stock", &[("count", &low)]) } else { f("{count} parts", &[("count", &data.parts.len())]) };
        lb.append(&nav_row(t("Parts inventory"), Some(&sub), Some("package-x-generic-symbolic"), move || w2.push(&crate::ui::parts::parts_page(&w2))));
        let w2 = w.clone();
        lb.append(&nav_row(t("Backup and export"), Some(t("One file with every log and photo, or CSV for spreadsheets")), Some("document-save-symbolic"), move || w2.push(&crate::ui::backup::page(&w2))));
        col.append(&g);
    })
    .upcast()
}
