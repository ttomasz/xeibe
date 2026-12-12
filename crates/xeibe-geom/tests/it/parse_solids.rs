//! `Solid`, `CompositeSolid`, `MultiSolid` and GML 3.2's `Shell`, read as
//! the MultiPolygon of their faces (`docs/geometry.md`, "Solids").

use xeibe_geom::Error;
use xeibe_geom::model::GeomKind;
use xeibe_testkit::wkt::assert_wkt;

use crate::support::{assert_geometry, g31, parse, parse_gml31};

/// A face of a unit cube: a 3D polygon from its corners.
fn face(corners: &str) -> String {
    format!(
        "<gml:Polygon><gml:exterior><gml:LinearRing>\
         <gml:posList srsDimension=\"3\">{corners}</gml:posList>\
         </gml:LinearRing></gml:exterior></gml:Polygon>"
    )
}

const BOTTOM: &str = "0 0 0 0 1 0 1 1 0 1 0 0 0 0 0";
const TOP: &str = "0 0 1 1 0 1 1 1 1 0 1 1 0 0 1";
const BOTTOM_WKT: &str = "((0 0 0,0 1 0,1 1 0,1 0 0,0 0 0))";
const TOP_WKT: &str = "((0 0 1,1 0 1,1 1 1,0 1 1,0 0 1))";

fn members(faces: &[&str]) -> String {
    faces
        .iter()
        .map(|corners| format!("<gml:surfaceMember>{}</gml:surfaceMember>", face(corners)))
        .collect()
}

#[test]
fn a_gml_31_solid_is_the_multipolygon_of_its_exterior_faces() {
    // GML 3.1 (CityGML 1.0 and 2.0): the exterior is any surface, usually a
    // `CompositeSurface`.
    let snippet = format!(
        "<gml:Solid><gml:exterior><gml:CompositeSurface>{}</gml:CompositeSurface>\
         </gml:exterior></gml:Solid>",
        members(&[BOTTOM, TOP])
    );
    assert_wkt(
        &g31(&snippet),
        &format!("MULTIPOLYGON Z ({BOTTOM_WKT},{TOP_WKT})"),
    );
    assert_eq!(parse_gml31(&snippet).unwrap().source_kind, GeomKind::Solid);
}

#[test]
fn a_gml_32_solid_has_shells() {
    // GML 3.2 (CityGML 3.0): the exterior holds a `Shell`.
    let snippet = format!(
        "<gml:Solid><gml:exterior><gml:Shell>{}</gml:Shell></gml:exterior></gml:Solid>",
        members(&[BOTTOM, TOP])
    );
    assert_geometry(
        &snippet,
        &format!("MULTIPOLYGON Z ({BOTTOM_WKT},{TOP_WKT})"),
    );
}

#[test]
fn a_solid_with_one_face_is_still_a_multipolygon() {
    let snippet = format!(
        "<gml:Solid><gml:exterior><gml:Shell>{}</gml:Shell></gml:exterior></gml:Solid>",
        members(&[BOTTOM])
    );
    assert_geometry(&snippet, &format!("MULTIPOLYGON Z ({BOTTOM_WKT})"));
}

#[test]
fn interior_shells_follow_the_exterior() {
    // A cavity's faces are part of the solid's boundary.
    let snippet = format!(
        "<gml:Solid><gml:exterior><gml:Shell>{}</gml:Shell></gml:exterior>\
         <gml:interior><gml:Shell>{}</gml:Shell></gml:interior></gml:Solid>",
        members(&[BOTTOM]),
        members(&[TOP])
    );
    assert_geometry(
        &snippet,
        &format!("MULTIPOLYGON Z ({BOTTOM_WKT},{TOP_WKT})"),
    );
}

#[test]
fn a_reversed_face_is_reversed() {
    let snippet = format!(
        "<gml:Solid><gml:exterior><gml:Shell><gml:surfaceMember>\
         <gml:OrientableSurface orientation=\"-\"><gml:baseSurface>{}</gml:baseSurface>\
         </gml:OrientableSurface></gml:surfaceMember></gml:Shell></gml:exterior></gml:Solid>",
        face(BOTTOM)
    );
    assert_geometry(
        &snippet,
        "MULTIPOLYGON Z (((0 0 0,1 0 0,1 1 0,0 1 0,0 0 0)))",
    );
}

#[test]
fn composite_and_multi_solids_are_the_faces_of_their_members() {
    let solid = |corners: &str| {
        format!(
            "<gml:Solid><gml:exterior><gml:Shell>{}</gml:Shell></gml:exterior></gml:Solid>",
            members(&[corners])
        )
    };
    let expected = format!("MULTIPOLYGON Z ({BOTTOM_WKT},{TOP_WKT})");
    let composite = format!(
        "<gml:CompositeSolid><gml:solidMember>{}</gml:solidMember>\
         <gml:solidMember>{}</gml:solidMember></gml:CompositeSolid>",
        solid(BOTTOM),
        solid(TOP)
    );
    assert_geometry(&composite, &expected);
    assert_eq!(
        parse(&composite).unwrap().source_kind,
        GeomKind::CompositeSolid
    );

    let multi = format!(
        "<gml:MultiSolid><gml:solidMember>{}</gml:solidMember>\
         <gml:solidMembers>{}</gml:solidMembers></gml:MultiSolid>",
        solid(BOTTOM),
        solid(TOP)
    );
    assert_geometry(&multi, &expected);
    assert_eq!(parse(&multi).unwrap().source_kind, GeomKind::MultiSolid);

    // A `CompositeSolid` may nest.
    let nested = format!(
        "<gml:CompositeSolid><gml:solidMember>{composite}</gml:solidMember></gml:CompositeSolid>"
    );
    assert_geometry(&nested, &expected);
}

#[test]
fn an_empty_solid_is_an_empty_multipolygon() {
    assert_geometry("<gml:Solid/>", "MULTIPOLYGON EMPTY");
    assert_geometry("<gml:MultiSolid/>", "MULTIPOLYGON EMPTY");
}

#[test]
fn a_shell_on_its_own_is_a_composite_surface() {
    // In GML 3.2 `Shell` is in the `AbstractSurface` substitution group.
    let snippet = format!("<gml:Shell>{}</gml:Shell>", members(&[BOTTOM, TOP]));
    assert_geometry(
        &snippet,
        &format!("MULTIPOLYGON Z ({BOTTOM_WKT},{TOP_WKT})"),
    );
    assert_eq!(
        parse(&snippet).unwrap().source_kind,
        GeomKind::CompositeSurface
    );
}

#[test]
fn a_solid_member_must_be_a_solid() {
    let snippet = format!(
        "<gml:CompositeSolid><gml:solidMember>{}</gml:solidMember></gml:CompositeSolid>",
        face(BOTTOM)
    );
    let error = parse(&snippet).expect_err("a geometry error");
    assert!(
        matches!(error, Error::InvalidGeometry { .. }),
        "got {error:?}"
    );
}

#[test]
fn a_face_given_by_reference_needs_its_feature() {
    // Without the feature's ids (`GeometryParser::parse`), a reference can't
    // be followed; `tests/it/references.rs` follows them.
    let snippet = concat!(
        "<gml:Solid><gml:exterior><gml:CompositeSurface>",
        "<gml:surfaceMember xlink:href=\"#wall\"/>",
        "</gml:CompositeSurface></gml:exterior></gml:Solid>"
    );
    let error = parse(snippet).expect_err("a geometry error");
    assert!(matches!(error, Error::ByReference { .. }), "got {error:?}");
}
