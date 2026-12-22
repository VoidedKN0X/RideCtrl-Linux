// SPDX-License-Identifier: GPL-3.0-only
//! The names of RideCtrl's kinds of things, in the phone's language.

use crate::data::model::*;
use crate::data::stats::CostCategory;
use crate::i18n::t;

pub fn engine(e: EngineType) -> &'static str {
    match e {
        EngineType::TwoStrokePremix => t("2-stroke, premix"),
        EngineType::TwoStrokeInjection => t("2-stroke, oil injection"),
        EngineType::FourStroke => t("4-stroke"),
        EngineType::Electric => t("Electric"),
    }
}

pub fn ride_type(r: RideType) -> &'static str {
    match r {
        RideType::City => t("City"),
        RideType::Highway => t("Highway / main road"),
        RideType::Uphill => t("Uphill"),
        RideType::Idle => t("Idling"),
        RideType::Mixed => t("Mixed"),
    }
}

pub fn doc_type(d: DocType) -> &'static str {
    match d {
        DocType::Insurance => t("Insurance"),
        DocType::Registration => t("Registration / plate"),
        DocType::Inspection => t("Inspection"),
        DocType::Other => t("Other"),
    }
}

pub fn cost(c: CostCategory) -> &'static str {
    match c {
        CostCategory::Purchase => t("Purchase"),
        CostCategory::Fuel => t("Fuel"),
        CostCategory::Oil => t("Oil"),
        CostCategory::Maintenance => t("Maintenance"),
        CostCategory::Parts => t("Parts"),
        CostCategory::Mods => t("Mods"),
        CostCategory::Tyres => t("Tyres"),
        CostCategory::Documents => t("Documents"),
    }
}

/// [cost], where an electric vehicle's energy is charging, not fuel.
pub fn cost_for(c: CostCategory, electric: bool) -> &'static str {
    if electric && c == CostCategory::Fuel { t("Charging") } else { cost(c) }
}

pub fn plug(p: Option<PlugColour>) -> &'static str {
    match p {
        None => t("Not checked"),
        Some(PlugColour::White) => t("White"),
        Some(PlugColour::LightTan) => t("Light tan"),
        Some(PlugColour::Tan) => t("Tan / chocolate brown"),
        Some(PlugColour::DarkBrown) => t("Dark brown"),
        Some(PlugColour::BlackDry) => t("Black, dry (sooty)"),
        Some(PlugColour::BlackWet) => t("Black, wet (oily)"),
    }
}

pub fn tyre_position(p: TyrePosition) -> &'static str {
    match p {
        TyrePosition::Front => t("Front tyre"),
        TyrePosition::Rear => t("Rear tyre"),
    }
}

pub fn tyre_event(e: TyreEvent) -> &'static str {
    match e {
        TyreEvent::Fitted => t("New tyre fitted"),
        TyreEvent::Check => t("Pressure / tread check"),
    }
}
