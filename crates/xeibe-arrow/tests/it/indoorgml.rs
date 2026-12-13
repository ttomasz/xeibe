//! IndoorGML read end to end (`docs/schema-inference.md`, "Nested types"):
//! the root `IndoorFeatures` is the document's one feature, and its rooms,
//! boundaries, nodes and edges are layers of their own, each row with the
//! object it is in. References between them are followed, since they are
//! all in the one feature.

use xeibe_arrow::{OnFeatureError, ReadOptions, read};
use xeibe_geom::options::GeomEncoding;
use xeibe_testkit::samples::{GroupSample, indoorgml_sample, indoorgml_samples};
use xeibe_testkit::wkt::{G, Tol, assert_wkt, diff};

use crate::support::{Read, collect, extension_name, file_sources, read_document, scan_document};

const CORE: &str = "http://www.opengis.net/indoorgml/1.1/core";
const NAVI: &str = "http://www.opengis.net/indoorgml/1.1/navigation";

fn ring(corners: &str) -> String {
    format!(
        "<gml:exterior><gml:LinearRing><gml:posList>{corners}</gml:posList>\
         </gml:LinearRing></gml:exterior>"
    )
}

/// A document of IndoorGML 1.1: a room `C1` whose solid's third face is
/// the door `B1`'s polygon, reversed; a room `C2` in 2D; a space layer
/// `SL1` with two nodes and the edge between them.
fn building() -> String {
    let floor = ring("0 0 0 0 1 0 1 1 0 1 0 0 0 0 0");
    let ceiling = ring("0 0 3 1 0 3 1 1 3 0 1 3 0 0 3");
    let door = ring("1 0 0 1 1 0 1 1 3 1 0 3 1 0 0");
    let room_2d = ring("1 0 2 0 2 1 1 1 1 0");
    format!(
        r##"<core:IndoorFeatures xmlns:core="{CORE}" xmlns:navi="{NAVI}"
  xmlns:gml="http://www.opengis.net/gml/3.2" xmlns:xlink="http://www.w3.org/1999/xlink"
  gml:id="IF1">
 <core:primalSpaceFeatures><core:PrimalSpaceFeatures gml:id="PS1">
  <core:cellSpaceMember><navi:GeneralSpace gml:id="C1">
   <gml:name>Room 1</gml:name>
   <core:cellSpaceGeometry><core:Geometry3D>
    <gml:Solid srsName="EPSG:25833" srsDimension="3"><gml:exterior><gml:Shell>
     <gml:surfaceMember><gml:Polygon>{floor}</gml:Polygon></gml:surfaceMember>
     <gml:surfaceMember><gml:Polygon>{ceiling}</gml:Polygon></gml:surfaceMember>
     <gml:surfaceMember><gml:OrientableSurface orientation="-">
      <gml:baseSurface xlink:href="#B1polygon"/></gml:OrientableSurface></gml:surfaceMember>
    </gml:Shell></gml:exterior></gml:Solid>
   </core:Geometry3D></core:cellSpaceGeometry>
   <core:duality xlink:href="#ST1"/>
   <core:partialboundedBy xlink:href="#B1"/>
   <core:level>1</core:level>
   <navi:class>1000</navi:class><navi:function>1010</navi:function><navi:usage>1010</navi:usage>
  </navi:GeneralSpace></core:cellSpaceMember>
  <core:cellSpaceMember><core:CellSpace gml:id="C2">
   <core:cellSpaceGeometry><core:Geometry2D>
    <gml:Polygon srsName="EPSG:25833">{room_2d}</gml:Polygon>
   </core:Geometry2D></core:cellSpaceGeometry>
   <core:duality xlink:href="#ST2"/>
  </core:CellSpace></core:cellSpaceMember>
  <core:cellSpaceBoundaryMember><navi:ConnectionBoundary gml:id="B1">
   <core:duality xlink:href="#T1"/>
   <core:cellSpaceBoundaryGeometry><core:geometry3D>
    <gml:Polygon gml:id="B1polygon" srsName="EPSG:25833" srsDimension="3">{door}</gml:Polygon>
   </core:geometry3D></core:cellSpaceBoundaryGeometry>
  </navi:ConnectionBoundary></core:cellSpaceBoundaryMember>
 </core:PrimalSpaceFeatures></core:primalSpaceFeatures>
 <core:multiLayeredGraph><core:MultiLayeredGraph gml:id="MLG1">
  <core:spaceLayers gml:id="SLs1"><core:spaceLayerMember><core:SpaceLayer gml:id="SL1">
   <core:nodes gml:id="N1">
    <core:stateMember><core:State gml:id="ST1"><core:duality xlink:href="#C1"/>
     <core:connects xlink:href="#T1"/>
     <core:geometry><gml:Point srsName="EPSG:25833" srsDimension="3"><gml:pos>0.5 0.5 1</gml:pos></gml:Point></core:geometry>
    </core:State></core:stateMember>
    <core:stateMember><core:State gml:id="ST2"><core:duality xlink:href="#C2"/>
     <core:connects xlink:href="#T1"/>
     <core:geometry><gml:Point srsName="EPSG:25833" srsDimension="3"><gml:pos>1.5 0.5 1</gml:pos></gml:Point></core:geometry>
    </core:State></core:stateMember>
   </core:nodes>
   <core:edges gml:id="E1">
    <core:transitionMember><core:Transition gml:id="T1"><core:weight>1.5</core:weight>
     <core:connects xlink:href="#ST1"/><core:connects xlink:href="#ST2"/>
     <core:duality xlink:href="#B1"/>
     <core:geometry><gml:LineString srsName="EPSG:25833" srsDimension="3">
      <gml:posList>0.5 0.5 1 1.5 0.5 1</gml:posList></gml:LineString></core:geometry>
    </core:Transition></core:transitionMember>
   </core:edges>
  </core:SpaceLayer></core:spaceLayerMember></core:spaceLayers>
 </core:MultiLayeredGraph></core:multiLayeredGraph>
</core:IndoorFeatures>"##
    )
}

