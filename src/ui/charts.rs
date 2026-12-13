// SPDX-License-Identifier: GPL-3.0-only
//! Charts drawn by the app itself, no chart library (Charts.kt, Pulse.kt): a line chart, values
//! over real time with a dashed average, a bar chart, and the Pulse ring for the Garage hero.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{cairo, pango};

use crate::data::date::Date;

struct Palette {
    accent: (f64, f64, f64),
    text: (f64, f64, f64),
    muted: (f64, f64, f64),
    grid: (f64, f64, f64),
    track: (f64, f64, f64),
}

fn palette(w: &gtk::DrawingArea) -> Palette {
    let c = w.color();
    let accent = (c.red() as f64, c.green() as f64, c.blue() as f64);
    if adw::StyleManager::default().is_dark() {
        Palette { accent, text: (0.957, 0.961, 0.969), muted: (0.557, 0.573, 0.608), grid: (0.122, 0.125, 0.145), track: (0.086, 0.090, 0.106) }
    } else {
        Palette { accent, text: (0.067, 0.071, 0.086), muted: (0.369, 0.384, 0.424), grid: (0.851, 0.863, 0.886), track: (0.902, 0.910, 0.925) }
    }
}

fn set(cr: &cairo::Context, c: (f64, f64, f64), a: f64) {
    cr.set_source_rgba(c.0, c.1, c.2, a);
}

fn layout(w: &gtk::DrawingArea, text: &str, size_pt: f64, mono: bool, bold: bool) -> pango::Layout {
    let l = w.create_pango_layout(Some(text));
    let mut fd = pango::FontDescription::new();
    if mono {
        fd.set_family("JetBrains Mono, DejaVu Sans Mono, monospace");
    }
    fd.set_size((size_pt * pango::SCALE as f64) as i32);
    if bold {
        fd.set_weight(pango::Weight::Semibold);
    }
    l.set_font_description(Some(&fd));
    l
}

fn size(l: &pango::Layout) -> (f64, f64) {
    let (w, h) = l.pixel_size();
    (w as f64, h as f64)
}

fn show(cr: &cairo::Context, l: &pango::Layout, x: f64, y: f64) {
    cr.move_to(x, y);
    pangocairo::functions::show_layout(cr, l);
}

fn area(height: i32) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::builder().hexpand(true).content_height(height).css_classes(["chart"]).build();
    a.set_size_request(-1, height);
    a
}

