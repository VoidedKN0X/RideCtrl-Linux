// SPDX-License-Identifier: GPL-3.0-only
//! What RideCtrl works out from the logs (Stats.kt, RideLogs.kt, YearReport.kt): the odometer from
//! every log, km ridden and per day, what's due, fuel consumption between full tanks, costs, stock,
//! temperatures per setup, documents, jetting periods, tyres and the yearly report.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::data::date::{self, Date};
use crate::data::model::*;

/// One known odometer value on a date, from any log.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OdoPoint {
    pub date: Date,
    pub km: f64,
}

/// Every odometer value known for a vehicle: readings, fuel, services, mods, jetting, tyres and temps.
pub fn odo_points(d: &AppData, vid: &str) -> Vec<OdoPoint> {
    let mut pts = vec![];
    let mut add = |ds: Option<&str>, km: Option<f64>| {
        if let (Some(date), Some(km)) = (date::parse(ds), km)
            && km >= 0.0 {
                pts.push(OdoPoint { date, km });
            }
    };
    for x in d.odometer.iter().filter(|x| x.vehicle_id == vid) {
        add(Some(&x.date), Some(x.km));
    }
    for x in d.fuel.iter().filter(|x| x.vehicle_id == vid) {
        add(Some(&x.date), x.odometer);
    }
    for x in d.services.iter().filter(|x| x.vehicle_id == vid) {
        add(Some(&x.date), x.odometer);
    }
    for x in d.mods.iter().filter(|x| x.vehicle_id == vid) {
        add(Some(&x.date), x.odometer);
    }
    for x in d.jetting.iter().filter(|x| x.vehicle_id == vid) {
        add(Some(&x.date), x.odometer);
    }
    for x in d.tyres.iter().filter(|x| x.vehicle_id == vid) {
        add(Some(&x.date), x.odometer);
    }
    for x in d.temps.iter().filter(|x| x.vehicle_id == vid) {
        let ds = date::local_date(x.time).iso();
        add(Some(&ds), x.odometer);
    }
    pts.sort_by(|a, b| a.date.cmp(&b.date).then(a.km.total_cmp(&b.km)));
    pts
}

/// The current odometer: the newest value (after a gauge swap that may be lower than an older one).
pub fn current_km(d: &AppData, vid: &str) -> Option<f64> {
    odo_points(d, vid).last().map(|p| p.km)
}

/// Kilometres actually ridden: the sum of every increase between consecutive values, so a gauge
/// swap (the odometer going back) doesn't count as negative riding.
pub fn ridden(points: &[OdoPoint]) -> f64 {
    points.windows(2).map(|w| (w[1].km - w[0].km).max(0.0)).sum()
}

/// Average km per day: over the last 90 days when that window has at least two values a week or
/// more apart, otherwise over the whole history. None until there are two values on different days.
pub fn km_per_day(d: &AppData, vid: &str, today: Date) -> Option<f64> {
    let all = odo_points(d, vid);
    let cutoff = today.plus_days(-90);
    let recent: Vec<OdoPoint> = all.iter().copied().filter(|p| p.date >= cutoff).collect();
    fn rate(p: &[OdoPoint]) -> Option<f64> {
        if p.len() < 2 {
            return None;
        }
        let days = p[0].date.days_until(p[p.len() - 1].date);
        if days < 1 {
            return None;
        }
        Some(ridden(p) / days as f64)
    }
    let span = if recent.len() >= 2 { recent[0].date.days_until(recent[recent.len() - 1].date) } else { 0 };
    if span >= 7 { rate(&recent) } else { rate(&all) }
}

// ---------------------------------------------------------------- Maintenance

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum DueState {
    Ok,
    Soon,
    Overdue,
    Unknown,
}

impl DueState {
    pub fn name(self) -> &'static str {
        match self {
            DueState::Ok => "OK",
            DueState::Soon => "SOON",
            DueState::Overdue => "OVERDUE",
            DueState::Unknown => "UNKNOWN",
        }
    }
    fn rank(self) -> u8 {
        match self {
            DueState::Overdue => 0,
            DueState::Soon => 1,
            DueState::Ok => 2,
            DueState::Unknown => 3,
        }
    }
}

const MAX_PROJECTED_DAYS: f64 = 36_500.0;

#[derive(Clone, Debug)]
#[allow(dead_code)] // As in the Android app; kept for completeness.
pub struct Due {
    pub item: ServiceItem,
    pub last_date: Option<Date>,
    pub last_km: Option<f64>,
    pub next_date: Option<Date>,
    pub next_km: Option<f64>,
    pub km_left: Option<f64>,
    pub days_left: Option<i64>,
    /// When the km limit is expected to be reached, from the average km per day.
    pub projected: Option<Date>,
    pub state: DueState,
}

