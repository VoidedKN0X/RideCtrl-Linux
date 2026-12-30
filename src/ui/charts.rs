// SPDX-License-Identifier: GPL-3.0-only
//! Charts drawn by the app itself, no chart library (Charts.kt, Pulse.kt): a line chart, values
//! over real time with a dashed average, a bar chart, and the Pulse ring for the Garage hero.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{cairo, pango};

use crate::data::date::Date;
use crate::theme::Rgb;

struct Palette {
    accent: (f64, f64, f64),
    glow: Rgb,
    text: (f64, f64, f64),
    muted: (f64, f64, f64),
    grid: (f64, f64, f64),
    track: (f64, f64, f64),
}

fn c3(c: Rgb) -> (f64, f64, f64) {
    (c.0 as f64, c.1 as f64, c.2 as f64)
}

/// The Ctrl Tonal colours in use now (Charts.kt: the accent tone for lines and bars, the raised tone
/// for grid lines, text and muted tones for labels). They're read at every draw, so a theme change
/// (which restyles the chart and redraws it) shows straight away.
fn palette(_w: &gtk::DrawingArea) -> Palette {
    let p = crate::theme::palette();
    Palette { accent: c3(p.accent), glow: p.glow, text: c3(p.text), muted: c3(p.muted), grid: c3(p.grid), track: c3(p.ring_track) }
}

fn set(cr: &cairo::Context, c: (f64, f64, f64), a: f64) {
    cr.set_source_rgba(c.0, c.1, c.2, a);
}

