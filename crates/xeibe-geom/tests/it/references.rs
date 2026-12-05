//! Geometry members given by `xlink:href` to a geometry of the same feature
//! (`docs/geometry.md`, "Geometry by reference"): followed by
//! `GeometryParser::parse_in_feature` and `sniff_geometry_in_feature`, as
//! in CityGML solids whose faces are the polygons of the wall and roof
//! surfaces.

use xeibe_core::NamespaceContext;
use xeibe_core::reader::{GmlReader, XmlEvent};
use xeibe_geom::model::GeomKind;
use xeibe_geom::parse::{AxisResolver, ParsedGeometry};
use xeibe_geom::sniff::{GeometrySniff, sniff_geometry_in_feature};
use xeibe_geom::{Error, FeatureRefs, GeometryOptions, GeometryParser, ParseContext};
use xeibe_testkit::gml;
use xeibe_testkit::wkt::assert_wkt;

use crate::support::{FixedAxis, to_g};

/// A 3D polygon with a `gml:id`.
fn polygon(id: &str, corners: &str) -> String {
    format!(
        "<gml:Polygon gml:id=\"{id}\"><gml:exterior><gml:LinearRing>\
         <gml:posList srsDimension=\"3\">{corners}</gml:posList>\
         </gml:LinearRing></gml:exterior></gml:Polygon>"
    )
}

const WALL: &str = "0 0 0 1 0 0 1 0 1 0 0 1 0 0 0";
const ROOF: &str = "0 0 1 1 0 1 1 1 1 0 1 1 0 0 1";
const WALL_WKT: &str = "((0 0 0,1 0 0,1 0 1,0 0 1,0 0 0))";
const ROOF_WKT: &str = "((0 0 1,1 0 1,1 1 1,0 1 1,0 0 1))";

/// A solid whose faces are references.
fn solid(hrefs: &[&str]) -> String {
    let members: String = hrefs
        .iter()
        .map(|href| format!("<gml:surfaceMember xlink:href=\"{href}\"/>"))
        .collect();
    format!(
        "<app:lod2Solid><gml:Solid><gml:exterior><gml:CompositeSurface>{members}\
         </gml:CompositeSurface></gml:exterior></gml:Solid></app:lod2Solid>"
    )
}

/// The wall and roof surfaces of a building, each holding its polygon.
fn bounded_by() -> String {
    format!(
        "<app:boundedBy><app:WallSurface><app:lod2MultiSurface><gml:MultiSurface>\
         <gml:surfaceMember>{}</gml:surfaceMember></gml:MultiSurface></app:lod2MultiSurface>\
         </app:WallSurface></app:boundedBy>\
         <app:boundedBy><app:RoofSurface><app:lod2MultiSurface><gml:MultiSurface>\
         <gml:surfaceMember>{}</gml:surfaceMember></gml:MultiSurface></app:lod2MultiSurface>\
         </app:RoofSurface></app:boundedBy>",
        polygon("wall", WALL),
        polygon("roof", ROOF)
    )
}

/// A document of features; the first is read.
fn document(features: &[String]) -> String {
    gml::geometry_document(&features.concat())
}

fn building(id: &str, body: &str) -> String {
    format!("<app:Building gml:id=\"{id}\">{body}</app:Building>")
}

/// A reader on the first feature's geometry in `property`, and the feature's
/// ids.
fn open<'a>(
    document: &'a str,
    namespaces: &NamespaceContext,
    property: &str,
) -> (GmlReader<'a>, FeatureRefs) {
    let mut reader = GmlReader::new(document.as_bytes(), namespaces, 0);
    let mut refs = None;
    let mut in_property = false;
    let mut depth = 0;
    loop {
        match reader.next_event().expect("well-formed XML") {
            XmlEvent::Start { name, .. } => {
                depth += 1;
                if depth == 2 {
                    refs = Some(FeatureRefs::new(&reader));
                } else if in_property {
                    break;
                } else if &*name.local == property {
                    in_property = true;
                }
            }
            XmlEvent::End { .. } => depth -= 1,
            XmlEvent::Eof => panic!("no {property} in {document}"),
            XmlEvent::Text(_) => {}
        }
    }
    (reader, refs.expect("a feature"))
}