impl Due {
    /// The date it's due: the earlier of the time limit and the projected km limit.
    pub fn due_date(&self) -> Option<Date> {
        match (self.next_date, self.projected) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
}

pub fn due(d: &AppData, item: &ServiceItem, warn_days: i32, warn_km: f64, today: Date, current: Option<f64>, per_day: Option<f64>) -> Due {
    let last = d
        .services
        .iter()
        .filter(|s| s.vehicle_id == item.vehicle_id && s.item_ids.contains(&item.id))
        .max_by(|a, b| a.date.cmp(&b.date).then(a.odometer.unwrap_or(0.0).total_cmp(&b.odometer.unwrap_or(0.0))));
    let last_date = last.and_then(|l| Date::parse(&l.date)).or_else(|| date::parse(item.baseline_date.as_deref()));
    let last_km = match last {
        Some(l) => l.odometer.or_else(|| if Some(&l.date) == item.baseline_date.as_ref() { item.baseline_km } else { None }),
        None => item.baseline_km,
    };
    let next_date = match (item.interval_days, last_date) {
        (Some(n), Some(ld)) if n > 0 => Some(ld.plus_days(n as i64)),
        _ => None,
    };
    let next_km = match (item.interval_km, last_km) {
        (Some(n), Some(lk)) if n > 0.0 => Some(lk + n),
        _ => None,
    };
    let km_left = match (next_km, current) {
        (Some(n), Some(c)) => Some(n - c),
        _ => None,
    };
    let days_left = next_date.map(|n| today.days_until(n));
    // At most 100 years ahead: a huge km interval would otherwise overflow the date.
    let projected = match (km_left, per_day) {
        (Some(k), Some(p)) if p > 0.01 => Some(today.plus_days((k / p).clamp(0.0, MAX_PROJECTED_DAYS) as i64)),
        _ => None,
    };
    let projected_days = projected.map(|p| today.days_until(p));
    let state = if next_date.is_none() && next_km.is_none() {
        DueState::Unknown
    } else if km_left.is_some_and(|k| k <= 0.0) || days_left.is_some_and(|x| x < 0) {
        DueState::Overdue
    } else if km_left.is_some_and(|k| k <= warn_km) || days_left.is_some_and(|x| x <= warn_days as i64) || projected_days.is_some_and(|x| x <= warn_days as i64) {
        DueState::Soon
    } else {
        DueState::Ok
    };
    Due { item: item.clone(), last_date, last_km, next_date, next_km, km_left, days_left, projected, state }
}

/// Every service item of a vehicle with its state, most urgent first.
pub fn due_list(d: &AppData, vid: &str, warn_days: i32, warn_km: f64, today: Date) -> Vec<Due> {
    let current = current_km(d, vid);
    let per_day = km_per_day(d, vid, today);
    let mut v: Vec<Due> = d.service_items.iter().filter(|i| i.vehicle_id == vid).map(|i| due(d, i, warn_days, warn_km, today, current, per_day)).collect();
    v.sort_by(|a, b| {
        a.state
            .rank()
            .cmp(&b.state.rank())
            .then(a.due_date().unwrap_or(Date { y: 999_999, m: 12, d: 31 }).cmp(&b.due_date().unwrap_or(Date { y: 999_999, m: 12, d: 31 })))
            .then(a.km_left.unwrap_or(f64::MAX).total_cmp(&b.km_left.unwrap_or(f64::MAX)))
    });
    v
}

// ---------------------------------------------------------------- Fuel

#[derive(Clone, Debug)]
#[allow(dead_code)] // As in the Android app; kept for completeness.
pub struct FuelSegment {
    pub from: FuelEntry,
    pub to: FuelEntry,
    pub km: f64,
    pub litres: f64,
}

impl FuelSegment {
    pub fn per100(&self) -> f64 {
        self.litres / self.km * 100.0
    }
}

#[derive(Clone, Debug, Default)]
pub struct FuelStats {
    pub segments: Vec<FuelSegment>,
    /// Average consumption over full-to-full segments, L/100 km.
    pub avg_per100: Option<f64>,
    pub last_per100: Option<f64>,
    pub total_litres: f64,
    pub total_cost: f64,
    pub cost_per_km: Option<f64>,
    /// Fuel and oil spend per month (yyyy-MM) and per year.
    pub monthly: Vec<(String, f64)>,
    pub yearly: Vec<(String, f64)>,
}

pub fn fuel_cost(f: &FuelEntry) -> f64 {
    f.total.or_else(|| f.price_per_litre.map(|p| p * f.litres)).unwrap_or(0.0) + f.oil_cost.unwrap_or(0.0)
}

fn by_odometer(a: &&FuelEntry, b: &&FuelEntry) -> std::cmp::Ordering {
    a.odometer.unwrap_or(0.0).total_cmp(&b.odometer.unwrap_or(0.0)).then(a.date.cmp(&b.date))
}

/// Consumption is only measured between two full tanks: everything poured after the first full
/// fill, up to and including the next full fill, was burnt over that distance. Fills logged without
/// an odometer reading count towards the interval whose dates they fall in. An interval where the
/// odometer didn't go up (a gauge swap) is left out.
pub fn fuel_segments(entries: &[&FuelEntry]) -> Vec<FuelSegment> {
    let mut with_odo: Vec<&FuelEntry> = entries.iter().copied().filter(|e| e.odometer.is_some()).collect();
    with_odo.sort_by(by_odometer);
    let without: Vec<(Date, &FuelEntry)> = entries.iter().copied().filter(|e| e.odometer.is_none()).filter_map(|e| Date::parse(&e.date).map(|d| (d, e))).collect();
    let mut claimed: HashSet<&str> = HashSet::new();
    let mut segments = vec![];
    let mut last_full: Option<&FuelEntry> = None;
    let mut poured = 0.0;
    for e in with_odo {
        if let Some(start) = last_full {
            poured += e.litres;
            if e.full_tank {
                let km = e.odometer.unwrap() - start.odometer.unwrap();
                let extra = match (Date::parse(&start.date), Date::parse(&e.date)) {
                    (Some(from), Some(to)) => {
                        let mut sum = 0.0;
                        for (dd, f) in &without {
                            if !claimed.contains(f.id.as_str()) && *dd > from && *dd <= to {
                                claimed.insert(&f.id);
                                sum += f.litres;
                            }
                        }
                        sum
                    }
                    _ => 0.0,
                };
                if km > 0.0 {
                    segments.push(FuelSegment { from: start.clone(), to: e.clone(), km, litres: poured + extra });
                }
            }
        }
        if e.full_tank {
            last_full = Some(e);
            poured = 0.0;
        }
    }
    segments
}

/// The average of full-to-full intervals, weighted by distance, in L/100 km.
pub fn average_per100(segments: &[FuelSegment]) -> Option<f64> {
    let km: f64 = segments.iter().map(|s| s.km).sum();
    if km > 0.0 { Some(segments.iter().map(|s| s.litres).sum::<f64>() / km * 100.0) } else { None }
}

/// The most and least economical full-to-full intervals (lowest and highest L/100 km).
pub fn economy_range(segments: &[FuelSegment]) -> Option<(&FuelSegment, &FuelSegment)> {
    let best = segments.iter().min_by(|a, b| a.per100().total_cmp(&b.per100()))?;
    let worst = segments.iter().max_by(|a, b| a.per100().total_cmp(&b.per100()))?;
    Some((best, worst))
}

pub fn vehicle_fuel<'a>(d: &'a AppData, vid: &str) -> Vec<&'a FuelEntry> {
    d.fuel.iter().filter(|f| f.vehicle_id == vid).collect()
}

