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
use crate::ui::in_front;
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
        // (Weakly: the picture's own watcher holds the other end of this channel.)
        let pic = pic.downgrade();
        glib::spawn_future_local(async move {
            while let Ok(img) = rx.recv().await {
                let Some(pic) = pic.upgrade() else { break };
                pic.set_paintable(Some(&photos::rgba_texture(&img)));
            }
        });
    }
    // The camera runs only while the page is on screen and the window in front: not behind the app lock
    // (which isn't a page: "hidden" doesn't come), nor behind another app.
    let over = Rc::new(Cell::new(false));
    let run = {
        let (cam, over, shutter, overlay) = (cam.clone(), over.clone(), shutter.downgrade(), overlay.downgrade());
        move |on: bool| {
            let (Some(shutter), Some(overlay)) = (shutter.upgrade(), overlay.upgrade()) else { return };
            if over.get() || !on {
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
        }
    };
    in_front::watch(&pic, run);
    // Test builds say when the page is really gone, not only closed.
    #[cfg(feature = "testhooks")]
    pic.add_weak_ref_notify_local(|| eprintln!("TEST camera page: freed"));
    let on = Rc::new(on);
    {
        let (cam, w, over, page) = (cam.clone(), win.clone(), over.clone(), page.downgrade());
        shutter.connect_clicked(move |b| {
            let Some(frame) = cam.borrow().as_ref().and_then(|c| c.latest.lock().ok().and_then(|l| l.clone())) else { return };
            b.set_sensitive(false);
            // The preview stops; the picture is stored.
            over.set(true);
            cam.replace(None);
            let (w2, on, page) = (w.clone(), on.clone(), page.clone());
            rt::spawn(
                move || {
                    let img = Rgba { w: frame.w, h: frame.h, px: frame.px.clone() };
                    photos::import_rgba(img)
                },
                move |name| {
                    // (Not when it was left meanwhile: that would close the page behind it.)
                    if page.upgrade().is_some_and(|p| w2.nav().visible_page().as_ref() == Some(&p)) {
                        w2.pop();
                    }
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
        over.set(true);
        cam.replace(None);
    });
    win.push(&page);
}
