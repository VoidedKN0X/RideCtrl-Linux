// SPDX-License-Identifier: GPL-3.0-only
//! Everything RideCtrl stores (Models.kt), as plain serializable data. All distances are
//! kilometres, volumes litres, temperatures °C; dates are ISO yyyy-MM-dd strings (local dates)
//! and moments are epoch millis. Money is stored as typed, in the currency chosen in Settings.
//! The field and enum names are the Android app's, so backups move between the two.

use serde::{Deserialize, Serialize};

use crate::i18n::t;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default, Hash)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EngineType {
    #[default]
    TwoStrokePremix,
    TwoStrokeInjection,
    FourStroke,
    Electric,
}

impl EngineType {
    pub const ALL: [EngineType; 4] = [EngineType::TwoStrokePremix, EngineType::TwoStrokeInjection, EngineType::FourStroke, EngineType::Electric];
    pub fn is_two_stroke(self) -> bool {
        matches!(self, EngineType::TwoStrokePremix | EngineType::TwoStrokeInjection)
    }
    /// Whether a new vehicle with this engine is offered a starting service list (not electric).
    pub fn has_starter_list(self) -> bool {
        self.is_two_stroke() || self == EngineType::FourStroke
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SpecField {
    pub key: String,
    pub value: String,
    pub source: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Vehicle {
    pub id: String,
    pub name: String,
    pub make: String,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    pub engine: EngineType,
    pub plate: String,
    /// VIN or frame number; shown only after a tap.
    pub vin: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purchase_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purchase_price: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo: Option<String>,
    pub notes: String,
    /// Premix: the ratio this vehicle normally runs (40 means 40:1), and the oil used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub premix_ratio: Option<i32>,
    pub oil_brand: String,
    /// The specs sheet: every field is filled in by the user, nothing is "official".
    pub specs: Vec<SpecField>,
    pub created: i64,
}

impl Vehicle {
    /// Electric vehicles log charges in kWh where the others log fills in litres.
    pub fn is_electric(&self) -> bool {
        self.engine == EngineType::Electric
    }
}

fn yes() -> bool {
    true
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct FuelEntry {
    pub id: String,
    pub vehicle_id: String,
    pub date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub odometer: Option<f64>,
    /// Litres; for an electric vehicle kilowatt-hours (and the price is per kWh).
    pub litres: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price_per_litre: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<f64>,
    pub station: String,
    #[serde(default = "yes")]
    pub full_tank: bool,
    /// Premix ratio used for this fill (40 means 40:1), if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub premix_ratio: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oil_ml: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oil_cost: Option<f64>,
    pub notes: String,
    /// Electric: charged at home (true) or at a public charger (false); None when not said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_home: Option<bool>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct OdometerReading {
    pub id: String,
    pub vehicle_id: String,
    pub date: String,
    pub km: f64,
    pub note: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Trip {
    pub id: String,
    pub vehicle_id: String,
    pub date: String,
    pub km: f64,
    pub purpose: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ServiceItem {
    pub id: String,
    pub vehicle_id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval_km: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval_days: Option<i32>,
    pub notes: String,
    /// When it was last done before RideCtrl knew about it (used until a service record includes it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline_km: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DoneBy {
    #[default]
    Me,
    Shop,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartUse {
    pub part_id: String,
    #[serde(default = "one")]
    pub quantity: i32,
}

fn one() -> i32 {
    1
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ServiceRecord {
    pub id: String,
    pub vehicle_id: String,
    pub date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub odometer: Option<f64>,
    pub item_ids: Vec<String>,
    pub parts: Vec<PartUse>,
    /// Parts that didn't come from the inventory. Inventory parts are counted from their own price.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_parts_cost: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labour_cost: Option<f64>,
    pub done_by: DoneBy,
    pub shop: String,
    pub photos: Vec<String>,
    pub notes: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Part {
    pub id: String,
    pub name: String,
    pub brand: String,
    pub part_number: String,
    pub where_bought: String,
    /// Price per piece.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    pub quantity: i32,
    pub vehicle_ids: Vec<String>,
    /// Warn when the stock is at or below this number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low_stock_at: Option<i32>,
    pub notes: String,
}

impl Part {
    pub fn is_low(&self) -> bool {
        self.low_stock_at.is_some_and(|l| self.quantity <= l)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Mod {
    pub id: String,
    pub vehicle_id: String,
    pub date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub odometer: Option<f64>,
    pub title: String,
    pub description: String,
    pub parts: Vec<PartUse>,
    /// Cost besides inventory parts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    pub before_photos: Vec<String>,
    pub after_photos: Vec<String>,
    pub tuning_notes: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RideType {
    #[default]
    City,
    Highway,
    Uphill,
    Idle,
    Mixed,
}

impl RideType {
    pub const ALL: [RideType; 5] = [RideType::City, RideType::Highway, RideType::Uphill, RideType::Idle, RideType::Mixed];
    pub fn key(self) -> &'static str {
        match self {
            RideType::City => "city",
            RideType::Highway => "highway",
            RideType::Uphill => "uphill",
            RideType::Idle => "idle",
            RideType::Mixed => "mixed",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TempReading {
    pub id: String,
    pub vehicle_id: String,
    pub time: i64,
    pub temp_c: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub odometer: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ambient_c: Option<f64>,
    pub ride_type: RideType,
    /// The setup at the time (jetting, exhaust...), used to group readings.
    pub setup: String,
    pub notes: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DocType {
    #[default]
    Insurance,
    Registration,
    Inspection,
    Other,
}

impl DocType {
    pub const ALL: [DocType; 4] = [DocType::Insurance, DocType::Registration, DocType::Inspection, DocType::Other];
}

fn thirty() -> i32 {
    30
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct VehicleDoc {
    pub id: String,
    pub vehicle_id: String,
    #[serde(rename = "type")]
    pub kind: DocType,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expiry: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    /// Warn this many days before it expires.
    #[serde(default = "thirty")]
    pub warn_days: i32,
    pub photos: Vec<String>,
    pub notes: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct VehicleNote {
    pub id: String,
    pub vehicle_id: String,
    pub date: String,
    pub text: String,
}

/// What the spark plug's insulator looks like after a run: the classic read of a 2-stroke's mixture.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PlugColour {
    White,
    LightTan,
    Tan,
    DarkBrown,
    BlackDry,
    BlackWet,
}

impl PlugColour {
    pub const ALL: [PlugColour; 6] = [PlugColour::White, PlugColour::LightTan, PlugColour::Tan, PlugColour::DarkBrown, PlugColour::BlackDry, PlugColour::BlackWet];
}

/// One carburettor setting tried on a date: jets, needle clip position, the weather it was tried in
/// and how the plug looked. It stays in use until the next entry for the same vehicle.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct JettingEntry {
    pub id: String,
    pub vehicle_id: String,
    pub date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub odometer: Option<f64>,
    pub main_jet: String,
    pub idle_jet: String,
    pub needle_clip: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ambient_c: Option<f64>,
    /// Relative humidity in %.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub humidity: Option<i32>,
    pub weather: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plug_colour: Option<PlugColour>,
    pub notes: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TyrePosition {
    #[default]
    Front,
    Rear,
}

impl TyrePosition {
    pub const ALL: [TyrePosition; 2] = [TyrePosition::Front, TyrePosition::Rear];
}

/// A tyre log entry: a new tyre fitted, or a check of pressure and tread on the tyre that's on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TyreEvent {
    Fitted,
    #[default]
    Check,
}

impl TyreEvent {
    pub const ALL: [TyreEvent; 2] = [TyreEvent::Fitted, TyreEvent::Check];
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TyreEntry {
    pub id: String,
    pub vehicle_id: String,
    pub position: TyrePosition,
    pub event: TyreEvent,
    pub date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub odometer: Option<f64>,
    pub brand: String,
    pub model: String,
    pub size: String,
    /// The DOT date code on the sidewall: week and year, "2423" is week 24 of 2023.
    pub dot_code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    /// Pressure in bar and tread depth in mm, as measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressure_bar: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tread_mm: Option<f64>,
    pub notes: String,
}

/// One thing to check before a ride, in a vehicle's own pre-ride checklist.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ChecklistItem {
    pub id: String,
    pub vehicle_id: String,
    pub text: String,
    pub order: i32,
}

/// A pre-ride check that was done: which items were on the list then and which of them were OK.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct PreRideCheck {
    pub id: String,
    pub vehicle_id: String,
    pub time: i64,
    /// The items as they were worded at the time.
    pub items: Vec<String>,
    /// Indexes into [items] that were ticked OK.
    pub ok: Vec<i32>,
    pub notes: String,
}

fn v1() -> i32 {
    1
}

/// The whole store: one JSON file.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct AppData {
    #[serde(default = "v1")]
    pub version: i32,
    pub vehicles: Vec<Vehicle>,
    pub fuel: Vec<FuelEntry>,
    pub odometer: Vec<OdometerReading>,
    pub trips: Vec<Trip>,
    pub service_items: Vec<ServiceItem>,
    pub services: Vec<ServiceRecord>,
    pub parts: Vec<Part>,
    pub mods: Vec<Mod>,
    pub temps: Vec<TempReading>,
    pub docs: Vec<VehicleDoc>,
    pub notes: Vec<VehicleNote>,
    pub jetting: Vec<JettingEntry>,
    pub tyres: Vec<TyreEntry>,
    pub checklist: Vec<ChecklistItem>,
    pub checks: Vec<PreRideCheck>,
}

impl AppData {
    pub fn new() -> Self {
        AppData { version: 1, ..Default::default() }
    }

    /// Every photo file name referenced anywhere.
    pub fn photo_names(&self) -> std::collections::BTreeSet<String> {
        let mut s = std::collections::BTreeSet::new();
        for v in &self.vehicles {
            if let Some(p) = &v.photo {
                s.insert(p.clone());
            }
        }
        for x in &self.services {
            s.extend(x.photos.iter().cloned());
        }
        for m in &self.mods {
            s.extend(m.before_photos.iter().cloned());
            s.extend(m.after_photos.iter().cloned());
        }
        for d in &self.docs {
            s.extend(d.photos.iter().cloned());
        }
        s
    }

    pub fn vehicle(&self, id: &str) -> Option<&Vehicle> {
        self.vehicles.iter().find(|v| v.id == id)
    }

    /// Removes a vehicle and everything that belongs only to it. Parts stay, minus the link.
    pub fn remove_vehicle(&mut self, id: &str) {
        self.vehicles.retain(|v| v.id != id);
        self.fuel.retain(|x| x.vehicle_id != id);
        self.odometer.retain(|x| x.vehicle_id != id);
        self.trips.retain(|x| x.vehicle_id != id);
        self.service_items.retain(|x| x.vehicle_id != id);
        self.services.retain(|x| x.vehicle_id != id);
        for p in &mut self.parts {
            p.vehicle_ids.retain(|v| v != id);
        }
        self.mods.retain(|x| x.vehicle_id != id);
        self.temps.retain(|x| x.vehicle_id != id);
        self.docs.retain(|x| x.vehicle_id != id);
        self.notes.retain(|x| x.vehicle_id != id);
        self.jetting.retain(|x| x.vehicle_id != id);
        self.tyres.retain(|x| x.vehicle_id != id);
        self.checklist.retain(|x| x.vehicle_id != id);
        self.checks.retain(|x| x.vehicle_id != id);
    }

    /// The main vehicle: the one chosen in Settings, else the first one added.
    pub fn main_vehicle(&self, main_id: Option<&str>) -> Option<&Vehicle> {
        main_id.and_then(|m| self.vehicle(m)).or_else(|| self.vehicles.iter().min_by_key(|v| v.created))
    }
}

/// A new random id (a UUID, like the Android app's).
pub fn new_id() -> String {
    use rand::RngCore;
    let mut b = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// The editable 2-stroke scooter starting list: (name, note). Every interval is blank.
pub fn scooter_template() -> Vec<(&'static str, Option<&'static str>)> {
    vec![
    (t("Spark plug"), None),
    (t("Drive belt"), None),
    (t("Variator rollers and sliders"), None),
    (t("Clutch shoes and bell inspection"), None),
    (t("Gear (transmission) oil"), None),
    (t("Air filter"), None),
    (t("Fuel filter"), None),
    (t("Brake pads/shoes front"), None),
    (t("Brake pads/shoes rear"), None),
    (t("Brake fluid"), None),
    (t("Tyre front"), Some(t("Keep your tyre sizes and pressures in the specs sheet."))),
    (t("Tyre rear"), Some(t("Keep your tyre sizes and pressures in the specs sheet."))),
    (t("Carburettor clean / tune"), None),
    (t("Exhaust decoke"), None),
    (t("Cable lubrication"), None),
    (t("Battery"), None),
    ]
}

/// The editable 4-stroke scooter starting list (GY6-type engines). Every interval is blank.
pub fn four_stroke_template() -> Vec<(&'static str, Option<&'static str>)> {
    vec![
    (t("Engine oil change"), Some(t("Check the level on the dipstick between changes."))),
    (t("Oil strainer screen clean"), None),
    (t("Valve clearance check / adjust"), Some(t("Check with the engine cold. Keep your clearances in the specs sheet."))),
    (t("Spark plug"), None),
    (t("Drive belt"), None),
    (t("Variator rollers and sliders"), None),
    (t("Clutch shoes and bell inspection"), None),
    (t("Gear (transmission) oil"), None),
    (t("Air filter"), None),
    (t("Fuel filter"), None),
    (t("Brake pads/shoes front"), None),
    (t("Brake pads/shoes rear"), None),
    (t("Brake fluid"), None),
    (t("Tyre front"), Some(t("Keep your tyre sizes and pressures in the specs sheet."))),
    (t("Tyre rear"), Some(t("Keep your tyre sizes and pressures in the specs sheet."))),
    (t("Carburettor clean / tune"), None),
    (t("Cable lubrication"), None),
    (t("Battery"), None),
    ]
}

/// The starting list that fits [engine]: the 4-stroke list for a 4-stroke, the 2-stroke list otherwise.
pub fn starter_list_for(engine: EngineType) -> Vec<(&'static str, Option<&'static str>)> {
    if engine == EngineType::FourStroke { four_stroke_template() } else { scooter_template() }
}

/// The specs sheet's fields, in order: (key, label).
pub fn spec_keys() -> Vec<(&'static str, &'static str)> {
    vec![
    ("tyre_front", t("Tyre size front")),
    ("tyre_rear", t("Tyre size rear")),
    ("pressure_front", t("Tyre pressure front")),
    ("pressure_rear", t("Tyre pressure rear")),
    ("spark_plug", t("Spark plug type")),
    ("plug_gap", t("Spark plug gap")),
    ("main_jet", t("Main jet")),
    ("pilot_jet", t("Pilot jet")),
    ("needle_clip", t("Needle clip position")),
    ("rollers", t("Roller weights")),
    ("belt", t("Belt part number")),
    ("bulbs", t("Bulb types")),
    ("gear_oil", t("Gear oil and capacity")),
    ("two_stroke_oil", t("2-stroke oil")),
    ("fuel_tank", t("Fuel tank capacity")),
    ("brake_fluid", t("Brake fluid")),
    ("torques", t("Torque values (N·m)")),
    ("other", t("Other")),
    ]
}

/// The starting pre-ride checklist for a vehicle, by engine type. The user can change every item.
pub fn starter_checklist(engine: EngineType) -> Vec<&'static str> {
    let mut v = vec![t("Tyre pressure and condition"), t("Front and rear brakes"), t("Lights, indicators and brake light"), t("Horn"), t("Mirrors"), t("Throttle snaps back")];
    match engine {
        EngineType::FourStroke => v.push(t("Engine oil level")),
        EngineType::TwoStrokeInjection => v.push(t("2-stroke oil tank level")),
        _ => {}
    }
    v.push(if engine == EngineType::Electric { t("Battery charge") } else { t("Fuel level") });
    v.push(t("No leaks under the vehicle"));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_android_json() {
        let j = r#"{"version":1,"vehicles":[{"id":"a","name":"Booster","engine":"TWO_STROKE_PREMIX","premixRatio":40,"created":5}],
            "fuel":[{"id":"f","vehicleId":"a","date":"2026-01-02","odometer":100.0,"litres":5.5,"fullTank":false}],
            "docs":[{"id":"d","vehicleId":"a","type":"INSPECTION"}],"unknown":1}"#;
        let d: AppData = serde_json::from_str(j).unwrap();
        assert_eq!(d.vehicles[0].premix_ratio, Some(40));
        assert!(!d.fuel[0].full_tank);
        assert_eq!(d.docs[0].kind, DocType::Inspection);
        assert_eq!(d.docs[0].warn_days, 30);
        let s = serde_json::to_string(&d).unwrap();
        assert!(s.contains("\"vehicleId\":\"a\""));
        assert!(s.contains("\"type\":\"INSPECTION\""));
        let f: FuelEntry = serde_json::from_str(r#"{"id":"x","vehicleId":"a","date":"2026-01-01","litres":1}"#).unwrap();
        assert!(f.full_tank);
    }

    #[test]
    fn ids() {
        let a = new_id();
        assert_eq!(a.len(), 36);
        assert_ne!(a, new_id());
    }
}