pub fn fuel_stats(d: &AppData, vid: &str) -> FuelStats {
    let entries = vehicle_fuel(d, vid);
    let mut with_odo: Vec<&FuelEntry> = entries.iter().copied().filter(|e| e.odometer.is_some()).collect();
    with_odo.sort_by(by_odometer);
    let segments = fuel_segments(&entries);
    let total_cost = entries.iter().map(|e| fuel_cost(e)).sum();
    let odo_span = if with_odo.len() >= 2 { with_odo[with_odo.len() - 1].odometer.unwrap() - with_odo[0].odometer.unwrap() } else { 0.0 };
    // Cost per km: fuel bought between the first and last fill with an odometer, over that
    // distance (the last fill's fuel hasn't been ridden yet, so it's left out).
    let cost_per_km = if odo_span > 0.0 { Some(with_odo[..with_odo.len() - 1].iter().map(|e| fuel_cost(e)).sum::<f64>() / odo_span) } else { None };
    let mut monthly: BTreeMap<String, f64> = BTreeMap::new();
    let mut yearly: BTreeMap<String, f64> = BTreeMap::new();
    for e in &entries {
        *monthly.entry(e.date.chars().take(7).collect()).or_default() += fuel_cost(e);
        *yearly.entry(e.date.chars().take(4).collect()).or_default() += fuel_cost(e);
    }
    FuelStats {
        avg_per100: average_per100(&segments),
        last_per100: segments.last().map(|s| s.per100()),
        segments,
        total_litres: entries.iter().map(|e| e.litres).sum(),
        total_cost,
        cost_per_km,
        monthly: monthly.into_iter().collect(),
        yearly: yearly.into_iter().collect(),
    }
}

/// What was charged at home or at public chargers: the kWh and the average price per kWh (None
/// without prices).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChargePlace {
    pub kwh: f64,
    pub per_kwh: Option<f64>,
}

pub fn charge_place(entries: &[&FuelEntry], home: bool) -> Option<ChargePlace> {
    let list: Vec<&&FuelEntry> = entries.iter().filter(|e| e.at_home == Some(home)).collect();
    if list.is_empty() {
        return None;
    }
    let (mut kwh, mut paid) = (0.0, 0.0);
    for e in &list {
        if let Some(cost) = e.total.or(e.price_per_litre.map(|p| p * e.litres)) {
            kwh += e.litres;
            paid += cost;
        }
    }
    Some(ChargePlace { kwh: list.iter().map(|e| e.litres).sum(), per_kwh: (kwh > 0.0).then(|| paid / kwh) })
}