fn parse_property(
    document: &str,
    property: &str,
    axis: &dyn AxisResolver,
    context: &ParseContext,
) -> (xeibe_geom::Result<ParsedGeometry>, Option<String>) {
    let namespaces = NamespaceContext::new();
    let (mut reader, refs) = open(document, &namespaces, property);
    let options = GeometryOptions::default();
    let parsed =
        GeometryParser::new(&options).parse_in_feature(&mut reader, context, axis, Some(&refs));
    // What comes after the geometry in the document.
    let next = loop {
        match reader.next_event().expect("well-formed XML") {
            XmlEvent::Start { name, .. } => break Some(name.local.to_string()),
            XmlEvent::End { name } => break Some(format!("/{}", name.local)),
            XmlEvent::Eof => break None,
            XmlEvent::Text(_) => {}
        }
    };
    (parsed, next)
}

fn parse_solid(document: &str) -> xeibe_geom::Result<ParsedGeometry> {
    parse_property(
        document,
        "lod2Solid",
        &FixedAxis::no_swap(),
        &ParseContext::default(),
    )
    .0
}

#[track_caller]
fn assert_solid(document: &str, expected_wkt: &str) {
    let parsed = parse_solid(document).unwrap_or_else(|e| panic!("parsing {document}: {e}"));
    assert_wkt(&to_g(&parsed.geometry.expect("a geometry")), expected_wkt);
}

fn sniff_property(document: &str, property: &str) -> GeometrySniff {
    let namespaces = NamespaceContext::new();
    let (mut reader, refs) = open(document, &namespaces, property);
    sniff_geometry_in_feature(&mut reader, None, None, Some(&refs)).expect("a sniff")
}

#[test]
fn faces_given_by_reference_are_read_where_they_are() {
    // The usual CityGML layout: the solid comes first and points forward to
    // the polygons of the boundary surfaces.
    let document = document(&[building(
        "b1",
        &(solid(&["#wall", "#roof"]) + &bounded_by()),
    )]);
    assert_solid(
        &document,
        &format!("MULTIPOLYGON Z ({WALL_WKT},{ROOF_WKT})"),
    );
}

#[test]
fn references_may_point_backwards() {
    let document = document(&[building(
        "b1",
        &(bounded_by() + &solid(&["#roof", "#wall"])),
    )]);
    assert_solid(
        &document,
        &format!("MULTIPOLYGON Z ({ROOF_WKT},{WALL_WKT})"),
    );
}

#[test]
fn a_bare_id_is_a_reference_when_the_feature_has_it() {
    // Some producers leave out the `#` (Espoo's CityGML WFS).
    let document = document(&[building(
        "b1",
        &(solid(&["wall", " #roof "]) + &bounded_by()),
    )]);
    assert_solid(
        &document,
        &format!("MULTIPOLYGON Z ({WALL_WKT},{ROOF_WKT})"),
    );
}

#[test]
fn references_outside_the_feature_are_not_followed() {
    // Another feature's polygon, another document's, an unknown id: the
    // geometry is a geometry error, as without references.
    let other = building("b2", &bounded_by());
    for href in ["#wall", "other.gml#wall", "#nowhere"] {
        let document = document(&[building("b1", &solid(&[href])), other.clone()]);
        let error = parse_solid(&document).expect_err("a geometry error");
        assert!(
            matches!(error, Error::ByReference { .. }),
            "{href}: got {error:?}"
        );
    }
}

#[test]
fn a_reference_to_something_else_than_a_surface_is_an_error() {
    let body = solid(&["#b1"]);
    let error = parse_solid(&document(&[building("b1", &body)])).expect_err("a geometry error");
    assert!(matches!(error, Error::Unsupported { .. }), "got {error:?}");
}

#[test]
fn a_cycle_of_references_is_an_error() {
    let body = concat!(
        "<app:lod2Solid><gml:Solid><gml:exterior>",
        "<gml:CompositeSurface gml:id=\"shell\"><gml:surfaceMember xlink:href=\"#shell\"/>",
        "</gml:CompositeSurface></gml:exterior></gml:Solid></app:lod2Solid>"
    );
    let error = parse_solid(&document(&[building("b1", body)])).expect_err("a geometry error");
    assert!(
        matches!(&error, Error::InvalidGeometry { message, .. } if message.contains("cycle")),
        "got {error:?}"
    );
}

#[test]
fn a_reversed_reference_is_reversed() {
    let body = format!(
        "<app:lod2Solid><gml:Solid><gml:exterior><gml:CompositeSurface><gml:surfaceMember>\
         <gml:OrientableSurface orientation=\"-\"><gml:baseSurface xlink:href=\"#wall\"/>\
         </gml:OrientableSurface></gml:surfaceMember></gml:CompositeSurface></gml:exterior>\
         </gml:Solid></app:lod2Solid>{}",
        bounded_by()
    );
    assert_solid(
        &document(&[building("b1", &body)]),
        "MULTIPOLYGON Z (((0 0 0,0 0 1,1 0 1,1 0 0,0 0 0)))",
    );
}

