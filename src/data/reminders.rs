// SPDX-License-Identifier: GPL-3.0-only
//! Local reminders, fully offline (Reminders.kt). Once a day (and a few seconds after a change to
//! the logs) RideCtrl checks every service item and document and notifies when one becomes due
//! soon or overdue. Each item notifies once per state, not every day. With the app lock on, a
//! reminder doesn't say what's due: only "Something is due. Open RideCtrl to see what."

use std::collections::BTreeMap;
use std::path::PathBuf;

use gtk::gio;
use gtk::prelude::*;

use crate::data::model::AppData;
use crate::data::stats::{self, DueState};
use crate::data::units::Fmt;
use crate::data::{date, lock, paths, settings};
use crate::i18n::{f, plural, t};

/// The daily check runs from 09:00.
pub const CHECK_HOUR: u32 = 9;

fn sent_path() -> PathBuf {
    paths::files_dir().join("reminders_sent.json")
}

fn load_sent() -> BTreeMap<String, String> {
    std::fs::read(sent_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_sent(m: &BTreeMap<String, String>) {
    let _ = paths::write_atomic(&sent_path(), &serde_json::to_vec(m).unwrap_or_default());
}

/// Notifications are allowed: RideCtrl's own switch (the system's per-app switch is Phosh's).
pub fn enabled() -> bool {
    settings::load().reminders
}

/// Checks everything now and posts notifications for what changed (main thread).
pub fn check(data: &AppData) {
    let s = settings::load();
    if !s.reminders {
        return;
    }
    let fmt = Fmt::new(s.clone());
    let today = date::today();
    let mut sent = load_sent();
    let mut live = std::collections::HashSet::new();
    for v in &data.vehicles {
        for d in stats::due_list(data, &v.id, s.warn_days, s.warn_km, today) {
            let key = format!("item:{}", d.item.id);
            live.insert(key.clone());
            if matches!(d.state, DueState::Soon | DueState::Overdue) {
                if sent.get(&key).map(String::as_str) != Some(d.state.name()) {
                    let mut detail = vec![];
                    if let Some(k) = d.km_left {
                        detail.push(if k <= 0.0 { f("{distance} over", &[("distance", &fmt.distance(Some(-k)))]) } else { f("{distance} left", &[("distance", &fmt.distance(Some(k)))]) });
                    }
                    if let Some(dd) = d.due_date() {
                        detail.push(f("Due {date}", &[("date", &fmt.date_of(dd))]));
                    }
                    let title = if d.state == DueState::Overdue { f("{item} overdue", &[("item", &d.item.name)]) } else { f("{item} due soon", &[("item", &d.item.name)]) };
                    post(&key, &v.name, &title, &detail.join(" · "), &format!("maintenance:{}", v.id));
                    sent.insert(key, d.state.name().to_string());
                }
            } else {
                sent.remove(&key);
            }
        }
    }
    for doc in &data.docs {
        let key = format!("doc:{}", doc.id);
        live.insert(key.clone());
        let st = stats::doc_state(doc, today);
        let vehicle = data.vehicle(&doc.vehicle_id).map(|v| v.name.clone()).unwrap_or_default();
        if matches!(st, DueState::Soon | DueState::Overdue) {
            if sent.get(&key).map(String::as_str) != Some(st.name()) {
                let days = stats::doc_days_left(doc, today).unwrap_or(0);
                let name = if doc.title.trim().is_empty() { t("Document").to_string() } else { doc.title.clone() };
                let title = if st == DueState::Overdue { f("{document} has expired", &[("document", &name)]) } else { f("{document} expires soon", &[("document", &name)]) };
                let when = fmt.date(doc.expiry.as_deref());
                let detail = if days < 0 { f("Expired {date}", &[("date", &when)]) } else { plural(days, "Expires in {n} day ({date})", "Expires in {n} days ({date})", &[("date", &when)]) };
                post(&key, &vehicle, &title, &detail, &format!("docs:{}", doc.vehicle_id));
                sent.insert(key, st.name().to_string());
            }
        } else {
            sent.remove(&key);
        }
    }
    // Forget items and documents that were deleted.
    sent.retain(|k, _| live.contains(k));
    save_sent(&sent);
}

fn post(key: &str, vehicle: &str, title: &str, text: &str, action: &str) {
    // With the app lock on, the notification itself doesn't say what's due: only after unlocking.
    let locked = lock::enabled();
    let shown_title = if locked { t("RideCtrl reminder").to_string() } else { title.to_string() };
    let mut shown_text = if locked { t("Something is due. Open RideCtrl to see what.").to_string() } else { text.to_string() };
    if !locked && !vehicle.trim().is_empty() {
        shown_text = if shown_text.is_empty() { vehicle.to_string() } else { format!("{vehicle} · {shown_text}") };
    }
    let n = gio::Notification::new(&shown_title);
    n.set_body(Some(&shown_text));
    n.set_default_action_and_target_value("app.open-action", Some(&action.to_variant()));
    crate::app::notify(&notification_id(key), &n);
}

fn notification_id(key: &str) -> String {
    format!("reminder-{key}")
}

/// The app lock was just turned on: reminders already sent still say what's due. Posts them again
/// with the same generic text new ones get while locked (tapping one still opens the same screen).
pub fn hide_details() {
    let Some(data) = crate::data::store::read_saved() else { return };
    for key in load_sent().keys() {
        let action = if let Some(id) = key.strip_prefix("item:") {
            data.service_items.iter().find(|i| i.id == id).map(|i| format!("maintenance:{}", i.vehicle_id))
        } else if let Some(id) = key.strip_prefix("doc:") {
            data.docs.iter().find(|d| d.id == id).map(|d| format!("docs:{}", d.vehicle_id))
        } else {
            None
        };
        if let Some(a) = action {
            post(key, "", "", "", &a);
        }
    }
}

/// Everything forgotten ("Forgot PIN?").
pub fn reset() {
    for key in load_sent().keys() {
        crate::app::withdraw(&notification_id(key));
    }
    let _ = std::fs::remove_file(sent_path());
}
