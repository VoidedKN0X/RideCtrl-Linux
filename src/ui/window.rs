// SPDX-License-Identifier: GPL-3.0-only
//! The window (MainActivity.kt, AppRoot.kt): navigation, toasts, the app lock, the tabs, "Can't
//! open your logs", and what shortcuts and reminders ask for (PendingActions).

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::data::{lock, settings, store};
use crate::i18n::t;
use crate::ui::widgets::*;

#[derive(Clone)]
pub struct Window(Rc<Inner>);

struct Inner {
    win: adw::ApplicationWindow,
    nav: adw::NavigationView,
    toasts: adw::ToastOverlay,
    pending: RefCell<Vec<String>>,
    /// The page that says the keyring doesn't answer is there.
    told: std::cell::Cell<bool>,
    select_tab: RefCell<Option<Rc<dyn Fn(&str)>>>,
}

thread_local! {
    static CURRENT: RefCell<Option<Window>> = const { RefCell::new(None) };
}

impl Window {
    pub fn new(app: &adw::Application) -> Self {
        let nav = adw::NavigationView::new();
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&nav));
        let win = adw::ApplicationWindow::builder().application(app).title("RideCtrl").default_width(400).default_height(800).width_request(360).height_request(120).build();
        crate::ui::cover::install(&win, &toasts);
        // Typing in a question goes on when the window gets lower or is turned (calm.rs).
        crate::ui::calm::dialogs(&win);
        crate::ui::inview::pages(&win);
        // Closed screens and dialogs are freed (release.rs).
        crate::ui::release::watch(&win, &nav);
        win.connect_close_request(|_| {
            // Reminders and automatic backups keep going without the window (bg.rs).
            lock::left_app();
            store::flush();
            CURRENT.with(|c| c.replace(None));
            glib::Propagation::Proceed
        });
        win.connect_is_active_notify(|w| {
            let Some(me) = Window::current() else { return };
            if !w.is_active() {
                lock::left_app();
            } else {
                if lock::needs_unlock() {
                    me.show_lock();
                }
                lock::here();
            }
        });
        let this = Self(Rc::new(Inner { win, nav, toasts, pending: RefCell::new(vec![]), told: Default::default(), select_tab: RefCell::new(None) }));
        CURRENT.with(|c| c.replace(Some(this.clone())));
        this
    }

    pub fn current() -> Option<Window> {
        CURRENT.with(|c| c.borrow().clone())
    }
    pub fn present(&self) {
        self.0.win.present();
    }
    pub fn widget(&self) -> &adw::ApplicationWindow {
        &self.0.win
    }
    pub fn nav(&self) -> &adw::NavigationView {
        &self.0.nav
    }
    pub fn push(&self, p: &adw::NavigationPage) {
        self.0.nav.push(p);
    }
    pub fn pop(&self) {
        self.0.nav.pop();
    }
    /// Messages sit above the floating tab bar while the tabs show, not on it.
    fn lift_toasts(&self) {
        if self.0.nav.visible_page().and_then(|p| p.tag()).is_some_and(|t| t == "home") {
            self.0.toasts.add_css_class("above-bar");
        } else {
            self.0.toasts.remove_css_class("above-bar");
        }
    }
    pub fn toast(&self, text: &str) {
        // A long text wraps instead of being cut off at the edge of the message.
        let toast = adw::Toast::new("");
        // Fewer characters a line when the text is large, or the message is measured wider than the
        // screen, too low for its lines, and the first and last line are cut off.
        let chars = (30.0 * 98304.0 / gtk::Settings::default().map_or(98304, |s| s.gtk_xft_dpi()).max(98304) as f64) as i32;
        let label = gtk::Label::builder().label(text).wrap(text.chars().count() as i32 > chars).wrap_mode(gtk::pango::WrapMode::WordChar).max_width_chars(chars).justify(gtk::Justification::Center).build();
        toast.set_custom_title(Some(&label));
        toast.set_timeout(3);
        self.lift_toasts();
        self.0.toasts.add_toast(toast);
    }
    pub fn set_select_tab(&self, f: Rc<dyn Fn(&str)>) {
        self.0.select_tab.replace(Some(f));
    }
    /// Back to the tabs, on [name] ("garage" or "tools").
    pub fn select_tab(&self, name: &str) {
        if let Some(h) = self.0.nav.find_page("home") {
            self.0.nav.pop_to_page(&h);
        }
        let f = self.0.select_tab.borrow().clone();
        if let Some(f) = f {
            f(name);
        }
    }
    /// Back to the Garage tab (after deleting a vehicle).
    pub fn to_garage(&self) {
        self.select_tab("garage");
    }

    pub fn start(&self) {
        if lock::needs_unlock() {
            lock::lock();
        }
        self.show_main();
        if lock::enabled() && lock::is_locked() {
            self.show_lock();
        }
        tell_unreadable(&self.0.win);
        let me = self.clone();
        crate::saved::on_failure(move || {
            let now = me.widget().is_visible() && !(crate::data::lock::enabled() && crate::data::lock::is_locked());
            if now {
                me.toast(crate::i18n::t("This couldn't be saved. Is this phone's storage full?"));
            }
            now
        });
        crate::saved::later();
        let w = self.clone();
        crate::events::on(crate::events::Event::NotSaved, &self.0.win, move || {
            // (Instead of a "Saved" that is on the screen already.)
            w.0.toasts.dismiss_all();
            w.toast(t("This couldn't be saved. Is this phone's storage full?"));
        });
    }

    /// The logs finished loading (they load while the window opens).
    pub fn data_ready(&self) {
        self.show_main();
        tell_unreadable(&self.0.win);
    }

    /// The keyring didn't answer: the page says so, once.
    pub fn waits(&self) {
        if self.0.told.replace(store::silent()) != store::silent() {
            self.show_main();
        }
    }

    pub fn show_main(&self) {
        self.0.select_tab.replace(None);
        let root = if store::waiting() {
            waiting_page(self)
        } else if !store::ready() {
            loading_page()
        } else if store::unreadable() {
            unreadable_page(self)
        } else {
            crate::ui::home::page(self)
        };
        self.0.nav.replace(&[root]);
        self.run_pending();
    }

    pub fn show_lock(&self) {
        if crate::ui::cover::shown(&self.0.win) {
            return;
        }
        lock::lock();
        crate::ui::lock::lock_screen(self);
    }

    /// After unlocking.
    pub fn unlocked(&self) {
        self.run_pending();
    }

    /// A shortcut or a reminder: "fuel", "premix", "temp", "maintenance:<id>", "docs:<id>", "vehicle:<id>".
    pub fn open_action(&self, a: &str) {
        self.0.pending.borrow_mut().push(a.to_string());
        self.run_pending();
    }

    fn run_pending(&self) {
        if (lock::enabled() && lock::is_locked()) || !store::ready() || store::unreadable() {
            return;
        }
        let list = std::mem::take(&mut *self.0.pending.borrow_mut());
        for a in list {
            self.run_action(&a);
        }
    }

    fn run_action(&self, a: &str) {
        use crate::ui::{fuel, garage, logs, maintenance};
        let data = store::data();
        let main = data.main_vehicle(settings::load().main_vehicle_id.as_deref()).map(|v| v.id.clone());
        let (kind, rest) = a.split_once(':').unwrap_or((a, ""));
        let vid = Some(rest).filter(|r| !r.is_empty() && data.vehicle(r).is_some()).map(|s| s.to_string()).or(main);
        if kind == "premix" {
            self.select_tab("garage");
            self.push(&fuel::premix_page(self, vid.as_deref()));
            return;
        }
        let Some(vid) = vid else {
            self.select_tab("garage");
            return;
        };
        self.select_tab("garage");
        match kind {
            "fuel" => {
                self.push(&garage::vehicle_page(self, &vid));
                fuel::edit(self, &vid, None);
            }
            "temp" => {
                self.push(&garage::vehicle_page(self, &vid));
                logs::temp_edit(self, &vid, None);
            }
            "maintenance" => {
                self.push(&garage::vehicle_page(self, &vid));
                self.push(&maintenance::page(self, &vid));
            }
            "docs" => {
                self.push(&garage::vehicle_page(self, &vid));
                self.push(&logs::docs_page(self, &vid));
            }
            "vehicle" => self.push(&garage::vehicle_page(self, &vid)),
            _ => {}
        }
    }
}

