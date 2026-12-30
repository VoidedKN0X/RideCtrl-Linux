// SPDX-License-Identifier: GPL-3.0-only
//! Photos on screen (PhotoThumb, PhotoViewer, the photo picker): thumbnails decoded off the main
//! thread, a full-screen viewer with Delete, and picking pictures with the file chooser.

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::data::photos;
use crate::i18n::t;
use crate::rt;
use crate::ui::widgets::*;
use crate::ui::window::Window;

/// A square thumbnail of a stored photo; [on] makes it tappable.
pub fn thumb(name: &str, size: i32, on: Option<Box<dyn Fn()>>) -> gtk::Widget {
    let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).can_shrink(true).build();
    pic.set_size_request(size, size);
    let frame = gtk::Box::builder().css_classes(["photo-thumb"]).overflow(gtk::Overflow::Hidden).halign(gtk::Align::Start).valign(gtk::Align::Center).build();
    frame.set_size_request(size, size);
    frame.append(&pic);
    let max = if size <= 120 { 256 } else { 1024 };
    if let Some(t) = photos::cached(name, max) {
        pic.set_paintable(Some(&t));
    } else {
        let n = name.to_string();
        let p = pic.clone();
        rt::spawn(move || photos::thumbnail(&n, max), move |t: Option<gdk::Texture>| {
            if let Some(t) = t {
                p.set_paintable(Some(&t));
            }
        });
    }
    match on {
        Some(on) => {
            let b = gtk::Button::builder().child(&frame).css_classes(["flat", "thumb-button"]).valign(gtk::Align::Center).build();
            b.connect_clicked(move |_| on());
            b.upcast()
        }
        None => frame.upcast(),
    }
}

/// A photo shown full screen, with Delete when [on_delete] is given.
pub fn viewer(win: &Window, name: &str, on_delete: Option<Box<dyn Fn()>>) {
    let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Contain).can_shrink(true).vexpand(true).hexpand(true).build();
    let n = name.to_string();
    let p = pic.clone();
    rt::spawn(move || photos::thumbnail(&n, photos::MAX_SIDE), move |t: Option<gdk::Texture>| {
        if let Some(t) = t {
            p.set_paintable(Some(&t));
        }
    });
    let tv = adw::ToolbarView::new();
    tv.add_css_class("photo-viewer");
    let hb = adw::HeaderBar::builder().show_title(false).build();
    let d = adw::Dialog::builder().child(&tv).content_width(1000).content_height(1400).build();
    if let Some(del) = on_delete {
        let d2 = d.clone();
        let b = square_button("user-trash-symbolic", t("Delete"), move || {
            d2.close();
            del();
        });
        b.add_css_class("danger-icon");
        hb.pack_end(&b);
    }
    tv.add_top_bar(&hb);
    tv.set_content(Some(&pic));
    d.present(Some(win.widget()));
}

/// Picks a picture with the file chooser and copies it in; [on] gets the stored photo's name.
pub fn pick(win: &Window, on: impl Fn(String) + 'static) {
    crate::data::lock::expect_return();
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(t("Photos")));
    filter.add_mime_type("image/jpeg");
    filter.add_mime_type("image/png");
    filter.add_mime_type("image/tiff");
    filter.add_mime_type("image/webp");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let fd = gtk::FileDialog::builder().title(t("Gallery")).filters(&filters).default_filter(&filter).modal(true).build();
    if let Some(dir) = glib::user_special_dir(glib::UserDirectory::Pictures) {
        fd.set_initial_folder(Some(&gio::File::for_path(dir)));
    }
    let w = win.clone();
    fd.open(Some(win.widget()), gio::Cancellable::NONE, move |r| {
        let Ok(file) = r else { return };
        let Some(path) = file.path() else { return };
        let w2 = w.clone();
        rt::spawn(move || photos::import_file(&path).ok_or_else(|| crate::picsize::file_jpeg_xl(&path)), move |name| match name {
            Ok(n) => on(n),
            Err(true) => w2.toast(t("JPEG XL pictures can't be shown")),
            Err(false) => w2.toast(t("Couldn't read that picture")),
        });
    });
}
