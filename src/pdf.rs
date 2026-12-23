// SPDX-License-Identifier: GPL-3.0-only
//! The yearly report as a PDF (YearReportPdf.kt), drawn with cairo and pango on the phone: A4
//! pages, plain text, nothing from the internet. Units, money and dates follow the settings; the
//! texts follow the phone's language.

use gtk::pango;

use crate::data::date;
use crate::data::stats::{CostCategory, ReportLine, YearReport};
use crate::data::units::Fmt;
use crate::i18n::{f, t};

const PAGE_W: f64 = 595.0; // A4 in PostScript points
const PAGE_H: f64 = 842.0;
const MARGIN: f64 = 48.0;

/// Lays text out top to bottom, starting a new page when one is full.
struct Writer {
    cr: cairo::Context,
    page_no: u32,
    y: f64,
    started: bool,
}

#[derive(Clone, Copy)]
enum Style {
    Title,
    Head,
    Text,
    Bold,
    Muted,
}

impl Writer {
    fn layout(&self, text: &str, style: Style) -> pango::Layout {
        let l = pangocairo::functions::create_layout(&self.cr);
        let mut fd = pango::FontDescription::from_string("Sans");
        let (size, bold) = match style {
            Style::Title => (20.0, true),
            Style::Head => (13.0, true),
            Style::Text => (10.5, false),
            Style::Bold => (10.5, true),
            Style::Muted => (9.5, false),
        };
        fd.set_absolute_size(size * pango::SCALE as f64);
        if bold {
            fd.set_weight(pango::Weight::Bold);
        }
        l.set_font_description(Some(&fd));
        l.set_text(text);
        l
    }

    fn colour(&self, style: Style) {
        match style {
            Style::Head => self.cr.set_source_rgb(0x5A as f64 / 255.0, 0x32 as f64 / 255.0, 0xC8 as f64 / 255.0),
            Style::Muted => self.cr.set_source_rgb(0.27, 0.27, 0.27),
            _ => self.cr.set_source_rgb(0.0, 0.0, 0.0),
        }
    }

    /// Draws [text] with its baseline at [y].
    fn draw(&self, text: &str, x: f64, y: f64, style: Style) -> f64 {
        let l = self.layout(text, style);
        self.colour(style);
        let base = l.baseline() as f64 / pango::SCALE as f64;
        self.cr.move_to(x, y - base);
        pangocairo::functions::show_layout(&self.cr, &l);
        l.pixel_size().0 as f64
    }

    fn width(&self, text: &str, style: Style) -> f64 {
        self.layout(text, style).pixel_size().0 as f64
    }

    fn ensure(&mut self, height: f64) {
        if !self.started || self.y + height > PAGE_H - MARGIN {
            self.new_page();
        }
    }

    fn new_page(&mut self) {
        if self.started {
            self.finish_page();
        }
        self.started = true;
        self.page_no += 1;
        self.y = MARGIN;
    }

    fn finish_page(&mut self) {
        let footer = f("Page {n}", &[("n", &self.page_no)]);
        let w = self.width(&footer, Style::Muted);
        self.draw(&footer, PAGE_W - MARGIN - w, PAGE_H - MARGIN / 2.0, Style::Muted);
        let _ = self.cr.show_page();
    }

    fn finish(&mut self) {
        if !self.started {
            self.new_page();
        }
        self.finish_page();
    }

    fn gap(&mut self, h: f64) {
        self.y += h;
    }

    fn title(&mut self, text: &str) {
        self.ensure(30.0);
        self.y += 20.0;
        self.draw(text, MARGIN, self.y, Style::Title);
        self.y += 8.0;
    }

    fn heading(&mut self, text: &str) {
        self.ensure(40.0);
        self.y += 22.0;
        self.draw(text, MARGIN, self.y, Style::Head);
        self.y += 5.0;
        self.cr.set_source_rgb(0.8, 0.8, 0.8);
        self.cr.set_line_width(0.6);
        self.cr.move_to(MARGIN, self.y);
        self.cr.line_to(PAGE_W - MARGIN, self.y);
        let _ = self.cr.stroke();
        self.y += 4.0;
    }

