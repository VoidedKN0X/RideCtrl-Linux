// SPDX-License-Identifier: GPL-3.0-only
//! The application object, and notifications through it.

use std::cell::RefCell;

use gtk::gio;

thread_local! {
    static APP: RefCell<Option<adw::Application>> = const { RefCell::new(None) };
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
    crate::haptic::haptic(crate::app_id(), event);
}