/// Premix: millilitres of oil for [litres] of fuel at [ratio]:1, and the reverse.
pub fn oil_for(litres: f64, ratio: f64) -> f64 {
    if ratio > 0.0 { litres * 1000.0 / ratio } else { 0.0 }
}
pub fn fuel_for(oil_ml: f64, ratio: f64) -> f64 {
    oil_ml * ratio / 1000.0
}

// ---------------------------------------------------------------- Costs

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum CostCategory {
    Purchase,
    Fuel,
    Oil,
    Maintenance,
    Parts,
    Mods,
    Tyres,
    Documents,
}

impl CostCategory {
    pub const ALL: [CostCategory; 8] = [CostCategory::Purchase, CostCategory::Fuel, CostCategory::Oil, CostCategory::Maintenance, CostCategory::Parts, CostCategory::Mods, CostCategory::Tyres, CostCategory::Documents];
}

#[derive(Clone, Debug)]
pub struct CostLine {
    pub category: CostCategory,
    pub date: Option<String>,
    pub amount: f64,
}

pub fn part_price(d: &AppData, id: &str) -> f64 {
    d.parts.iter().find(|p| p.id == id).and_then(|p| p.price).unwrap_or(0.0)
}

pub fn parts_cost(d: &AppData, uses: &[PartUse]) -> f64 {
    uses.iter().map(|u| part_price(d, &u.part_id) * u.quantity as f64).sum()
}

/// Every cost of owning a vehicle, as dated lines. Inventory parts count when they're fitted.
pub fn cost_lines(d: &AppData, vid: &str) -> Vec<CostLine> {
    let Some(v) = d.vehicle(vid) else { return vec![] };
    let mut out = vec![];
    if let Some(p) = v.purchase_price {
        out.push(CostLine { category: CostCategory::Purchase, date: v.purchase_date.clone(), amount: p });
    }
    for f in d.fuel.iter().filter(|f| f.vehicle_id == vid) {
        if let Some(c) = f.total.or_else(|| f.price_per_litre.map(|p| p * f.litres)) {
            out.push(CostLine { category: CostCategory::Fuel, date: Some(f.date.clone()), amount: c });
        }
        if let Some(o) = f.oil_cost {
            out.push(CostLine { category: CostCategory::Oil, date: Some(f.date.clone()), amount: o });
        }
    }
    for s in d.services.iter().filter(|s| s.vehicle_id == vid) {
        let m = s.labour_cost.unwrap_or(0.0) + s.other_parts_cost.unwrap_or(0.0);
        if m > 0.0 {
            out.push(CostLine { category: CostCategory::Maintenance, date: Some(s.date.clone()), amount: m });
        }
        let p = parts_cost(d, &s.parts);
        if p > 0.0 {
            out.push(CostLine { category: CostCategory::Parts, date: Some(s.date.clone()), amount: p });
        }
    }
    for m in d.mods.iter().filter(|m| m.vehicle_id == vid) {
        if let Some(c) = m.cost.filter(|c| *c > 0.0) {
            out.push(CostLine { category: CostCategory::Mods, date: Some(m.date.clone()), amount: c });
        }
        let p = parts_cost(d, &m.parts);
        if p > 0.0 {
            out.push(CostLine { category: CostCategory::Parts, date: Some(m.date.clone()), amount: p });
        }
    }
    for t in d.tyres.iter().filter(|t| t.vehicle_id == vid && t.event == TyreEvent::Fitted) {
        if let Some(c) = t.cost.filter(|c| *c > 0.0) {
            out.push(CostLine { category: CostCategory::Tyres, date: Some(t.date.clone()), amount: c });
        }
    }
    for doc in d.docs.iter().filter(|x| x.vehicle_id == vid) {
        if let Some(c) = doc.cost.filter(|c| *c > 0.0) {
            out.push(CostLine { category: CostCategory::Documents, date: doc.expiry.clone(), amount: c });
        }
    }
    out
}

/// Running cost (everything except the purchase) per km ridden.
pub fn running_cost_per_km(d: &AppData, vid: &str) -> Option<f64> {
    let km = ridden(&odo_points(d, vid));
    if km <= 0.0 {
        return None;
    }
    Some(cost_lines(d, vid).iter().filter(|c| c.category != CostCategory::Purchase).map(|c| c.amount).sum::<f64>() / km)
}

// ---------------------------------------------------------------- Stock

