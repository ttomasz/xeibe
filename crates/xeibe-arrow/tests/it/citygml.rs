//! CityGML read end to end: features in `core:cityObjectMember`, solids as
//! MultiPolygon Z, and solids whose faces are references to the polygons of
//! the building's wall and roof surfaces (`docs/geometry.md`, "Solids",
//! "Geometry by reference").

use xeibe_arrow::{OnFeatureError, ReadOptions, read};
use xeibe_schema::ScanExtent;
use xeibe_testkit::gml;
use xeibe_testkit::wkt::assert_wkt;

use crate::support::{extension_name, read_document, read_with, sources};

const WALL: &str = "0 0 0 1 0 0 1 0 1 0 0 1 0 0 0";
const ROOF: &str = "0 0 1 1 0 1 1 1 1 0 1 1 0 0 1";
const WALL_WKT: &str = "((0 0 0,1 0 0,1 0 1,0 0 1,0 0 0))";
const ROOF_WKT: &str = "((0 0 1,1 0 1,1 1 1,0 1 1,0 0 1))";

fn polygon(id: &str, corners: &str) -> String {
    format!(
        "<gml:Polygon gml:id=\"{id}\"><gml:exterior><gml:LinearRing>\
         <gml:posList srsDimension=\"3\">{corners}</gml:posList>\
         </gml:LinearRing></gml:exterior></gml:Polygon>"
    )
}

/// A `lod2Solid` whose faces are `hrefs`.
fn solid(hrefs: &[&str]) -> String {
    let members: String = hrefs
        .iter()
        .map(|href| format!("<gml:surfaceMember xlink:href=\"{href}\"/>"))
        .collect();
    format!(
        "<bldg:lod2Solid><gml:Solid srsName=\"EPSG:2180\"><gml:exterior><gml:CompositeSurface>\
         {members}</gml:CompositeSurface></gml:exterior></gml:Solid></bldg:lod2Solid>"
    )
}

/// A wall and a roof surface holding the polygons `{prefix}wall` and
/// `{prefix}roof`.
fn bounded_by(prefix: &str) -> String {
    let surface = |kind: &str, id: &str, corners: &str| {
        format!(
            "<bldg:boundedBy><bldg:{kind}><bldg:lod2MultiSurface>\
             <gml:MultiSurface srsName=\"EPSG:2180\"><gml:surfaceMember>{}</gml:surfaceMember>\
             </gml:MultiSurface></bldg:lod2MultiSurface></bldg:{kind}></bldg:boundedBy>",
            polygon(id, corners)
        )
    };
    surface("WallSurface", &format!("{prefix}wall"), WALL)
        + &surface("RoofSurface", &format!("{prefix}roof"), ROOF)
}

fn building(id: &str, body: &str) -> String {
    format!(
        "<bldg:Building gml:id=\"{id}\"><bldg:roofType>1000</bldg:roofType>{body}</bldg:Building>"
    )
}

/// Two buildings in the usual CityGML layout: the solid first, pointing
/// forward to the boundary surfaces' polygons.
fn city_model() -> String {
    gml::citygml2_city_model(&[
        &building(
            "b1",
            &(solid(&["#b1-wall", "#b1-roof"]) + &bounded_by("b1-")),
        ),
        &building("b2", &(solid(&["#b2-roof"]) + &bounded_by("b2-"))),
    ])
}

#[test]
fn a_solid_of_references_is_read_as_a_multipolygon_z() {
    let read = read_document(&city_model(), "Building");
    assert_eq!(read.rows(), 2);
    let solids = read.geometries("lod2Solid");
    assert_wkt(
        solids[0].as_ref().expect("a solid"),
        &format!("MULTIPOLYGON Z ({WALL_WKT},{ROOF_WKT})"),
    );
    assert_wkt(
        solids[1].as_ref().expect("a solid"),
        &format!("MULTIPOLYGON Z ({ROOF_WKT})"),
    );
    assert!(read.report.skipped.is_empty(), "{:?}", read.report.skipped);
}

#[test]
fn a_full_scan_makes_the_solid_a_native_3d_multipolygon_column() {
    // The scan follows the references too: it sees 3D faces, not a geometry
    // by reference without coordinates.
    let document = city_model();
    let scan = xeibe_arrow::scan(
        sources(&document),
        ScanExtent::Full,
        &ReadOptions::default(),
    )
    .expect("a scan");
    let schema = scan.arrow_schema("Building").expect("a schema");
    let field = schema
        .field_with_name("lod2Solid")
        .expect("a lod2Solid column");
    assert_eq!(extension_name(field), Some("geoarrow.multipolygon"));
    assert!(
        format!("{:?}", field.data_type()).contains("\"z\""),
        "{field:?}"
    );
    let read = read_with(&document, "Building", Some(schema), &ReadOptions::default());
    assert_eq!(read.rows(), 2);
}

#[test]
fn a_reference_into_another_building_is_a_geometry_error() {
    // References are followed within the feature only (OGC's shared walls
    // point into the neighbour).
    let document = gml::citygml2_city_model(&[
        &building("b1", &(solid(&["#b1-wall"]) + &bounded_by("b1-"))),
        &building("b2", &solid(&["#b1-roof"])),
    ]);
    let nulling = ReadOptions {
        on_feature_error: OnFeatureError::NullGeometry,
        ..ReadOptions::default()
    };
    let read = read_with(&document, "Building", None, &nulling);
    let solids = read.geometries("lod2Solid");
    assert!(solids[0].is_some());
    assert!(
        solids[1].is_none(),
        "the unresolved solid is null, not partial"
    );

    let skipping = ReadOptions {
        on_feature_error: OnFeatureError::Skip,
        ..ReadOptions::default()
    };
    let read = read_with(&document, "Building", None, &skipping);
    assert_eq!(read.rows(), 1);
    assert!(
        read.report.skipped[0].1.contains("by reference"),
        "{:?}",
        read.report.skipped
    );

    let failed = match read_policy(&document, OnFeatureError::Error) {
        Err(_) => true,
        Ok(reader) => reader.into_iter().any(|batch| batch.is_err()),
    };
    assert!(failed, "`Error` stops the read");
}

fn read_policy(
    document: &str,
    policy: OnFeatureError,
) -> xeibe_arrow::Result<xeibe_arrow::LayerReader> {
    let options = ReadOptions {
        on_feature_error: policy,
        ..ReadOptions::default()
    };
    read(sources(document), "Building", None, &options)
}

#[test]
fn building_parts_resolve_their_own_references() {
    // A part's solid points into the part's own surfaces; every part is in
    // the one top-level feature, whose ids the reader indexes.
    let part = |id: &str| {
        format!(
            "<bldg:consistsOfBuildingPart><bldg:BuildingPart gml:id=\"{id}\">{}{}\
             </bldg:BuildingPart></bldg:consistsOfBuildingPart>",
            solid(&[&format!("#{id}-wall")]),
            bounded_by(&format!("{id}-"))
        )
    };
    let document = gml::citygml2_city_model(&[&building("b1", &(part("p1") + &part("p2")))]);
    let read = read_document(&document, "Building");
    // The building has no solid of its own, so the parts' column is the one
    // named `lod2Solid`, a list aligned on the parts.
    let parts = read.geometry_lists("lod2Solid");
    let parts = parts[0].as_ref().expect("a list");
    assert_eq!(parts.len(), 2);
    for solid in parts {
        assert_wkt(
            solid.as_ref().expect("a solid"),
            &format!("MULTIPOLYGON Z ({WALL_WKT})"),
        );
    }
}