/// A simple line chart: points in order, the highest and lowest value labelled on the left, and
/// optional first/last labels underneath.
pub fn line_chart(values: Vec<f64>, label_for: impl Fn(f64) -> String + 'static, start_label: Option<String>, end_label: Option<String>) -> gtk::DrawingArea {
    let a = area(170);
    a.set_draw_func(move |w, cr, width, height| {
        if values.is_empty() {
            return;
        }
        let p = palette(w);
        let (width, height) = (width as f64, height as f64);
        let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
        let range = if hi - lo > 0.0 { hi - lo } else { 1.0 };
        let hl = layout(w, &label_for(hi), 8.5, true, false);
        let ll = layout(w, &label_for(lo), 8.5, true, false);
        let left = size(&hl).0.max(size(&ll).0) + 10.0;
        let bottom_pad = if start_label.is_some() || end_label.is_some() { 22.0 } else { 6.0 };
        let top = 8.0;
        let cw = width - left - 6.0;
        let ch = height - top - bottom_pad;
        set(cr, p.grid, 1.0);
        cr.set_line_width(1.0);
        cr.move_to(left, top);
        cr.line_to(left + cw, top);
        cr.move_to(left, top + ch);
        cr.line_to(left + cw, top + ch);
        let _ = cr.stroke();
        set(cr, p.muted, 1.0);
        show(cr, &hl, 0.0, top - size(&hl).1 / 2.0);
        show(cr, &ll, 0.0, top + ch - size(&ll).1 / 2.0);
        let pt = |i: usize| {
            let x = if values.len() == 1 { left + cw / 2.0 } else { left + cw * i as f64 / (values.len() - 1) as f64 };
            let y = top + ch - (values[i] - lo) / range * ch;
            (x, y)
        };
        set(cr, p.accent, 1.0);
        if values.len() > 1 {
            cr.set_line_width(2.5);
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_line_join(cairo::LineJoin::Round);
            for i in 0..values.len() {
                let (x, y) = pt(i);
                if i == 0 { cr.move_to(x, y) } else { cr.line_to(x, y) }
            }
            let _ = cr.stroke();
        }
        for i in 0..values.len() {
            let (x, y) = pt(i);
            cr.arc(x, y, 3.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        }
        set(cr, p.muted, 1.0);
        if let Some(s) = &start_label {
            let l = layout(w, s, 8.5, true, false);
            show(cr, &l, left, height - size(&l).1);
        }
        if let Some(s) = &end_label {
            let l = layout(w, s, 8.5, true, false);
            show(cr, &l, width - size(&l).0, height - size(&l).1);
        }
    });
    a
}

/// Values over time: the x axis is real time, a dashed line marks [average] with its label on the
/// right, the highest and lowest values on the left, the first and last dates underneath.
pub fn time_chart(points: Vec<(Date, f64)>, average: Option<f64>, average_label: Option<String>, label_for: impl Fn(f64) -> String + 'static, date_label: impl Fn(Date) -> String + 'static) -> gtk::DrawingArea {
    let a = area(190);
    let mut sorted = points;
    sorted.sort_by(|x, y| x.0.cmp(&y.0));
    a.set_draw_func(move |w, cr, width, height| {
        if sorted.is_empty() {
            return;
        }
        let p = palette(w);
        let (width, height) = (width as f64, height as f64);
        let mut vals: Vec<f64> = sorted.iter().map(|x| x.1).collect();
        if let Some(av) = average {
            vals.push(av);
        }
        let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
        let pad = (if hi - lo > 0.0 { hi - lo } else { hi.max(1.0) * 0.1 }) * 0.08;
        let (top0, bottom0) = (hi + pad, lo - pad);
        let range = top0 - bottom0;
        let hl = layout(w, &label_for(hi), 8.5, true, false);
        let ll = layout(w, &label_for(lo), 8.5, true, false);
        let left = size(&hl).0.max(size(&ll).0) + 10.0;
        let top = 8.0;
        let cw = width - left - 6.0;
        let ch = height - top - 22.0;
        let first = sorted[0].0.epoch_day();
        let span = (sorted[sorted.len() - 1].0.epoch_day() - first) as f64;
        let y = |v: f64| top + ch - (v - bottom0) / range * ch;
        let x = |d: Date| if span <= 0.0 { left + cw / 2.0 } else { left + cw * ((d.epoch_day() - first) as f64 / span) };
        set(cr, p.grid, 1.0);
        cr.set_line_width(1.0);
        cr.move_to(left, top);
        cr.line_to(left + cw, top);
        cr.move_to(left, top + ch);
        cr.line_to(left + cw, top + ch);
        let _ = cr.stroke();
        set(cr, p.muted, 1.0);
        show(cr, &hl, 0.0, y(hi) - size(&hl).1 / 2.0);
        show(cr, &ll, 0.0, y(lo) - size(&ll).1 / 2.0);
        if let Some(av) = average {
            let ay = y(av);
            set(cr, p.text, 0.7);
            cr.set_line_width(1.5);
            cr.set_dash(&[8.0, 6.0], 0.0);
            cr.move_to(left, ay);
            cr.line_to(left + cw, ay);
            let _ = cr.stroke();
            cr.set_dash(&[], 0.0);
            if let Some(lbl) = &average_label {
                let l = layout(w, lbl, 8.5, true, false);
                let (tw, th) = size(&l);
                set(cr, p.text, 1.0);
                show(cr, &l, left + cw - tw, (ay - th - 2.0).max(0.0));
            }
        }
        set(cr, p.accent, 1.0);
        if sorted.len() > 1 {
            cr.set_line_width(2.5);
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_line_join(cairo::LineJoin::Round);
            for (i, (d, v)) in sorted.iter().enumerate() {
                if i == 0 { cr.move_to(x(*d), y(*v)) } else { cr.line_to(x(*d), y(*v)) }
            }
            let _ = cr.stroke();
        }
        for (d, v) in &sorted {
            cr.arc(x(*d), y(*v), 3.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        }
        set(cr, p.muted, 1.0);
        let s = layout(w, &date_label(sorted[0].0), 8.5, true, false);
        show(cr, &s, left, height - size(&s).1);
        if sorted.len() > 1 && span > 0.0 {
            let e = layout(w, &date_label(sorted[sorted.len() - 1].0), 8.5, true, false);
            show(cr, &e, width - size(&e).0, height - size(&e).1);
        }
    });
    a
}

/// A bar chart with a label under each bar and the value on top.
pub fn bar_chart(bars: Vec<(String, f64)>, label_for: impl Fn(f64) -> String + 'static) -> gtk::DrawingArea {
    let a = area(190);
    a.add_css_class("chart-fill");
    a.set_draw_func(move |w, cr, width, height| {
        if bars.is_empty() {
            return;
        }
        let p = palette(w);
        let (width, height) = (width as f64, height as f64);
        let hi = bars.iter().map(|b| b.1).fold(f64::NEG_INFINITY, f64::max);
        let hi = if hi > 0.0 { hi } else { 1.0 };
        let (bottom, top_pad) = (22.0, 20.0);
        let slot = width / bars.len() as f64;
        let bw = (slot * 0.62).min(46.0);
        let h = height - bottom - top_pad;
        for (i, (lbl, v)) in bars.iter().enumerate() {
            let bh = (v / hi * h).max(if *v > 0.0 { 2.0 } else { 0.0 });
            let x = slot * i as f64 + (slot - bw) / 2.0;
            let r = 6.0f64.min(bw / 2.0).min(bh / 2.0).max(0.0);
            let (y0, y1) = (top_pad + h - bh, top_pad + h);
            set(cr, p.accent, 1.0);
            cr.new_sub_path();
            cr.arc(x + bw - r, y0 + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
            cr.arc(x + bw - r, y1 - r, r, 0.0, std::f64::consts::FRAC_PI_2);
            cr.arc(x + r, y1 - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
            cr.arc(x + r, y0 + r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
            cr.close_path();
            let _ = cr.fill();
            let lt = layout(w, lbl, 8.5, true, false);
            lt.set_width(((slot - 2.0) * pango::SCALE as f64) as i32);
            lt.set_ellipsize(pango::EllipsizeMode::End);
            let (tw, th) = size(&lt);
            set(cr, p.muted, 1.0);
            show(cr, &lt, slot * i as f64 + (slot - tw) / 2.0, height - th);
            if bars.len() <= 8 {
                let vt = layout(w, &label_for(*v), 8.5, true, false);
                let (vw, vh) = size(&vt);
                set(cr, p.text, 1.0);
                show(cr, &vt, slot * i as f64 + (slot - vw) / 2.0, y0 - vh - 2.0);
            }
        }
    });
    a
}

/// The Pulse hero ring: [fraction] of it lit in the accent, with a big [value], an optional
/// smaller [unit] and a [label] inside.
pub fn ring(fraction: f64, value: String, unit: Option<String>, label: String) -> gtk::DrawingArea {
    let a = area(236);
    a.add_css_class("chart-fill");
    a.set_content_width(236);
    a.set_hexpand(false);
    a.set_halign(gtk::Align::Center);
    a.set_size_request(236, 236);
    let fraction = fraction.clamp(0.0, 1.0);
    let label = Rc::new(label);
    a.set_draw_func(move |w, cr, width, height| {
        let p = palette(w);
        let (width, height) = (width as f64, height as f64);
        let stroke = 18.0;
        let inset = stroke / 2.0 + 8.0;
        let (cx, cy) = (width / 2.0, height / 2.0);
        let r = (width.min(height) - inset * 2.0) / 2.0;
        cr.set_line_width(stroke);
        set(cr, p.track, 1.0);
        cr.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
        let _ = cr.stroke();
        if fraction > 0.0 {
            let start = -std::f64::consts::FRAC_PI_2;
            let end = start + fraction * std::f64::consts::TAU;
            // A soft glow under the ring.
            cr.set_line_cap(cairo::LineCap::Round);
            for (wd, alpha) in [(stroke + 14.0, 0.10), (stroke + 8.0, 0.16)] {
                cr.set_line_width(wd);
                set(cr, p.accent, alpha);
                cr.arc(cx, cy, r, start, end);
                let _ = cr.stroke();
            }
            cr.set_line_width(stroke);
            set(cr, p.accent, 1.0);
            cr.arc(cx, cy, r, start, end);
            let _ = cr.stroke();
        }
        // The number shrinks to fit inside the ring when it's long.
        let inner = (r - stroke) * 2.0 - 8.0;
        let mut pt = 34.0;
        let (mut vl, mut ul);
        loop {
            vl = layout(w, &value, pt, false, true);
            ul = unit.as_ref().map(|u| layout(w, u, pt * 0.46, false, true));
            let total = size(&vl).0 + ul.as_ref().map(|u| size(u).0 + 2.0).unwrap_or(0.0);
            if total <= inner || pt <= 16.0 {
                break;
            }
            pt -= 1.0;
        }
        let ll = layout(w, &label, 11.0, false, false);
        ll.set_width((inner * pango::SCALE as f64) as i32);
        ll.set_alignment(pango::Alignment::Center);
        ll.set_wrap(pango::WrapMode::WordChar);
        let (vw, vh) = size(&vl);
        let uw = ul.as_ref().map(|u| size(u).0 + 2.0).unwrap_or(0.0);
        let (_, lh) = size(&ll);
        let block = vh + lh;
        let x0 = cx - (vw + uw) / 2.0;
        let y0 = cy - block / 2.0;
        set(cr, p.text, 1.0);
        show(cr, &vl, x0, y0);
        if let Some(u) = &ul {
            let (_, uh) = size(u);
            set(cr, p.muted, 1.0);
            show(cr, u, x0 + vw + 2.0, y0 + vh - uh - vh * 0.08);
        }
        set(cr, p.muted, 1.0);
        show(cr, &ll, cx - inner / 2.0, y0 + vh);
    });
    a
}