/// Applies a change in parts used to the stock: parts taken out go down, parts given back go up.
pub fn apply_stock_change(d: &mut AppData, before: &[PartUse], after: &[PartUse]) {
    let mut delta: HashMap<&str, i32> = HashMap::new();
    for u in before {
        *delta.entry(&u.part_id).or_default() += u.quantity;
    }
    for u in after {
        *delta.entry(&u.part_id).or_default() -= u.quantity;
    }
    if delta.values().all(|v| *v == 0) {
        return;
    }
    let delta: HashMap<String, i32> = delta.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    for p in &mut d.parts {
        if let Some(x) = delta.get(&p.id) {
            p.quantity = (p.quantity + x).max(0);
        }
    }
}

// ---------------------------------------------------------------- Temperatures

#[derive(Clone, Debug)]
pub struct TempGroup {
    pub setup: String,
    pub count: usize,
    pub min: f64,
    pub avg: f64,
    pub max: f64,
}

pub fn temp_groups(d: &AppData, vid: &str) -> Vec<TempGroup> {
    let mut groups: BTreeMap<String, Vec<&TempReading>> = BTreeMap::new();
    for t in d.temps.iter().filter(|t| t.vehicle_id == vid) {
        groups.entry(t.setup.trim().to_string()).or_default().push(t);
    }
    let mut out: Vec<(i64, TempGroup)> = groups
        .into_iter()
        .map(|(setup, list)| {
            let n = list.len();
            let min = list.iter().map(|t| t.temp_c).fold(f64::INFINITY, f64::min);
            let max = list.iter().map(|t| t.temp_c).fold(f64::NEG_INFINITY, f64::max);
            let avg = list.iter().map(|t| t.temp_c).sum::<f64>() / n as f64;
            let newest = list.iter().map(|t| t.time).max().unwrap_or(0);
            (newest, TempGroup { setup, count: n, min, avg, max })
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, g)| g).collect()
}

// ---------------------------------------------------------------- Documents

pub fn doc_days_left(doc: &VehicleDoc, today: Date) -> Option<i64> {
    date::parse(doc.expiry.as_deref()).map(|e| today.days_until(e))
}

pub fn doc_state(doc: &VehicleDoc, today: Date) -> DueState {
    match doc_days_left(doc, today) {
        None => DueState::Unknown,
        Some(d) if d < 0 => DueState::Overdue,
        Some(d) if d <= doc.warn_days as i64 => DueState::Soon,
        _ => DueState::Ok,
    }
}

// ---------------------------------------------------------------- Jetting

/// The temperature readings taken while a jetting setting was in use: how many, and min/avg/max in °C.
#[derive(Clone, Copy, Debug)]
pub struct TempSummary {
    pub count: usize,
    pub min: f64,
    pub avg: f64,
    pub max: f64,
}

pub fn summary(values: &[f64]) -> Option<TempSummary> {
    if values.is_empty() {
        return None;
    }
    Some(TempSummary {
        count: values.len(),
        min: values.iter().copied().fold(f64::INFINITY, f64::min),
        avg: values.iter().sum::<f64>() / values.len() as f64,
        max: values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    })
}

#[derive(Clone, Debug)]
#[allow(dead_code)] // As in the Android app; kept for completeness.
pub struct JettingPeriod {
    pub entry: JettingEntry,
    pub until: Option<Date>,
    pub temps: Option<TempSummary>,
}

/// Every jetting entry of a vehicle, newest first, each with the temperature readings taken from
/// its date up to (not including) the date of the next entry. The newest entry runs until now.
pub fn jetting_periods(d: &AppData, vid: &str) -> Vec<JettingPeriod> {
    let mut entries: Vec<(Date, &JettingEntry)> = d.jetting.iter().filter(|e| e.vehicle_id == vid).filter_map(|e| Date::parse(&e.date).map(|x| (x, e))).collect();
    entries.sort_by_key(|a| a.0);
    let readings: Vec<(Date, f64)> = d.temps.iter().filter(|t| t.vehicle_id == vid).map(|t| (date::local_date(t.time), t.temp_c)).collect();
    let mut out: Vec<JettingPeriod> = entries
        .iter()
        .enumerate()
        .map(|(i, (from, e))| {
            let until = entries.get(i + 1).map(|x| x.0);
            let vals: Vec<f64> = readings.iter().filter(|(dd, _)| dd >= from && until.is_none_or(|u| *dd < u)).map(|x| x.1).collect();
            JettingPeriod { entry: (*e).clone(), until, temps: summary(&vals) }
        })
        .collect();
    out.reverse();
    out
}

// ---------------------------------------------------------------- Tyres

#[derive(Clone, Debug)]
#[allow(dead_code)] // As in the Android app; kept for completeness.
pub struct TyreStatus {
    pub position: TyrePosition,
    pub fitted: Option<TyreEntry>,
    pub km_on_tyre: Option<f64>,
    pub last_check: Option<TyreEntry>,
}

