//! The built-in CRS table (`docs/geometry.md`, "CRS axis order table").
//!
//! The expected axis orders are the ones GDAL prints for the same codes in the
//! sample reference output (`AXIS[...]` in `tests/data/samples/**/*.gdal.txt`).

use xeibe_geom::epsg::{CrsInfo, CrsTable, FirstAxis};

#[track_caller]
fn first_axis(code: &str) -> FirstAxis {
    CrsTable::builtin()
        .get("EPSG", code)
        .unwrap_or_else(|| panic!("EPSG:{code} is missing from the built-in table"))
        .first_axis
}

#[test]
fn knows_which_crss_are_northing_or_latitude_first() {
    for code in ["4326", "4258", "2180", "2176", "3301", "31256"] {
        assert_eq!(first_axis(code), FirstAxis::NorthOrLat, "EPSG:{code}");
    }
    for code in ["25832", "3812", "2056", "3857", "32633"] {
        assert_eq!(first_axis(code), FirstAxis::EastOrLon, "EPSG:{code}");
    }
}

#[test]
fn axes_that_are_not_east_or_north_are_marked() {
    // Krovak (South-West); swapping alone does not normalize these.
    assert_eq!(first_axis("2065"), FirstAxis::Other);
}

#[test]
fn polar_axes_are_as_written_but_for_ups_n_e() {
    // EPSG:3031's "E" points north along 90°E, its "N" along 0°E: easting
    // first, as GDAL and PROJ read it. UPS (N,E) is northing first.
    for code in ["3031", "3976", "6932", "5041", "5042"] {
        assert_eq!(first_axis(code), FirstAxis::EastOrLon, "EPSG:{code}");
    }
    for code in ["32661", "32761"] {
        assert_eq!(first_axis(code), FirstAxis::NorthOrLat, "EPSG:{code}");
    }
}

#[test]
fn geographic_crss_and_dimensions_are_recorded() {
    let table = CrsTable::builtin();
    let wgs84 = table.get("EPSG", "4326").expect("EPSG:4326");
    assert!(wgs84.geographic);
    assert_eq!(wgs84.dimension, 2);

    // A 3D geographic CRS: the dimension rule uses this when `srsDimension` is
    // missing (`docs/geometry.md`, "Dimension").
    let wgs84_3d = table.get("EPSG", "4979").expect("EPSG:4979");
    assert_eq!(wgs84_3d.dimension, 3);

    let projected = table.get("EPSG", "2180").expect("EPSG:2180");
    assert!(!projected.geographic);
    assert_eq!(projected.linear_unit_m, Some(1.0), "metres");
}

#[test]
fn areas_of_use_are_in_the_authority_axis_order() {
    // The range check compares coordinates as written against this.
    let table = CrsTable::builtin();
    let etrs89 = table.get("EPSG", "4258").expect("EPSG:4258");
    let area = etrs89.area_of_use.expect("an area of use");
    let [min_lat, min_lon, max_lat, max_lon] = area;
    assert!(min_lat > 20.0 && max_lat < 90.0, "latitude first: {area:?}");
    assert!(
        min_lon > -40.0 && max_lon < 50.0,
        "then longitude: {area:?}"
    );
    // Warsaw is inside, and the swapped reading is not.
    let inside =
        |lat: f64, lon: f64| lat >= min_lat && lat <= max_lat && lon >= min_lon && lon <= max_lon;
    assert!(inside(52.23, 21.01));
    assert!(!inside(21.01, 52.23), "the swapped reading falls outside");
}

#[test]
fn a_projected_crss_area_of_use_goes_through_its_projection() {
    let table = CrsTable::builtin();
    assert_eq!(
        table.get("EPSG", "2177").and_then(|info| info.area_of_use),
        None,
        "the table itself has degrees only"
    );
    // PL-2000 zone 6: northing first, 16.5–19.5°E of Poland and its sea.
    let area = table.area_of_use("EPSG", "2177").expect("an area of use");
    let [min_n, min_e, max_n, max_e] = area;
    assert!(
        min_n > 5_400_000.0 && max_n < 6_250_000.0,
        "northings first: {area:?}"
    );
    assert!(
        min_e > 6_380_000.0 && max_e < 6_620_000.0,
        "then eastings: {area:?}"
    );
    // Easting first.
    let [min_e, _, max_e, _] = table.area_of_use("EPSG", "32633").expect("UTM 33N");
    assert!(min_e > 0.0 && max_e < 1_000_000.0);
    // Westing and southing (South African Lo zones) can't be placed.
    assert_eq!(table.area_of_use("EPSG", "2046"), None);
    // A user entry's area is taken as given, even none.
    let table = table.with_user_entries(vec![(
        "EPSG".into(),
        "2177".into(),
        CrsInfo {
            first_axis: FirstAxis::NorthOrLat,
            dimension: 2,
            geographic: false,
            area_of_use: None,
            linear_unit_m: Some(1.0),
        },
    )]);
    assert_eq!(table.area_of_use("EPSG", "2177"), None);
}

#[test]
fn an_unknown_code_is_absent_rather_than_guessed() {
    assert_eq!(CrsTable::builtin().get("EPSG", "98765"), None);
    assert_eq!(CrsTable::builtin().get("NOSUCH", "1"), None);
}

#[test]
fn user_entries_extend_and_override_the_built_in_table() {
    let entry = CrsInfo {
        first_axis: FirstAxis::EastOrLon,
        dimension: 2,
        geographic: false,
        area_of_use: None,
        linear_unit_m: Some(1.0),
    };
    let table = CrsTable::builtin().with_user_entries(vec![
        ("EPSG".into(), "2180".into(), entry.clone()),
        ("XX".into(), "1".into(), entry.clone()),
    ]);
    assert_eq!(
        table.get("EPSG", "2180").map(|info| info.first_axis),
        Some(FirstAxis::EastOrLon),
        "a user entry wins over the built-in one"
    );
    assert_eq!(table.get("XX", "1"), Some(entry));
    // Untouched codes still come from the built-in table.
    assert_eq!(
        table.get("EPSG", "4326").map(|info| info.first_axis),
        Some(FirstAxis::NorthOrLat)
    );
}
