// SPDX-License-Identifier: GPL-3.0-only
//! Taking a photo (Android hands this to the camera app): a live preview and a shutter button.
//! The picture is turned upright, downscaled and stored like a picked one.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use gtk::glib;

use crate::camera::{self, Camera};
use crate::data::photos::{self, Rgba};
use crate::i18n::t;
use crate::rt;
use crate::ui::widgets::*;
use crate::ui::window::Window;

pub fn take(win: &Window, on: impl Fn(String) + 'static) {
    let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Contain).can_shrink(true).vexpand(true).hexpand(true).build();
    let overlay = gtk::Overlay::new();
    overlay.add_css_class("camera-view");
    overlay.set_child(Some(&pic));
    let shutter = gtk::Button::builder().icon_name("camera-photo-symbolic").tooltip_text(t("Camera")).css_classes(["shutter"]).halign(gtk::Align::Center).valign(gtk::Align::End).margin_bottom(28).build();
    overlay.add_overlay(&shutter);
    let page = sub_page(t("Camera"), "camera", &overlay, vec![]);
    let cam: Rc<RefCell<Option<Camera>>> = Rc::new(RefCell::new(None));
    let (tx, rx) = async_channel::bounded::<Arc<Rgba>>(1);
    {
        let pic = pic.clone();
        glib::spawn_future_local(async move {
            while let Ok(img) = rx.recv().await {
                pic.set_paintable(Some(&photos::rgba_texture(&img)));
            }
        });
    }
    match camera::start(1920, 1080, move |f| {
        let _ = tx.try_send(f);
    }) {
        Some(c) => {
            cam.replace(Some(c));
        }
        None => {
            shutter.set_visible(false);
            let msg = message_view("camera-disabled-symbolic", t("No camera found"), Some(t("Use Gallery to add a picture you already have.")), None);
            overlay.add_overlay(&msg);
        }
    }
    let on = Rc::new(on);
    {
        let (cam, w) = (cam.clone(), win.clone());
        shutter.connect_clicked(move |b| {
            let Some(frame) = cam.borrow().as_ref().and_then(|c| c.latest.lock().ok().and_then(|l| l.clone())) else { return };
            b.set_sensitive(false);
            // The preview stops; the picture is stored.
            cam.replace(None);
            let (w2, on) = (w.clone(), on.clone());
            rt::spawn(
                move || {
                    let img = Rgba { w: frame.w, h: frame.h, px: frame.px.clone() };
                    photos::import_rgba(img)
                },
                move |name| {
                    w2.pop();
                    match name {
                        Some(n) => on(n),
                        None => w2.toast(t("Couldn't save the photo")),
                    }
                },
            );
        });
    }
    // The camera stops when the page goes.
    page.connect_hidden(move |_| {
        cam.replace(None);
    });
    win.push(&page);
}