pub fn tyre_status(d: &AppData, vid: &str, position: TyrePosition) -> TyreStatus {
    let mut list: Vec<&TyreEntry> = d.tyres.iter().filter(|t| t.vehicle_id == vid && t.position == position).collect();
    list.sort_by(|a, b| a.date.cmp(&b.date).then(a.odometer.unwrap_or(0.0).total_cmp(&b.odometer.unwrap_or(0.0))));
    let fitted = list.iter().rev().find(|t| t.event == TyreEvent::Fitted).map(|t| (*t).clone());
    // Checks of an older tyre don't describe the one that's on now.
    let last_check = list.iter().rev().find(|t| t.event == TyreEvent::Check && fitted.as_ref().is_none_or(|f| t.date >= f.date)).map(|t| (*t).clone());
    let now = current_km(d, vid);
    let km = match (fitted.as_ref().and_then(|f| f.odometer), now) {
        (Some(from), Some(n)) if n >= from => Some(n - from),
        _ => None,
    };
    TyreStatus { position, fitted, km_on_tyre: km, last_check }
}

/// The production date from a DOT date code (the last four digits: week then year), as the Monday
/// of that week. None for anything that isn't a plausible code.
pub fn dot_date(code: &str) -> Option<Date> {
    let digits: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 4 {
        return None;
    }
    let last = &digits[digits.len() - 4..];
    let week: u32 = last[..2].parse().ok()?;
    let year: i32 = 2000 + last[2..].parse::<i32>().ok()?;
    if !(1..=53).contains(&week) {
        return None;
    }
    Date::iso_week_monday(year, week)
}

/// A tyre's age in whole months from its DOT code, or None.
pub fn dot_age_months(code: &str, today: Date) -> Option<i64> {
    let d = dot_date(code)?;
    if d > today { None } else { Some(d.months_until(today)) }
}

// ---------------------------------------------------------------- Pre-ride checklists

/// A vehicle's checklist in its own order.
pub fn checklist_for(d: &AppData, vid: &str) -> Vec<ChecklistItem> {
    let mut v: Vec<ChecklistItem> = d.checklist.iter().filter(|c| c.vehicle_id == vid).cloned().collect();
    v.sort_by(|a, b| a.order.cmp(&b.order).then(a.text.to_lowercase().cmp(&b.text.to_lowercase())));
    v
}

// ---------------------------------------------------------------- Yearly report

/// Kilometres ridden in [year]: the increases between consecutive odometer values inside the year,
/// plus the part of a stretch spanning New Year that falls in it (spread evenly over the days).
pub fn km_in_year(points: &[OdoPoint], year: i32) -> f64 {
    let start = Date { y: year, m: 1, d: 1 };
    let end = Date { y: year + 1, m: 1, d: 1 };
    let mut total = 0.0;
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let dkm = b.km - a.km;
        if dkm <= 0.0 {
            continue;
        }
        if b.date >= start && a.date < end {
            let days = a.date.days_until(b.date);
            if days <= 0 {
                if a.date >= start {
                    total += dkm;
                }
                continue;
            }
            let from = if a.date < start { start } else { a.date };
            let to = if b.date > end { end } else { b.date };
            let in_year = from.days_until(to).max(0);
            total += dkm * in_year as f64 / days as f64;
        }
    }
    total
}

/// The years a vehicle has anything logged in, newest first (always at least the current year).
pub fn logged_years(d: &AppData, vid: &str, today: Date) -> Vec<i32> {
    let mut dates: Vec<&str> = vec![];
    dates.extend(d.fuel.iter().filter(|x| x.vehicle_id == vid).map(|x| x.date.as_str()));
    dates.extend(d.services.iter().filter(|x| x.vehicle_id == vid).map(|x| x.date.as_str()));
    dates.extend(d.mods.iter().filter(|x| x.vehicle_id == vid).map(|x| x.date.as_str()));
    dates.extend(d.odometer.iter().filter(|x| x.vehicle_id == vid).map(|x| x.date.as_str()));
    dates.extend(d.trips.iter().filter(|x| x.vehicle_id == vid).map(|x| x.date.as_str()));
    dates.extend(d.tyres.iter().filter(|x| x.vehicle_id == vid).map(|x| x.date.as_str()));
    dates.extend(d.jetting.iter().filter(|x| x.vehicle_id == vid).map(|x| x.date.as_str()));
    let mut years: Vec<i32> = dates.iter().filter_map(|s| Date::parse(s).map(|x| x.y)).collect();
    years.push(today.y);
    years.sort_unstable_by(|a, b| b.cmp(a));
    years.dedup();
    years
}

/// One service, mod or tyre line in the yearly report.
#[derive(Clone, Debug)]
pub struct ReportLine {
    pub date: String,
    pub odometer: Option<f64>,
    pub text: String,
    pub cost: Option<f64>,
    pub position: Option<TyrePosition>,
}

