// SPDX-License-Identifier: GPL-3.0-only
//! The application object, and notifications through it.

use std::cell::RefCell;

use gtk::{gio, glib};
use gtk::prelude::*;

thread_local! {
    static APP: RefCell<Option<adw::Application>> = const { RefCell::new(None) };
    static FEEDBACK: RefCell<Option<gio::DBusProxy>> = const { RefCell::new(None) };
}

pub fn set(app: &adw::Application) {
    APP.with(|a| a.replace(Some(app.clone())));
}

pub fn get() -> Option<adw::Application> {
    APP.with(|a| a.borrow().clone())
}

/// Through NtfyCtrl when it does the background work (a tap then reaches RideCtrl even after the
/// process that sent it has ended); otherwise the system's own way, as before.
pub fn notify(id: &str, n: &mut crate::ntfyctrl::Note) {
    if let Some(app) = get() {
        n.set_icon(&gio::ThemedIcon::new(crate::APP_ID));
        crate::ntfyctrl::send(&app, Some(id), n);
    }
}

pub fn withdraw(id: &str) {
    if let Some(app) = get() {
        crate::ntfyctrl::withdraw(&app, id);
    }
}

/// A light haptic tick through feedbackd ("button-pressed" when a switch goes on or the tab
/// changes, "button-released" when a switch goes off), like Android's toggle feedback.
pub fn haptic(event: &'static str) {
    let have = FEEDBACK.with(|f| f.borrow().clone());
    let send = move |p: &gio::DBusProxy| {
        let hints = glib::VariantDict::new(None).end();
        p.call("TriggerFeedback", Some(&(crate::app_id(), event, hints, -1i32).to_variant()), gio::DBusCallFlags::NONE, 1000, gio::Cancellable::NONE, |_| {});
    };
    match have {
        Some(p) => send(&p),
        None => {
            gio::DBusProxy::for_bus(gio::BusType::Session, gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES | gio::DBusProxyFlags::DO_NOT_CONNECT_SIGNALS, None, "org.sigxcpu.Feedback", "/org/sigxcpu/Feedback", "org.sigxcpu.Feedback", gio::Cancellable::NONE, move |r| {
                if let Ok(p) = r {
                    send(&p);
                    FEEDBACK.with(|f| f.replace(Some(p)));
                }
            });
        }
    }
}