#[test]
fn the_axis_decision_applies_to_referenced_faces() {
    let document = document(&[building("b1", &(solid(&["#wall"]) + &bounded_by()))]);
    let (parsed, _) = parse_property(
        &document,
        "lod2Solid",
        &FixedAxis::swap(),
        &ParseContext::default(),
    );
    assert_wkt(
        &to_g(&parsed.unwrap().geometry.unwrap()),
        "MULTIPOLYGON Z (((0 0 0,0 1 0,0 1 1,0 0 1,0 0 0)))",
    );
}

#[test]
fn a_referenced_face_inherits_the_srs_name_of_the_reference() {
    let document = document(&[building("b1", &(solid(&["#wall"]) + &bounded_by()))]);
    let context = ParseContext {
        srs_name: Some("EPSG:2180".into()),
        ..ParseContext::default()
    };
    let (parsed, _) = parse_property(&document, "lod2Solid", &FixedAxis::no_swap(), &context);
    assert_eq!(parsed.unwrap().srs_name.as_deref(), Some("EPSG:2180"));
}

#[test]
fn namespaces_declared_inside_the_feature_are_in_scope_at_the_target() {
    let body = format!(
        "{}<app:boundedBy xmlns:g=\"{}\"><g:Polygon g:id=\"wall\"><g:exterior><g:LinearRing>\
         <g:posList srsDimension=\"3\">{WALL}</g:posList></g:LinearRing></g:exterior>\
         </g:Polygon></app:boundedBy>",
        solid(&["#wall"]),
        gml::GML_32
    );
    assert_solid(
        &document(&[building("b1", &body)]),
        &format!("MULTIPOLYGON Z ({WALL_WKT})"),
    );
}

#[test]
fn after_an_error_in_a_referenced_face_the_reader_is_after_the_geometry() {
    // The broken polygon is read through the reference; the reader of the
    // feature must still be right after the solid.
    let broken = "<app:boundedBy><gml:Polygon gml:id=\"wall\"><gml:exterior><gml:LinearRing>\
                  <gml:posList srsDimension=\"3\">0 0 0 1</gml:posList></gml:LinearRing>\
                  </gml:exterior></gml:Polygon></app:boundedBy>";
    let document = document(&[building("b1", &(solid(&["#wall"]) + broken))]);
    let (parsed, next) = parse_property(
        &document,
        "lod2Solid",
        &FixedAxis::no_swap(),
        &ParseContext::default(),
    );
    assert!(parsed.is_err());
    assert_eq!(next.as_deref(), Some("/lod2Solid"));
}

#[test]
fn the_sniff_follows_references_too() {
    // So a solid made only of references has a first position (its Z
    // decides the column's dimension) and is not a geometry by reference.
    let document = document(&[building(
        "b1",
        &(solid(&["#wall", "#roof"]) + &bounded_by()),
    )]);
    let sniffed = sniff_property(&document, "lod2Solid");
    assert_eq!(sniffed.kinds, [GeomKind::Solid]);
    assert!(!sniffed.by_reference);
    assert!(!sniffed.empty);
    assert_eq!(sniffed.first_position, Some(vec![0.0, 0.0, 0.0]));
    assert_eq!(sniffed.srs_dimension, Some(3));

    let unresolved = document_without_targets();
    let sniffed = sniff_property(&unresolved, "lod2Solid");
    assert!(sniffed.by_reference);
    assert!(sniffed.empty);
}

fn document_without_targets() -> String {
    document(&[building("b1", &solid(&["#wall"]))])
}

#[test]
fn any_member_property_may_be_a_reference() {
    // A shared point of a line (`pointProperty`), as well as faces.
    let body = "<app:centreline><gml:LineString><gml:pos>0 0</gml:pos>\
                <gml:pointProperty xlink:href=\"#corner\"/></gml:LineString></app:centreline>\
                <app:corner><gml:Point gml:id=\"corner\"><gml:pos>3 4</gml:pos></gml:Point></app:corner>";
    let document = document(&[building("b1", body)]);
    let (parsed, _) = parse_property(
        &document,
        "centreline",
        &FixedAxis::no_swap(),
        &ParseContext::default(),
    );
    assert_wkt(
        &to_g(&parsed.unwrap().geometry.unwrap()),
        "LINESTRING (0 0,3 4)",
    );
}