fn loading_page() -> adw::NavigationPage {
    let s = adw::Spinner::builder().width_request(32).height_request(32).halign(gtk::Align::Center).valign(gtk::Align::Center).build();
    adw::NavigationPage::builder().title("RideCtrl").child(&s).build()
}

/// The logs are encrypted and the keyring that keeps their key hasn't answered: they open by themselves when it does.
fn waiting_page(win: &Window) -> adw::NavigationPage {
    let w = win.clone();
    let (text, again): (&str, Option<(&str, Box<dyn Fn()>)>) = if store::silent() {
        let again = move || {
            let w2 = w.clone();
            store::retry(move || w2.show_main());
            w.show_main();
        };
        (t("This phone's keyring isn't answering, and it keeps the key to your logs and photos. Nothing is lost: RideCtrl goes on by itself when the keyring answers."), Some((t("Try again"), Box::new(again))))
    } else {
        // (Its password question is up.)
        (t("It keeps the key to your logs and photos and hasn't answered yet. Nothing is lost: RideCtrl goes on by itself when it answers."), None)
    };
    let mv = message_view("system-lock-screen-symbolic", t("Waiting for the keyring"), Some(text), again);
    adw::NavigationPage::builder().title("RideCtrl").child(&mv).build()
}

/// The saved logs are encrypted and can't be opened. Nothing was deleted or changed: say so, offer
/// to try again, and only start empty when asked to, keeping the unreadable files aside.
fn unreadable_page(win: &Window) -> adw::NavigationPage {
    let w = win.clone();
    let mv = message_view(
        "system-lock-screen-symbolic",
        t("Can't open your logs"),
        Some(t("Your logs and photos are stored encrypted on this phone, and the key that opens them is missing from the phone's secure storage or no longer matches. Nothing has been deleted or changed. Try again first; restarting the phone can help too.")),
        Some((t("Try again"), Box::new(move || {
            let w2 = w.clone();
            store::retry(move || w2.show_main());
        }))),
    );
    let w = win.clone();
    let empty = flat(t("Start empty"), move |_| {
        let w2 = w.clone();
        confirm(w.widget(), t("Start with an empty garage?"), t("Only do this if trying again doesn't help. The logs that can't be opened are kept aside on this phone, not deleted, but RideCtrl won't show them. You can then restore a backup under Backup and export."), t("Start empty"), true, move || {
            if !store::start_empty() {
                w2.toast(t("The logs couldn't be set aside, so nothing has changed. Is this phone's storage full?"));
                return;
            }
            crate::events::emit(crate::events::Event::Data);
            w2.show_main();
        });
    });
    empty.add_css_class("dim-label");
    empty.set_halign(gtk::Align::Center);
    empty.set_margin_bottom(16);
    let b = vbox(0);
    b.append(&mv);
    b.append(&empty);
    adw::NavigationPage::builder().title("RideCtrl").child(&b).build()
}

/// Says once what of the app's own files couldn't be read.
/// Not behind the app lock: the note stays until it is unlocked (lock.rs asks again then).
pub fn tell_unreadable(win: &adw::ApplicationWindow) {
    if crate::ui::cover::shown(win) {
        return;
    }
    crate::ui::unreadable::tell(win, &[
        (crate::data::settings::path(), t("Settings: some are back to what they were at the start. Check them.")),
        (store::file(), t("Logs: some vehicles, trips, fuel or maintenance may be missing. If you have a backup from before, you can restore it.")),
        (crate::data::lock::lost_file(), t("App lock: what it saved was damaged, so the lock is off now. Set a PIN again.")),
    ]);
}