#[derive(Clone, Debug)]
pub struct YearReport {
    pub vehicle: Vehicle,
    pub year: i32,
    pub km_ridden: f64,
    pub odometer_at_end: Option<f64>,
    pub fills: usize,
    pub litres: f64,
    pub fuel_cost: f64,
    pub avg_per100: Option<f64>,
    pub costs_by_category: Vec<(CostCategory, f64)>,
    pub total_cost: f64,
    pub services: Vec<ReportLine>,
    pub mods: Vec<ReportLine>,
    pub tyres: Vec<ReportLine>,
    pub jetting_changes: usize,
    pub temp_readings: usize,
    pub checks: usize,
}

fn in_year(d: Option<&str>, year: i32) -> bool {
    date::parse(d).is_some_and(|x| x.y == year)
}

/// The yearly report for [vid] in [year], or None when the vehicle doesn't exist.
pub fn year_report(d: &AppData, vid: &str, year: i32) -> Option<YearReport> {
    let v = d.vehicle(vid)?.clone();
    let points = odo_points(d, vid);
    let year_end = Date { y: year, m: 12, d: 31 };
    let fills: Vec<&FuelEntry> = d.fuel.iter().filter(|f| f.vehicle_id == vid && in_year(Some(&f.date), year)).collect();
    let segments: Vec<FuelSegment> = fuel_segments(&vehicle_fuel(d, vid)).into_iter().filter(|s| in_year(Some(&s.to.date), year)).collect();
    let costs: Vec<CostLine> = cost_lines(d, vid).into_iter().filter(|c| in_year(c.date.as_deref(), year)).collect();
    let by_category: Vec<(CostCategory, f64)> = CostCategory::ALL.iter().map(|c| (*c, costs.iter().filter(|x| x.category == *c).map(|x| x.amount).sum::<f64>())).filter(|x| x.1 > 0.0).collect();
    let item_names: HashMap<&str, &str> = d.service_items.iter().map(|i| (i.id.as_str(), i.name.as_str())).collect();
    let part_names: HashMap<&str, &str> = d.parts.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect();
    let mut services: Vec<&ServiceRecord> = d.services.iter().filter(|s| s.vehicle_id == vid && in_year(Some(&s.date), year)).collect();
    services.sort_by(|a, b| a.date.cmp(&b.date));
    let services = services
        .into_iter()
        .map(|s| {
            let mut what: Vec<String> = s.item_ids.iter().filter_map(|i| item_names.get(i.as_str()).map(|x| x.to_string())).collect();
            what.extend(s.parts.iter().filter_map(|p| part_names.get(p.part_id.as_str()).map(|n| if p.quantity > 1 { format!("{n} x{}", p.quantity) } else { n.to_string() })));
            let mut text = what.join(", ");
            if text.trim().is_empty() {
                text = s.notes.lines().next().unwrap_or("").to_string();
            }
            let cost = s.labour_cost.unwrap_or(0.0) + s.other_parts_cost.unwrap_or(0.0) + parts_cost(d, &s.parts);
            ReportLine { date: s.date.clone(), odometer: s.odometer, text, cost: (cost > 0.0).then_some(cost), position: None }
        })
        .collect();
    let mut mods: Vec<&Mod> = d.mods.iter().filter(|m| m.vehicle_id == vid && in_year(Some(&m.date), year)).collect();
    mods.sort_by(|a, b| a.date.cmp(&b.date));
    let mods = mods
        .into_iter()
        .map(|m| {
            let cost = m.cost.unwrap_or(0.0) + parts_cost(d, &m.parts);
            ReportLine { date: m.date.clone(), odometer: m.odometer, text: m.title.clone(), cost: (cost > 0.0).then_some(cost), position: None }
        })
        .collect();
    let mut tyres: Vec<&TyreEntry> = d.tyres.iter().filter(|t| t.vehicle_id == vid && t.event == TyreEvent::Fitted && in_year(Some(&t.date), year)).collect();
    tyres.sort_by(|a, b| a.date.cmp(&b.date));
    let tyres = tyres
        .into_iter()
        .map(|t| {
            let text = [&t.brand, &t.model, &t.size].iter().filter(|s| !s.trim().is_empty()).map(|s| s.as_str()).collect::<Vec<_>>().join(" ");
            ReportLine { date: t.date.clone(), odometer: t.odometer, text, cost: t.cost, position: Some(t.position) }
        })
        .collect();
    Some(YearReport {
        vehicle: v,
        year,
        km_ridden: km_in_year(&points, year),
        odometer_at_end: points.iter().rev().find(|p| p.date <= year_end).map(|p| p.km),
        fills: fills.len(),
        litres: fills.iter().map(|f| f.litres).sum(),
        fuel_cost: fills.iter().map(|f| fuel_cost(f)).sum(),
        avg_per100: average_per100(&segments),
        total_cost: by_category.iter().map(|x| x.1).sum(),
        costs_by_category: by_category,
        services,
        mods,
        tyres,
        jetting_changes: d.jetting.iter().filter(|j| j.vehicle_id == vid && in_year(Some(&j.date), year)).count(),
        temp_readings: d.temps.iter().filter(|t| t.vehicle_id == vid && date::local_date(t.time).y == year).count(),
        checks: d.checks.iter().filter(|c| c.vehicle_id == vid && date::local_date(c.time).y == year).count(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(id: &str, date: &str, odo: Option<f64>, litres: f64, full: bool) -> FuelEntry {
        FuelEntry { id: id.into(), vehicle_id: "v".into(), date: date.into(), odometer: odo, litres, full_tank: full, ..Default::default() }
    }

    #[test]
    fn full_to_full() {
        let e = [fill("a", "2026-01-01", Some(1000.0), 5.0, true), fill("b", "2026-01-05", Some(1100.0), 2.0, false), fill("c", "2026-01-10", Some(1200.0), 3.0, true)];
        let refs: Vec<&FuelEntry> = e.iter().collect();
        let s = fuel_segments(&refs);
        assert_eq!(s.len(), 1);
        assert!((s[0].per100() - 2.5).abs() < 1e-9);
        // A fill without odometer in the interval counts.
        let e2 = [fill("a", "2026-01-01", Some(1000.0), 5.0, true), fill("x", "2026-01-03", None, 1.0, false), fill("c", "2026-01-10", Some(1200.0), 3.0, true)];
        let refs: Vec<&FuelEntry> = e2.iter().collect();
        assert!((fuel_segments(&refs)[0].litres - 4.0).abs() < 1e-9);
        // A gauge swap is left out.
        let e3 = [fill("a", "2026-01-01", Some(1000.0), 5.0, true), fill("c", "2026-01-10", Some(1000.0), 3.0, true)];
        let refs: Vec<&FuelEntry> = e3.iter().collect();
        assert!(fuel_segments(&refs).is_empty());
    }

    #[test]
    fn home_and_public() {
        let e = |l: f64, total: Option<f64>, price: Option<f64>, home: bool| FuelEntry { litres: l, total, price_per_litre: price, at_home: Some(home), ..Default::default() };
        let list = [e(2.0, Some(0.6), None, true), e(2.0, None, None, true), e(1.0, None, Some(0.7), false)];
        let refs: Vec<&FuelEntry> = list.iter().collect();
        assert_eq!(charge_place(&refs, true), Some(ChargePlace { kwh: 4.0, per_kwh: Some(0.3) }));
        assert!((charge_place(&refs, false).unwrap().per_kwh.unwrap() - 0.7).abs() < 1e-9);
        assert_eq!(charge_place(&refs[..1], false), None);
    }

    #[test]
    fn ridden_ignores_swaps() {
        let p = |d: &str, km: f64| OdoPoint { date: Date::parse(d).unwrap(), km };
        assert_eq!(ridden(&[p("2026-01-01", 100.0), p("2026-01-02", 200.0), p("2026-01-03", 10.0), p("2026-01-04", 50.0)]), 140.0);
        // New Year split by days.
        let k = km_in_year(&[p("2025-12-22", 0.0), p("2026-01-11", 200.0)], 2026);
        assert!((k - 100.0).abs() < 1e-9);
    }

    #[test]
    fn due_states() {
        let mut d = AppData::new();
        d.vehicles.push(Vehicle { id: "v".into(), name: "A".into(), ..Default::default() });
        let item = ServiceItem { id: "i".into(), vehicle_id: "v".into(), name: "Plug".into(), interval_km: Some(1000.0), baseline_km: Some(0.0), ..Default::default() };
        d.service_items.push(item.clone());
        d.odometer.push(OdometerReading { id: "o".into(), vehicle_id: "v".into(), date: "2026-01-01".into(), km: 800.0, note: String::new() });
        let today = Date::parse("2026-01-02").unwrap();
        let r = due(&d, &item, 14, 300.0, today, current_km(&d, "v"), None);
        assert_eq!(r.state, DueState::Soon);
        assert_eq!(r.km_left, Some(200.0));
        d.odometer.push(OdometerReading { id: "o2".into(), vehicle_id: "v".into(), date: "2026-01-02".into(), km: 1001.0, note: String::new() });
        assert_eq!(due(&d, &item, 14, 300.0, today, current_km(&d, "v"), None).state, DueState::Overdue);
    }

    #[test]
    fn dot() {
        assert_eq!(dot_date("DOT XXXX 2423").unwrap().iso(), "2023-06-12");
        assert!(dot_date("5523").is_none());
        assert!(dot_date("12").is_none());
    }

    #[test]
    fn stock() {
        let mut d = AppData::new();
        d.parts.push(Part { id: "p".into(), name: "Belt".into(), quantity: 3, ..Default::default() });
        apply_stock_change(&mut d, &[], &[PartUse { part_id: "p".into(), quantity: 2 }]);
        assert_eq!(d.parts[0].quantity, 1);
        apply_stock_change(&mut d, &[PartUse { part_id: "p".into(), quantity: 2 }], &[]);
        assert_eq!(d.parts[0].quantity, 3);
    }
}