    fn muted(&mut self, text: &str) {
        for line in self.split(text, PAGE_W - 2.0 * MARGIN, Style::Muted) {
            self.ensure(14.0);
            self.y += 13.0;
            self.draw(&line, MARGIN, self.y, Style::Muted);
        }
    }

    /// A label on the left and its value on the right.
    fn pair(&mut self, label: &str, value: &str, bold: bool) {
        self.ensure(16.0);
        self.y += 15.0;
        let st = if bold { Style::Bold } else { Style::Text };
        self.draw(label, MARGIN, self.y, st);
        let w = self.width(value, st);
        self.draw(value, PAGE_W - MARGIN - w, self.y, st);
    }

    /// A table row: date, odometer, text (wrapped) and an amount on the right.
    fn row(&mut self, d: &str, odo: &str, text: &str, cost: &str) {
        let left = MARGIN + 150.0;
        let right = PAGE_W - MARGIN - 70.0;
        let parts = self.split(text, right - left, Style::Text);
        self.ensure(15.0 * parts.len() as f64 + 4.0);
        self.y += 15.0;
        self.draw(d, MARGIN, self.y, Style::Text);
        self.draw(odo, MARGIN + 70.0, self.y, Style::Muted);
        let w = self.width(cost, Style::Text);
        self.draw(cost, PAGE_W - MARGIN - w, self.y, Style::Text);
        for (i, s) in parts.iter().enumerate() {
            if i > 0 {
                self.y += 13.0;
            }
            self.draw(s, left, self.y, Style::Text);
        }
    }

    /// Splits [text] into lines that fit [width], breaking at spaces where it can.
    fn split(&self, text: &str, width: f64, style: Style) -> Vec<String> {
        let mut out = vec![];
        for para in text.lines() {
            if para.is_empty() {
                out.push(String::new());
                continue;
            }
            let mut line = String::new();
            for word in para.split(' ') {
                let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if self.width(&candidate, style) <= width || line.is_empty() {
                    line = candidate;
                } else {
                    out.push(std::mem::take(&mut line));
                    line = word.to_string();
                }
                // A single word longer than the line is cut.
                while self.width(&line, style) > width && line.chars().count() > 1 {
                    let mut cut = line.chars().count() - 1;
                    while cut > 1 && self.width(&line.chars().take(cut).collect::<String>(), style) > width {
                        cut -= 1;
                    }
                    let head: String = line.chars().take(cut).collect();
                    let tail: String = line.chars().skip(cut).collect();
                    out.push(head);
                    line = tail;
                }
            }
            out.push(line);
        }
        if out.is_empty() {
            out.push(String::new());
        }
        out
    }
}

fn cost_label(c: CostCategory, electric: bool) -> &'static str {
    crate::ui::labels::cost_for(c, electric)
}

/// Writes the report to [path]. Call on a worker thread.
pub fn write(r: &YearReport, fmt: &Fmt, path: &std::path::Path) -> bool {
    let tmp = path.with_extension("pdf.part");
    let ok = (|| -> Option<()> {
        let surface = cairo::PdfSurface::new(PAGE_W, PAGE_H, &tmp).ok()?;
        let cr = cairo::Context::new(&surface).ok()?;
        let mut w = Writer { cr, page_no: 0, y: 0.0, started: false };
        draw(&mut w, r, fmt);
        w.finish();
        drop(w);
        surface.finish();
        Some(())
    })()
    .is_some();
    if ok && std::fs::rename(&tmp, path).is_ok() {
        return true;
    }
    let _ = std::fs::remove_file(&tmp);
    false
}

