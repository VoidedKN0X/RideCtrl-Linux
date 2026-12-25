// SPDX-License-Identifier: GPL-3.0-only
//! Taking a photo (Android hands this to the camera app): a live preview and a shutter button.
//! The picture is turned upright, downscaled and stored like a picked one.

use std::cell::{Cell, RefCell};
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
    // The camera runs only while the page is on screen and the window in front: not behind the app lock
    // (which isn't a page: "hidden" doesn't come), nor behind another app.
    let over = Rc::new(Cell::new(false));
    let run: Rc<dyn Fn()> = {
        let (cam, over, w, pic, shutter, overlay) = (cam.clone(), over.clone(), win.widget().downgrade(), pic.downgrade(), shutter.downgrade(), overlay.downgrade());
        Rc::new(move || {
            let (Some(w), Some(pic), Some(shutter), Some(overlay)) = (w.upgrade(), pic.upgrade(), shutter.upgrade(), overlay.upgrade()) else { return };
            if over.get() || !pic.is_mapped() || !w.is_active() {
                cam.replace(None);
                return;
            }
            if cam.borrow().is_some() {
                return;
            }
            let tx = tx.clone();
            match camera::start(1920, 1080, move |f| {
                let _ = tx.try_send(f);
            }) {
                Some(c) => {
                    cam.replace(Some(c));
                }
                None => {
                    over.set(true);
                    shutter.set_visible(false);
                    let msg = message_view("camera-disabled-symbolic", t("No camera found"), Some(t("Use Gallery to add a picture you already have.")), None);
                    overlay.add_overlay(&msg);
                }
            }
        })
    };
    let r = run.clone();
    pic.connect_map(move |_| r());
    let r = run.clone();
    pic.connect_unmap(move |_| r());
    let r = run.clone();
    let active = RefCell::new(Some(win.widget().connect_is_active_notify(move |_| r())));
    let on = Rc::new(on);
    {
        let (cam, w, over) = (cam.clone(), win.clone(), over.clone());
        shutter.connect_clicked(move |b| {
            let Some(frame) = cam.borrow().as_ref().and_then(|c| c.latest.lock().ok().and_then(|l| l.clone())) else { return };
            b.set_sensitive(false);
            // The preview stops; the picture is stored.
            over.set(true);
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
    let w = win.widget().downgrade();
    page.connect_hidden(move |_| {
        over.set(true);
        cam.replace(None);
        if let (Some(w), Some(id)) = (w.upgrade(), active.borrow_mut().take()) {
            w.disconnect(id);
        }
    });
    win.push(&page);
}
