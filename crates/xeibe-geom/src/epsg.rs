//! Built-in EPSG facts, from `xeibe-crs` (generated from the EPSG dataset by
//! `scripts/gen_crs_tables.py`, so there is no PROJ dependency). User tables
//! can extend or override it.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FirstAxis {
    /// Easting / longitude first (x/y).
    EastOrLon,
    /// Northing / latitude first (y/x) — authority order requires a swap.
    NorthOrLat,
    /// Westing/southing etc.: swapping alone does not normalize (warning).
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrsInfo {
    pub first_axis: FirstAxis,
    pub dimension: u8,
    pub geographic: bool,
    /// Area of use in CRS units and **authority axis order** — used by the
    /// axis-order range check. The built-in table fills it in for geographic
    /// CRSs only; a projected CRS's comes from [`CrsTable::area_of_use`].
    pub area_of_use: Option<[f64; 4]>,
    /// Linear unit in metres (projected CRSs), for `ArcByCenterPoint` radii.
    pub linear_unit_m: Option<f64>,
}

/// Lookup table: built-in data plus user additions.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CrsTable {
    user: Vec<(String, String, CrsInfo)>,
}

impl CrsTable {
    pub fn builtin() -> Self {
        // The built-in half is a `static` in `xeibe-crs`; nothing to load.
        CrsTable { user: Vec::new() }
    }

    pub fn with_user_entries(mut self, entries: Vec<(String, String, CrsInfo)>) -> Self {
        self.user.extend(entries);
        self
    }

    pub fn get(&self, authority: &str, code: &str) -> Option<CrsInfo> {
        // A user entry wins over the built-in one, and later entries win over
        // earlier ones, so search from the back.
        if let Some((_, _, info)) = self
            .user
            .iter()
            .rev()
            .find(|(a, c, _)| a.eq_ignore_ascii_case(authority) && c == code)
        {
            return Some(info.clone());
        }
        if !authority.eq_ignore_ascii_case("EPSG") {
            return None;
        }
        CrsInfo::from_record(xeibe_crs::get(code.parse().ok()?)?).into()
    }

    /// The CRS's area of use in its own units and authority axis order, for
    /// the axis-order range check: a user entry's as given, a built-in
    /// geographic CRS's as EPSG publishes it, and a built-in projected CRS's
    /// as EPSG's box (in degrees) comes out of the CRS's projection.
    pub fn area_of_use(&self, authority: &str, code: &str) -> Option<[f64; 4]> {
        let info = self.get(authority, code)?;
        let user = self
            .user
            .iter()
            .any(|(a, c, _)| a.eq_ignore_ascii_case(authority) && c == code);
        if info.area_of_use.is_some() || user || info.geographic {
            return info.area_of_use;
        }
        projected_area(code.parse().ok()?)
    }
}

/// [`projected_area_uncached`], once per code: the range check asks for each
/// decision, and parsing the CRS's PROJJSON costs more than the check.
fn projected_area(code: u32) -> Option<[f64; 4]> {
    static CACHE: LazyLock<Mutex<HashMap<u32, Option<[f64; 4]>>>> = LazyLock::new(Default::default);
    if let Some(area) = CACHE.lock().ok()?.get(&code) {
        return *area;
    }
    let area = projected_area_uncached(code);
    CACHE.lock().ok()?.insert(code, area);
    area
}

/// EPSG's area of use of a projected CRS (a WGS 84 box) through the CRS's
/// projection, on its own ellipsoid with no datum change: the few hundred
/// metres that would make are far less than any area's margin. `None` for
/// what it can't place: a box across the antimeridian, a CRS whose axes
/// aren't easting and northing (south-orientated Transverse Mercator,
/// Krovak's southing and westing), or one the projection engine lacks.
fn projected_area_uncached(code: u32) -> Option<[f64; 4]> {
    let record = xeibe_crs::get(code)?;
    if record.kind.is_geographic() {
        return None;
    }
    let north_first = match record.first_axis {
        xeibe_crs::FirstAxis::NorthOrLat => true,
        xeibe_crs::FirstAxis::EastOrLon => false,
        xeibe_crs::FirstAxis::Other => return None,
    };
    let [south, west, north, east] = record.area_wgs84?.map(f64::from);
    if west > east {
        return None;
    }
    let crs = xeibe_reproject::Crs::from_epsg(code).ok()?;
    let projection = xeibe_reproject::Projection::new(&crs).ok()?;
    if projection.crs_is_angular() {
        return None;
    }
    let [min_e, min_n, max_e, max_n] = projection
        .convert_bounds([west, south, east, north], xeibe_reproject::DEFAULT_DENSIFY)
        .ok()?;
    if ![min_e, min_n, max_e, max_n].iter().all(|v| v.is_finite()) {
        return None;
    }
    Some(if north_first {
        [min_n, min_e, max_n, max_e]
    } else {
        [min_e, min_n, max_e, max_n]
    })
}

impl CrsInfo {
    fn from_record(record: &xeibe_crs::CrsRecord) -> Self {
        CrsInfo {
            first_axis: match record.first_axis {
                xeibe_crs::FirstAxis::EastOrLon => FirstAxis::EastOrLon,
                xeibe_crs::FirstAxis::NorthOrLat => FirstAxis::NorthOrLat,
                xeibe_crs::FirstAxis::Other => FirstAxis::Other,
            },
            dimension: record.dimension,
            geographic: record.kind.is_geographic(),
            // Only geographic CRSs get one here: EPSG publishes the area of
            // use in degrees, and a projected CRS's needs its projection,
            // which `CrsTable::area_of_use` runs only when the range check
            // asks (this runs for every geometry's dimension).
            area_of_use: record.area_in_axis_order().map(|area| area.map(f64::from)),
            linear_unit_m: record.linear_unit_m,
        }
    }
}