fn some(values: &[&str]) -> Vec<Option<String>> {
    values.iter().map(|value| Some(value.to_string())).collect()
}

/// A layer's local name, feature count and the types it is nested in.
type Listed = (String, u64, Vec<(String, u64)>);

#[test]
fn the_root_is_the_one_feature_and_each_nested_type_a_layer() {
    // No `allow_single_feature_root`: an `IndoorFeatures` root is a
    // feature by itself.
    let scan = scan_document(&building());
    let layers: Vec<Listed> = scan
        .layers()
        .into_iter()
        .map(|layer| {
            let nested_in = layer
                .nested_in
                .iter()
                .map(|(parent, count)| (parent.local.to_string(), *count))
                .collect();
            (layer.name.local.to_string(), layer.feature_count, nested_in)
        })
        .collect();
    let named = |name: &str, count: u64, parent: Option<&str>| {
        let nested_in = parent.map(|p| (p.to_string(), count)).into_iter().collect();
        (name.to_string(), count, nested_in)
    };
    assert_eq!(
        layers,
        [
            named("IndoorFeatures", 1, None),
            named("GeneralSpace", 1, Some("IndoorFeatures")),
            named("CellSpace", 1, Some("IndoorFeatures")),
            named("ConnectionBoundary", 1, Some("IndoorFeatures")),
            named("SpaceLayer", 1, Some("IndoorFeatures")),
            named("State", 2, Some("SpaceLayer")),
            named("Transition", 1, Some("SpaceLayer")),
        ],
        "PrimalSpaceFeatures and MultiLayeredGraph only hold the others: no layers"
    );
}

#[test]
fn a_room_is_a_row_with_its_solid_whose_face_is_a_door_elsewhere_in_the_document() {
    // The door's polygon is in another nested feature (`B1`), in the same
    // top-level feature: the reference is followed, the face reversed.
    let read = read_document(&building(), "GeneralSpace");
    assert_eq!(read.strings("@id"), some(&["C1"]));
    assert_eq!(read.strings("parent.@id"), some(&["IF1"]));
    assert_eq!(
        read.strings("parent.local-name()"),
        some(&["IndoorFeatures"])
    );
    assert_eq!(read.strings("feature.@id"), some(&["IF1"]));
    assert_eq!(read.strings("name"), some(&["Room 1"]));
    assert_eq!(read.strings("duality"), some(&["ST1"]));
    assert_eq!(read.i64s("class"), [Some(1000)]);
    let solids = read.native_geometries("Geometry3D");
    let [Some(solid)] = &solids[..] else {
        panic!("one solid: {solids:?}");
    };
    assert_wkt(
        solid,
        "MULTIPOLYGON Z (((0 0 0,0 1 0,1 1 0,1 0 0,0 0 0)),((0 0 3,1 0 3,1 1 3,0 1 3,0 0 3)),\
         ((1 0 0,1 0 3,1 1 3,1 1 0,1 0 0)))",
    );
}