fn layout(w: &gtk::DrawingArea, text: &str, size_pt: f64, mono: bool, bold: bool) -> pango::Layout {
    let l = w.create_pango_layout(Some(text));
    let mut fd = pango::FontDescription::new();
    if mono {
        fd.set_family("monospace");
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

/// The height of one line of a chart's labels: the room for them grows with the text size.
fn line_height(w: &gtk::DrawingArea) -> f64 {
    size(&layout(w, "0", 8.5, true, false)).1
}

fn show(cr: &cairo::Context, l: &pango::Layout, x: f64, y: f64) {
    cr.move_to(x, y);
    pangocairo::functions::show_layout(cr, l);
}

/// Gives a chart another height, after the drawing that found out.
fn tall(w: &gtk::DrawingArea, height: i32) {
    if w.content_height() != height {
        let w = w.clone();
        gtk::glib::idle_add_local_once(move || {
            w.set_content_height(height);
            w.set_size_request(-1, height);
        });
    }
}

/// A lying bar with round ends.
fn pill(cr: &cairo::Context, x: f64, y: f64, width: f64, height: f64) {
    if width <= 0.0 {
        return;
    }
    let r = (height / 2.0).min(width / 2.0);
    cr.new_sub_path();
    cr.arc(x + width - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + width - r, y + height - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(x + r, y + height - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
    cr.arc(x + r, y + r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
    cr.close_path();
    let _ = cr.fill();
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
        let (start, end) = (start_label.as_deref().map(|s| layout(w, s, 8.5, true, false)), end_label.as_deref().map(|s| layout(w, s, 8.5, true, false)));
        let mut bottom_pad = if start.is_some() || end.is_some() { line_height(w).max(18.0) + 4.0 } else { 6.0 };
        let mut from = left;
        // Large text: the first date starts further to the left, under the lowest value, when the two would touch.
        if let (Some(s), Some(e)) = (&start, &end)
            && left + size(s).0 + 8.0 > width - size(e).0
        {
            from = (width - size(e).0 - size(s).0 - 8.0).max(0.0);
            bottom_pad += line_height(w) / 2.0;
        }
        let top = (line_height(w) / 2.0).max(8.0);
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
        if let Some(l) = &start {
            show(cr, l, from, height - size(l).1);
        }
        if let Some(l) = &end {
            show(cr, l, width - size(l).0, height - size(l).1);
        }
    });
    a
}

/// Values over time: the x axis is real time, a dashed line marks [average] with its label on the
/// right, the highest and lowest values on the left, the first and last dates underneath.
pub fn time_chart(points: Vec<(Date, f64)>, average: Option<f64>, average_label: Option<String>, label_for: impl Fn(f64) -> String + 'static, date_label: impl Fn(Date) -> String + 'static) -> gtk::DrawingArea {
    let a = area(190);
    let mut sorted = points;
    sorted.sort_by_key(|x| x.0);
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
        let top = (line_height(w) / 2.0).max(8.0);
        let cw = width - left - 6.0;
        let ch = height - top - line_height(w).max(18.0) - 4.0;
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
                // Where the line of values doesn't run through it: above or below the average line, as
                // far to the right as possible; when there is no such place, between the two dates.
                let steps = ((cw - tw) / 12.0).max(0.0) as usize;
                let spots: Vec<(f64, f64)> = (0..=steps).flat_map(|i| [(left + cw - tw - 12.0 * i as f64, (ay - th - 2.0).max(0.0)), (left + cw - tw - 12.0 * i as f64, ay + 3.0)]).collect();
                let crossed = |&(lx, ly): &(f64, f64)| {
                    sorted.windows(2).any(|w| {
                        let ((x0, y0), (x1, y1)) = ((x(w[0].0), y(w[0].1)), (x(w[1].0), y(w[1].1)));
                        (0..=16).any(|i| {
                            let t = i as f64 / 16.0;
                            let (px, py) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                            px > lx - 4.0 && px < lx + tw + 4.0 && py > ly - 3.0 && py < ly + th + 3.0
                        })
                    })
                };
                if let Some((lx, ly)) = spots.iter().find(|s| !crossed(s)) {
                    show(cr, &l, *lx, *ly);
                } else {
                    // The words when they fit there, else the number alone.
                    let dates = size(&layout(w, &date_label(sorted[0].0), 8.5, true, false)).0;
                    let room = width - left - 2.0 * dates - 12.0;
                    let l = if tw <= room { l } else { layout(w, &label_for(av), 8.5, true, false) };
                    let (tw, th) = size(&l);
                    // (Large text: not over the dates. The average stands above the chart as well.)
                    if tw <= room {
                        show(cr, &l, left + (width - left - tw) / 2.0, height - th);
                    }
                }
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
        let mut from = left;
        if sorted.len() > 1 && span > 0.0 {
            let e = layout(w, &date_label(sorted[sorted.len() - 1].0), 8.5, true, false);
            show(cr, &e, width - size(&e).0, height - size(&e).1);
            // Large text: the first date starts at the edge when the two would touch.
            from = left.min((width - size(&e).0 - size(&s).0 - 8.0).max(0.0));
        }
        show(cr, &s, from, height - size(&s).1);
    });
    a
}

/// A bar chart with a label under each bar and the value on top; when the values would run into each other (large text,
/// large amounts) every bar lies on a line of its own, under its label and value.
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
        let (bottom, top_pad) = (line_height(w).max(18.0) + 4.0, line_height(w).max(18.0) + 2.0);
        let slot = width / bars.len() as f64;
        if bars.len() <= 8 && bars.iter().any(|(_, v)| size(&layout(w, &label_for(*v), 8.5, true, false)).0 > slot - 4.0) {
            let lh = line_height(w).max(18.0);
            let each = lh + 22.0;
            tall(w, (each * bars.len() as f64).ceil() as i32);
            for (i, (lbl, v)) in bars.iter().enumerate() {
                let y = each * i as f64;
                let vt = layout(w, &label_for(*v), 8.5, true, false);
                let vw = size(&vt).0;
                set(cr, p.text, 1.0);
                show(cr, &vt, width - vw, y);
                let lt = layout(w, lbl, 8.5, true, false);
                lt.set_width((((width - vw - 10.0).max(0.0)) * pango::SCALE as f64) as i32);
                lt.set_ellipsize(pango::EllipsizeMode::End);
                set(cr, p.muted, 1.0);
                show(cr, &lt, 0.0, y);
                set(cr, p.accent, 1.0);
                pill(cr, 0.0, y + lh + 3.0, (*v / hi * width).max(if *v > 0.0 { 4.0 } else { 0.0 }), 8.0);
            }
            return;
        }
        tall(w, 190);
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
            let mut lt = layout(w, lbl, 8.5, true, false);
            let gap = if bars.len() <= 4 { 10.0 } else { 2.0 };
            // Names that would touch get a little smaller first, before they are shortened.
            let full = size(&lt).0;
            if bars.len() <= 4 && full > slot - gap {
                lt = layout(w, lbl, (8.5 * (slot - gap) / full * 0.99).max(6.5), true, false);
            }
            lt.set_width(((slot - gap) * pango::SCALE as f64) as i32);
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

/// The Pulse hero ring (CtrlHeroRing, PulseRingHero): [fraction] of it lit, a sweep from the accent to
/// a lighter tint halfway round and back, over a soft blurred glow (glow.rs), filling up over 0.9 s; inside a big [value]
/// (56, shrinking to fit), an optional smaller [unit] (26, muted) and a [label] (15, muted).
pub fn ring(fraction: f64, value: String, unit: Option<String>, label: String) -> gtk::Widget {
    const SIZE: i32 = 236;
    const STROKE: f64 = 18.0;
    let a = area(SIZE);
    a.set_content_width(SIZE);
    a.set_hexpand(false);
    a.set_halign(gtk::Align::Center);
    a.set_size_request(SIZE, SIZE);
    let target = fraction.clamp(0.0, 1.0);
    let shown = Rc::new(std::cell::Cell::new(0.0f64));
    let label = Rc::new(label);
    let sh = shown.clone();
    a.set_draw_func(move |w, cr, width, height| {
        let p = palette(w);
        let (width, height) = (width as f64, height as f64);
        let inset = STROKE / 2.0 + 8.0;
        let (cx, cy) = (width / 2.0, height / 2.0);
        let r = (width.min(height) - inset * 2.0) / 2.0;
        cr.set_line_width(STROKE);
        set(cr, p.track, 1.0);
        cr.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
        let _ = cr.stroke();
        let sweep = sh.get() * std::f64::consts::TAU;
        if sweep > 0.0 {
            let start = -std::f64::consts::FRAC_PI_2;
            lit_arc(cr, p.glow, 1.0, (cx, cy, r), start, sweep);
        }
        // The number shrinks to fit inside the ring when it's long (56 down to 26).
        let inner = width.min(height) - STROKE * 4.0;
        let mut px = 56.0;
        let (mut vl, mut ul);
        loop {
            vl = layout_px(w, &value, px, 600);
            ul = unit.as_ref().map(|u| layout_px(w, u.trim(), 26.0, 600));
            let total = size(&vl).0 + ul.as_ref().map(|u| size(u).0 + 2.0).unwrap_or(0.0);
            if total <= inner || px <= 26.0 {
                break;
            }
            px -= 2.0;
        }
        let ll = layout_px(w, &label, 15.0, 400);
        ll.set_width((inner * pango::SCALE as f64) as i32);
        ll.set_alignment(pango::Alignment::Center);
        ll.set_wrap(pango::WrapMode::WordChar);
        // (A long name stays inside the ring.)
        ll.set_height(-3);
        ll.set_ellipsize(pango::EllipsizeMode::End);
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
            show(cr, u, x0 + vw + 2.0, y0 + vh - uh - vh * 0.1);
        }
        set(cr, p.muted, 1.0);
        show(cr, &ll, cx - inner / 2.0, y0 + vh);
    });
    // The glow: a copy of the lit part at 55% (35% in light) under the ring, blurred 14 like Compose's
    // Modifier.blur(14.dp) (glow.rs). Redrawn with the ring.
    // Kept as a texture, so scrolling the Garage doesn't redraw the ring's cairo drawing every frame.
    let flat = crate::ui::flat::Flat::new(&a);
    let sg = shown.clone();
    let glow = crate::ui::glow::Glow::new(&flat, 14.0, move |cr, width, height| {
        let sweep = sg.get() * std::f64::consts::TAU;
        if sweep <= 0.0 {
            return;
        }
        let p = crate::theme::palette();
        let (width, height) = (width as f64, height as f64);
        let r = (width.min(height) - (STROKE / 2.0 + 8.0) * 2.0) / 2.0;
        lit_arc(cr, p.glow, if p.dark { 0.55 } else { 0.35 }, (width / 2.0, height / 2.0, r), -std::f64::consts::FRAC_PI_2, sweep);
    });
    // Fills up like the Android ring (tween 900 ms).
    let a2 = a.clone();
    let begin = std::time::Instant::now();
    a.add_tick_callback(move |_, _| {
        let t = (begin.elapsed().as_secs_f64() / 0.9).min(1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        shown.set(target * eased);
        a2.queue_draw();
        if t >= 1.0 { gtk::glib::ControlFlow::Break } else { gtk::glib::ControlFlow::Continue }
    });
    glow.upcast()
}

/// The lit part of the hero ring, drawn in short pieces so the colour runs along it: accent, lighter
/// halfway round, accent.
fn lit_arc(cr: &cairo::Context, glow: Rgb, alpha: f64, (cx, cy, r): (f64, f64, f64), start: f64, sweep: f64) {
    const STROKE: f64 = 18.0;
    let light = glow.lerp(Rgb(1.0, 1.0, 1.0), 0.45);
    cr.set_line_width(STROKE);
    let n = ((sweep / std::f64::consts::TAU) * 120.0).ceil().max(1.0) as usize;
    for i in 0..n {
        let a0 = start + sweep * i as f64 / n as f64;
        let a1 = start + sweep * (i + 1) as f64 / n as f64;
        let pos = ((a0 + a1) / 2.0 - start) / std::f64::consts::TAU;
        let f = 1.0 - (pos * 2.0 - 1.0).abs();
        set(cr, c3(glow.lerp(light, f as f32)), alpha);
        cr.set_line_cap(if i > 0 && i + 1 < n { cairo::LineCap::Butt } else { cairo::LineCap::Round });
        cr.arc(cx, cy, r, a0, a1 + 0.002);
        let _ = cr.stroke();
    }
}

/// Text at a size in pixels (sp on Android) with a weight, in the system font.
fn layout_px(w: &gtk::DrawingArea, text: &str, px: f64, weight: i32) -> pango::Layout {
    let l = w.create_pango_layout(Some(text));
    let mut fd = pango::FontDescription::new();
    fd.set_absolute_size(px * pango::SCALE as f64);
    fd.set_weight(if weight >= 600 { pango::Weight::Semibold } else { pango::Weight::Normal });
    l.set_font_description(Some(&fd));
    // Tight, as CtrlType.Hero (-0.045 em).
    if px >= 40.0 {
        let attrs = pango::AttrList::new();
        attrs.insert(pango::AttrInt::new_letter_spacing((-0.045 * px * pango::SCALE as f64) as i32));
        l.set_attributes(Some(&attrs));
    }
    l
}