fn draw(w: &mut Writer, r: &YearReport, fmt: &Fmt) {
    let v = &r.vehicle;
    w.title(&f("{vehicle} · {year}", &[("vehicle", &v.name), ("year", &r.year)]));
    let sub: Vec<String> = [Some(v.make.clone()), Some(v.model.clone()), v.year.map(|y| y.to_string()), Some(v.plate.clone())].into_iter().flatten().filter(|s| !s.is_empty()).collect();
    if !sub.is_empty() {
        w.muted(&sub.join(" · "));
    }
    w.muted(&f("Yearly report made with RideCtrl on {date}", &[("date", &fmt.date_of(date::today()))]));
    w.gap(10.0);

    w.heading(t("Riding"));
    w.pair(t("Ridden this year"), &fmt.distance(Some(r.km_ridden)), false);
    w.pair(t("Odometer at the end of the year"), &fmt.distance(r.odometer_at_end), false);
    if r.temp_readings > 0 {
        w.pair(t("Temperature readings"), &r.temp_readings.to_string(), false);
    }
    if r.checks > 0 {
        w.pair(t("Pre-ride checks"), &r.checks.to_string(), false);
    }
    if r.jetting_changes > 0 {
        w.pair(t("Jetting changes"), &r.jetting_changes.to_string(), false);
    }

    let ev = r.vehicle.is_electric();
    let fuel_fmt = fmt.for_electric(ev);
    w.heading(if ev { t("Charging") } else { t("Fuel") });
    w.pair(if ev { t("Charges") } else { t("Fills") }, &r.fills.to_string(), false);
    w.pair(if ev { t("Energy charged") } else { t("Fuel bought") }, &fuel_fmt.volume(Some(r.litres)), false);
    w.pair(if ev { t("Charging cost") } else { t("Fuel and oil cost") }, &fmt.money(Some(r.fuel_cost)), false);
    w.pair(t("Consumption"), &fuel_fmt.consumption(r.avg_per100), false);

    w.heading(t("Costs"));
    if r.costs_by_category.is_empty() {
        w.muted(t("Nothing logged this year"));
    } else {
        for (c, amount) in &r.costs_by_category {
            w.pair(cost_label(*c, ev), &fmt.money(Some(*amount)), false);
        }
        w.pair(t("Total"), &fmt.money(Some(r.total_cost)), true);
        if r.km_ridden > 0.0 {
            let running: f64 = r.costs_by_category.iter().filter(|x| x.0 != CostCategory::Purchase).map(|x| x.1).sum();
            w.pair(t("Cost per distance"), &fmt.money_per_distance(Some(running / r.km_ridden)), false);
        }
    }

    let lines = |w: &mut Writer, title: &str, list: &[ReportLine]| {
        w.heading(title);
        if list.is_empty() {
            w.muted(t("Nothing logged this year"));
            return;
        }
        for l in list {
            let pos = l.position.map(|p| crate::ui::labels::tyre_position(p).to_string());
            let text: Vec<String> = [pos, Some(l.text.clone()).filter(|x| !x.trim().is_empty())].into_iter().flatten().collect();
            let text = if text.is_empty() { "–".to_string() } else { text.join(": ") };
            w.row(&fmt.short_date(Some(&l.date)), &l.odometer.map(|o| fmt.distance(Some(o))).unwrap_or_default(), &text, &l.cost.map(|c| fmt.money(Some(c))).unwrap_or_default());
        }
    };
    lines(w, t("Services"), &r.services);
    lines(w, t("Mods"), &r.mods);
    lines(w, t("Tyres fitted"), &r.tyres);

    w.gap(14.0);
    w.muted(t("Worked out from your own logs in RideCtrl. The distance ridden counts the rise of the odometer within the year; a stretch between two readings that spans New Year is shared out by days."));
}

#[cfg(test)]
mod tests {
    #[test]
    fn writes_a_pdf() {
        let path = crate::hook!("RIDECTRL_SEED").unwrap_or_default();
        let Ok(bytes) = std::fs::read(&path) else { return };
        let data: crate::data::model::AppData = serde_json::from_slice(&bytes).unwrap();
        let v = data.vehicles[0].id.clone();
        let r = crate::data::stats::year_report(&data, &v, 2026).unwrap();
        let fmt = crate::data::units::Fmt { settings: Default::default(), style: crate::data::units::Style::EnGb, electric: false };
        let out = std::env::temp_dir().join("ridectrl-report-test.pdf");
        assert!(super::write(&r, &fmt, &out));
        assert!(std::fs::read(&out).unwrap().starts_with(b"%PDF"));
    }
}