#[test]
fn a_room_in_2d_is_a_polygon_column() {
    let read = read_document(&building(), "CellSpace");
    assert_eq!(read.strings("@id"), some(&["C2"]));
    let polygons = read.native_geometries("Geometry2D");
    let [Some(polygon)] = &polygons[..] else {
        panic!("one polygon: {polygons:?}");
    };
    assert_wkt(polygon, "POLYGON ((1 0,2 0,2 1,1 1,1 0))");
}

#[test]
fn nodes_and_edges_know_their_space_layer() {
    let states = read_document(&building(), "State");
    assert_eq!(states.strings("@id"), some(&["ST1", "ST2"]));
    assert_eq!(states.strings("parent.@id"), some(&["SL1", "SL1"]));
    assert_eq!(
        states.strings("parent.local-name()"),
        some(&["SpaceLayer", "SpaceLayer"])
    );
    assert_eq!(states.strings("feature.@id"), some(&["IF1", "IF1"]));
    assert_eq!(states.strings("duality"), some(&["C1", "C2"]));
    let points = states.native_geometries("geometry");
    assert_wkt(points[0].as_ref().expect("a point"), "POINT Z (0.5 0.5 1)");

    let edges = read_document(&building(), "Transition");
    assert_eq!(edges.strings("parent.@id"), some(&["SL1"]));
    assert_eq!(
        edges.string_lists("connects"),
        [Some(vec![Some("ST1".to_string()), Some("ST2".to_string())])]
    );
    assert_eq!(edges.f64s("weight"), [Some(1.5)]);
}

#[test]
fn the_root_layer_holds_the_whole_document_as_lists() {
    let read = read_document(&building(), "IndoorFeatures");
    assert_eq!(read.rows(), 1);
    assert_eq!(
        read.string_lists("cellSpaceMember.@id"),
        [Some(vec![Some("C1".to_string()), Some("C2".to_string())])]
    );
}

// ---------------------------------------------------------------- samples

fn read_sample(sample: &GroupSample, layer: &str) -> Read {
    let mut options = ReadOptions::default();
    options.inference.geometry_encoding = GeomEncoding::Wkb;
    options.on_feature_error = OnFeatureError::Error;
    let reader = read(file_sources(&sample.file), layer, None, &options)
        .unwrap_or_else(|e| panic!("{}: reading {layer}: {e}", sample.name));
    collect(reader)
}

#[test]
fn the_samples_have_a_layer_per_type_with_every_feature() {
    let expected: &[(&str, &[(&str, u64)])] = &[
        (
            "kr-stemlab-indoorgml-navigation",
            &[
                ("IndoorFeatures", 1),
                ("GeneralSpace", 1),
                ("TransitionSpace", 1),
                ("CellSpaceBoundary", 2),
                ("SpaceLayer", 1),
                ("State", 2),
                ("Transition", 2),
            ],
        ),
        (
            "kr-stemlab-indoorgml-lotte-world-mall",
            &[
                ("IndoorFeatures", 1),
                ("CellSpace", 2),
                ("CellSpaceBoundary", 2),
                ("SpaceLayer", 1),
                ("State", 2),
                ("Transition", 2),
            ],
        ),
        (
            "kr-stemlab-indoorgml-fjk-haus",
            &[
                ("IndoorFeatures", 1),
                ("CellSpace", 1),
                ("SpaceLayer", 1),
                ("State", 2),
                ("Transition", 1),
            ],
        ),
    ];
    assert_eq!(indoorgml_samples().len(), expected.len());
    for (name, layers) in expected {
        let sample = indoorgml_sample(name);
        let scan = xeibe_arrow::scan(
            file_sources(&sample.file),
            xeibe_schema::ScanExtent::Full,
            &ReadOptions::default(),
        )
        .expect("the sample scans");
        let found: Vec<(String, u64)> = scan
            .layers()
            .into_iter()
            .map(|layer| (layer.name.local.to_string(), layer.feature_count))
            .collect();
        let expected: Vec<(String, u64)> = layers
            .iter()
            .map(|(layer, count)| (layer.to_string(), *count))
            .collect();
        assert_eq!(found, expected, "{name}");
        for (layer, count) in layers.iter() {
            assert_eq!(
                read_sample(&sample, layer).rows() as u64,
                *count,
                "{name}: {layer}"
            );
        }
    }
}

#[test]
fn rooms_and_boundaries_match_gdals() {
    // GDAL makes a layer of each type in a `*Member` but of the graph's
    // nodes and edges (its `SpaceLayer` layer holds them); its rooms are
    // PolyhedralSurfaces of the same faces.
    let tol = Tol {
        abs: 1e-9,
        rel: 0.0,
    };
    let mut compared = 0;
    for sample in indoorgml_samples() {
        let report = xeibe_testkit::gdal::report(&format!("{}.gdal.txt", sample.file));
        for layer in report
            .layers
            .iter()
            .filter(|layer| layer.name != "SpaceLayer")
        {
            // GDAL doesn't always name it (Lotte World Mall's boundaries):
            // the layer's one geometry column.
            let read = read_sample(&sample, &layer.name);
            let column = read
                .schema
                .fields()
                .iter()
                .find(|field| extension_name(field).is_some())
                .map(|field| field.name().clone())
                .expect("a geometry column");
            let ours = read.geometries(&column);
            assert_eq!(ours.len(), layer.features.len(), "{}", sample.name);
            for (feature, ours) in layer.features.iter().zip(ours) {
                // GDAL doesn't follow an OrientableSurface's reference.
                let Some(wkt) = feature.wkt.as_deref() else {
                    continue;
                };
                let gdal = G::parse(&wkt.replace("POLYHEDRALSURFACE", "MULTIPOLYGON"))
                    .unwrap_or_else(|e| panic!("{}: GDAL's WKT: {e}", sample.name));
                let ours = ours.unwrap_or_else(|| panic!("{}: no geometry", sample.name));
                if let Some(message) = diff(&ours, &gdal, tol) {
                    panic!("{} {}: {message}", sample.name, layer.name);
                }
                compared += 1;
            }
        }
    }
    assert!(compared >= 8, "only {compared} geometries compared");
}

#[test]
fn a_door_seen_from_the_other_room_is_the_first_doors_polygon_reversed() {
    // Lotte World Mall: CB40481's geometry is an OrientableSurface
    // (orientation="-") over CB4858's polygon. GDAL leaves it empty.
    let sample = indoorgml_sample("kr-stemlab-indoorgml-lotte-world-mall");
    let read = read_sample(&sample, "CellSpaceBoundary");
    assert_eq!(read.strings("@id"), some(&["CB4858", "CB40481"]));
    let doors = read.geometries("geometry3D");
    let (Some(near), Some(far)) = (&doors[0], &doors[1]) else {
        panic!("two doors: {doors:?}");
    };
    assert_wkt(
        near,
        "POLYGON Z ((-204.9589 -8.15388 0,-203.26526 -9.28065 0,-203.26526 -9.28065 2,\
         -204.9589 -8.15388 2,-204.9589 -8.15388 0))",
    );
    assert_wkt(
        far,
        "POLYGON Z ((-204.9589 -8.15388 0,-204.9589 -8.15388 2,-203.26526 -9.28065 2,\
         -203.26526 -9.28065 0,-204.9589 -8.15388 0))",
    );
}

#[test]
fn a_navigation_space_has_its_codes_and_a_node_its_layer() {
    let sample = indoorgml_sample("kr-stemlab-indoorgml-navigation");
    let spaces = read_sample(&sample, "navi:GeneralSpace");
    for column in ["class", "function", "usage"] {
        assert!(
            spaces.i64s(column)[0].is_some(),
            "{column}: {:?}",
            spaces.column_names()
        );
    }
    let states = read_sample(&sample, "State");
    assert_eq!(
        states.strings("parent.local-name()"),
        some(&["SpaceLayer", "SpaceLayer"])
    );
}

#[test]
fn a_room_keeps_its_reference_to_the_citygml_room() {
    let sample = indoorgml_sample("kr-stemlab-indoorgml-fjk-haus");
    let read = read_sample(&sample, "CellSpace");
    let names = read.column_names();
    assert!(
        names.iter().any(|name| name.contains("informationSystem")),
        "{names:?}"
    );
    assert!(
        names.iter().any(|name| name.starts_with("externalObject")),
        "{names:?}"
    );
}
