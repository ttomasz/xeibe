//! Geometry columns read end to end (`docs/geometry.md`, "Column encoding",
//! "Several geometry columns", "Empty, invalid and degenerate geometry").

use arrow_array::Array;
use arrow_array::cast::AsArray;
use arrow_array::types::Float64Type;
use xeibe_arrow::{ColumnSpec, OnFeatureError, ReadOptions, Settings, read, scan};
use xeibe_schema::ScanExtent;
use xeibe_schema::rules::meta;
use xeibe_testkit::gml;
use xeibe_testkit::wkt::assert_wkt;

use crate::support::{Read, extension_name, read_document, read_with, sources};

fn parcel(id: &str, body: &str) -> String {
    gml::feature("Parcel", id, body)
}

fn point(x: f64, y: f64) -> String {
    format!("<gml:Point srsName=\"EPSG:2180\"><gml:pos>{x} {y}</gml:pos></gml:Point>")
}

const RING: &str = "<gml:exterior><gml:LinearRing><gml:posList>0 0 1 0 1 1 0 0</gml:posList></gml:LinearRing></gml:exterior>";

/// Read with the schema of a full scan: `Auto` picks native types there,
/// where a read's own sample makes WKB.
fn read_scanned(document: &str, layer: &str) -> (Read, Settings) {
    let scan = scan(sources(document), ScanExtent::Full, &ReadOptions::default()).expect("a scan");
    let schema = scan.arrow_schema(layer).expect("a schema");
    let settings = scan.to_settings().expect("settings");
    (
        read_with(document, layer, Some(schema), &ReadOptions::default()),
        settings,
    )
}

/// The settings-file type the scan wrote for a column.
fn scanned_type(settings: &Settings, column: &str) -> String {
    let (_, columns) = settings.layers.first().expect("a layer");
    match &columns[column] {
        ColumnSpec::Type(data_type) | ColumnSpec::Detailed { data_type, .. } => data_type.clone(),
    }
}

#[test]
fn native_columns_from_a_full_scan_hold_the_geometries() {
    let document = gml::gml32_collection(&[
        &parcel(
            "p1",
            &format!(
                "<app:geom>{}</app:geom><app:shape><gml:Polygon srsName=\"EPSG:2180\">{RING}</gml:Polygon></app:shape>",
                point(1.0, 2.0)
            ),
        ),
        &parcel(
            "p2",
            &format!(
                "<app:geom>{}</app:geom><app:shape><gml:MultiSurface srsName=\"EPSG:2180\"><gml:surfaceMember><gml:Polygon>{RING}</gml:Polygon></gml:surfaceMember></gml:MultiSurface></app:shape>",
                point(3.0, 4.0)
            ),
        ),
    ]);
    let (read, settings) = read_scanned(&document, "Parcel");
    assert_eq!(extension_name(&read.field("geom")), Some("geoarrow.point"));
    assert_eq!(scanned_type(&settings, "geom"), "geometry(Point)");
    let points = read.native_geometries("geom");
    assert_wkt(points[0].as_ref().expect("a point"), "POINT (1 2)");
    assert_wkt(points[1].as_ref().expect("a point"), "POINT (3 4)");

    // A kind and its Multi form: the Multi type, so the Polygon reads as a
    // one-part MultiPolygon (`docs/geometry.md`, "Column encoding").
    assert_eq!(
        extension_name(&read.field("shape")),
        Some("geoarrow.multipolygon")
    );
    let shapes = read.native_geometries("shape");
    for shape in &shapes {
        assert_wkt(
            shape.as_ref().expect("a shape"),
            "MULTIPOLYGON (((0 0,1 0,1 1,0 0)))",
        );
    }
}

#[test]
fn several_geometry_properties_stay_separate_columns() {
    // PRG's `AD_Miejscowosc` has `geometria` and `pozycja`; each property is
    // a column of its own, with its own type and CRS (`docs/geometry.md`,
    // "Several geometry columns").
    let document = gml::gml32_collection(&[
        &parcel(
            "p1",
            &format!(
                concat!(
                    "<app:geometria><gml:Polygon srsName=\"EPSG:2180\">{}</gml:Polygon></app:geometria>",
                    "<app:pozycja><gml:Point srsName=\"EPSG:4326\"><gml:pos>52 21</gml:pos></gml:Point></app:pozycja>"
                ),
                RING
            ),
        ),
        &parcel(
            "p2",
            &format!(
                "<app:geometria><gml:Polygon srsName=\"EPSG:2180\">{RING}</gml:Polygon></app:geometria>"
            ),
        ),
    ]);
    let read = read_document(&document, "Parcel");
    assert_eq!(read.column_names(), ["@id", "geometria", "pozycja"]);
    let srs = |column: &str| read.field(column).metadata().get(meta::SRS_NAME).cloned();
    assert_eq!(srs("geometria").as_deref(), Some("EPSG:2180"));
    assert_eq!(srs("pozycja").as_deref(), Some("EPSG:4326"));

    let areas = read.geometries("geometria");
    assert!(areas.iter().all(Option::is_some), "{areas:?}");
    let points = read.geometries("pozycja");
    assert!(points[0].is_some());
    assert_eq!(
        points[1], None,
        "null where the feature has no such property"
    );
}

#[test]
fn an_empty_geometry_element_is_an_empty_geometry_not_null() {
    let document = gml::gml32_collection(&[
        &parcel(
            "p1",
            "<app:geom><gml:Point srsName=\"EPSG:2180\"/></app:geom>",
        ),
        &parcel("p2", &format!("<app:geom>{}</app:geom>", point(1.0, 2.0))),
        &parcel("p3", ""),
    ]);
    let read = read_document(&document, "Parcel");
    let geometries = read.geometries("geom");
    assert_wkt(
        geometries[0].as_ref().expect("an empty point, not null"),
        "POINT EMPTY",
    );
    assert_wkt(geometries[1].as_ref().expect("a point"), "POINT (1 2)");
    assert_eq!(geometries[2], None, "a missing property is null");
}

#[test]
fn a_bare_surface_patch_is_a_polygon_column() {
    // Not valid GML (a patch is not a geometry), but GDAL reads it, so the scan
    // finds the column and the read gives polygons.
    let document = gml::gml32_collection(&[
        &parcel(
            "p1",
            &format!(
                "<app:shape><gml:Rectangle srsName=\"EPSG:2180\">{RING}</gml:Rectangle></app:shape>"
            ),
        ),
        &parcel(
            "p2",
            &format!(
                "<app:shape><gml:PolygonPatch srsName=\"EPSG:2180\">{RING}</gml:PolygonPatch></app:shape>"
            ),
        ),
    ]);
    let (read, settings) = read_scanned(&document, "Parcel");
    assert_eq!(scanned_type(&settings, "shape"), "geometry(Polygon)");
    for shape in read.native_geometries("shape") {
        assert_wkt(
            shape.as_ref().expect("a polygon"),
            "POLYGON ((0 0,1 0,1 1,0 0))",
        );
    }
}

#[test]
fn mixed_2d_and_3d_in_one_column_is_xyz_with_a_nan_z() {
    let document = gml::gml32_collection(&[
        &parcel("p1", &format!("<app:geom>{}</app:geom>", point(1.0, 2.0))),
        &parcel(
            "p2",
            "<app:geom><gml:Point srsName=\"EPSG:2180\" srsDimension=\"3\"><gml:pos>3 4 5</gml:pos></gml:Point></app:geom>",
        ),
    ]);
    let (read, settings) = read_scanned(&document, "Parcel");
    assert_eq!(scanned_type(&settings, "geom"), "geometry(Point, XYZ)");
    let points = read.native_geometries("geom");
    let first = points[0]
        .as_ref()
        .expect("a point")
        .first_vertex()
        .expect("a vertex");
    assert_eq!(first[..2], [1.0, 2.0]);
    assert!(first[2].is_nan(), "a 2D value gets a NaN Z: {first:?}");
    assert_wkt(points[1].as_ref().expect("a point"), "POINT Z (3 4 5)");
}

#[test]
fn a_z_value_in_an_xy_column_is_a_geometry_error() {
    // Dimensions come from the column's type (`docs/geometry.md`, "Options").
    let document = gml::gml32_collection(&[&parcel(
        "p1",
        "<app:area>1</app:area><app:geom><gml:Point srsName=\"EPSG:2180\" srsDimension=\"3\"><gml:pos>3 4 5</gml:pos></gml:Point></app:geom>",
    )]);
    let settings: Settings = serde_json::from_str(
        r#"{ "format_version": 1, "layers": { "Parcel": { "area": "bigint", "geom": "geometry(Point)" } } }"#,
    )
    .expect("settings");
    let schema = settings.schema("Parcel").expect("a schema");
    let failed = match read(
        sources(&document),
        "Parcel",
        Some(schema.clone()),
        &ReadOptions::default(),
    ) {
        Err(_) => true,
        Ok(reader) => reader.into_iter().any(|batch| batch.is_err()),
    };
    assert!(failed, "the default policy stops the read");

    let null_geometry = ReadOptions {
        on_feature_error: OnFeatureError::NullGeometry,
        ..ReadOptions::default()
    };
    let read = read_with(&document, "Parcel", Some(schema), &null_geometry);
    assert_eq!(read.i64s("area"), [Some(1)]);
    assert_eq!(read.native_geometries("geom"), [None]);
}

#[test]
fn gml_2_named_geometry_properties_are_geometry_columns() {
    // GML 2's named geometry properties (02-069 §5.2.3, kept in 3.1 as
    // deprecated): geometry columns by the generic rule. A name that an
    // application property shares keeps its prefix on both columns.
    let point =
        r#"<gml:Point srsName="EPSG:2180"><gml:coordinates>1,2</gml:coordinates></gml:Point>"#;
    let line = r#"<gml:LineString srsName="EPSG:2180"><gml:coordinates>0,0 1,1</gml:coordinates></gml:LineString>"#;
    let polygon = r#"<gml:Polygon srsName="EPSG:2180"><gml:outerBoundaryIs><gml:LinearRing><gml:coordinates>0,0 1,0 1,1 0,0</gml:coordinates></gml:LinearRing></gml:outerBoundaryIs></gml:Polygon>"#;
    let multi_point = format!(
        r#"<gml:MultiPoint srsName="EPSG:2180"><gml:pointMember>{point}</gml:pointMember></gml:MultiPoint>"#
    );
    let multi_line = format!(
        r#"<gml:MultiLineString srsName="EPSG:2180"><gml:lineStringMember>{line}</gml:lineStringMember></gml:MultiLineString>"#
    );
    let multi_polygon = format!(
        r#"<gml:MultiPolygon srsName="EPSG:2180"><gml:polygonMember>{polygon}</gml:polygonMember></gml:MultiPolygon>"#
    );
    let properties: [(&str, &str, &str); 14] = [
        ("location", point, "POINT (1 2)"),
        ("centerOf", point, "POINT (1 2)"),
        ("position", point, "POINT (1 2)"),
        ("extentOf", polygon, "POLYGON ((0 0,1 0,1 1,0 0))"),
        ("coverage", polygon, "POLYGON ((0 0,1 0,1 1,0 0))"),
        ("edgeOf", line, "LINESTRING (0 0,1 1)"),
        ("centerLineOf", line, "LINESTRING (0 0,1 1)"),
        ("multiLocation", &multi_point, "MULTIPOINT ((1 2))"),
        ("multiCenterOf", &multi_point, "MULTIPOINT ((1 2))"),
        ("multiPosition", &multi_point, "MULTIPOINT ((1 2))"),
        (
            "multiCenterLineOf",
            &multi_line,
            "MULTILINESTRING ((0 0,1 1))",
        ),
        ("multiEdgeOf", &multi_line, "MULTILINESTRING ((0 0,1 1))"),
        (
            "multiCoverage",
            &multi_polygon,
            "MULTIPOLYGON (((0 0,1 0,1 1,0 0)))",
        ),
        (
            "multiExtentOf",
            &multi_polygon,
            "MULTIPOLYGON (((0 0,1 0,1 1,0 0)))",
        ),
    ];
    let mut body: String = properties
        .iter()
        .map(|(name, geometry, _)| format!("<gml:{name}>{geometry}</gml:{name}>"))
        .collect();
    // GML 3.1's `priorityLocation` too.
    body.push_str(&format!(
        r#"<gml:priorityLocation priority="high">{point}</gml:priorityLocation>"#
    ));
    body.push_str("<app:location>a street corner</app:location>");
    let document = gml::gml2_collection(&[&format!(r#"<app:Parcel fid="p1">{body}</app:Parcel>"#)]);
    let read = read_document(&document, "Parcel");

    for (name, _, wkt) in properties {
        let column = if name == "location" {
            "gml:location"
        } else {
            name
        };
        let geometries = read.geometries(column);
        assert_wkt(geometries[0].as_ref().expect(name), wkt);
    }
    assert_wkt(
        read.geometries("priorityLocation")[0]
            .as_ref()
            .expect("a point"),
        "POINT (1 2)",
    );
    assert_eq!(
        read.strings("app:location"),
        [Some("a street corner".into())]
    );
}

#[test]
fn gml_2_generic_geometry_properties_are_geometry_columns() {
    let document = gml::gml2_collection(&[concat!(
        "<app:Parcel fid=\"p1\">",
        "<gml:pointProperty><gml:Point srsName=\"EPSG:2180\"><gml:coordinates>1,2</gml:coordinates></gml:Point></gml:pointProperty>",
        "<gml:polygonProperty><gml:Polygon srsName=\"EPSG:2180\"><gml:outerBoundaryIs><gml:LinearRing>",
        "<gml:coordinates>0,0 1,0 1,1 0,0</gml:coordinates>",
        "</gml:LinearRing></gml:outerBoundaryIs></gml:Polygon></gml:polygonProperty>",
        "</app:Parcel>"
    )]);
    let read = read_document(&document, "Parcel");
    assert_wkt(
        read.geometries("pointProperty")[0]
            .as_ref()
            .expect("a point"),
        "POINT (1 2)",
    );
    assert_wkt(
        read.geometries("polygonProperty")[0]
            .as_ref()
            .expect("a polygon"),
        "POLYGON ((0 0,1 0,1 1,0 0))",
    );
}

#[test]
fn a_bounded_by_box_column_holds_the_envelope() {
    let mut options = ReadOptions::default();
    options.inference.gml.bounded_by = xeibe_schema::options::BoundedBy::BoxStruct;
    let envelope = concat!(
        "<gml:boundedBy><gml:Envelope srsName=\"EPSG:2180\">",
        "<gml:lowerCorner>10 20</gml:lowerCorner><gml:upperCorner>30 40</gml:upperCorner>",
        "</gml:Envelope></gml:boundedBy>"
    );
    let document =
        gml::gml32_collection(&[&parcel("p1", &format!("{envelope}<app:area>1</app:area>"))]);
    let read = crate::support::read_with(&document, "Parcel", None, &options);
    assert_eq!(
        extension_name(&read.field("boundedBy")),
        Some("geoarrow.box")
    );
    let column = read.batches[0]
        .column_by_name("boundedBy")
        .expect("a box column");
    let boxes = column.as_struct();
    let value = |name: &str| {
        boxes
            .column_by_name(name)
            .expect(name)
            .as_primitive::<Float64Type>()
            .value(0)
    };
    assert_eq!(
        [value("xmin"), value("ymin"), value("xmax"), value("ymax")],
        [10.0, 20.0, 30.0, 40.0]
    );
    assert!(!boxes.is_null(0));
}

#[test]
fn an_envelope_with_a_time_period_gives_its_spatial_part() {
    // `gml:EnvelopeWithTimePeriod` is read like `gml:Envelope`; its
    // `beginPosition`/`endPosition` are not read (support matrix §4).
    let mut options = ReadOptions::default();
    options.inference.gml.bounded_by = xeibe_schema::options::BoundedBy::BoxStruct;
    let envelope = concat!(
        "<gml:boundedBy><gml:EnvelopeWithTimePeriod srsName=\"EPSG:2180\">",
        "<gml:lowerCorner>10 20</gml:lowerCorner><gml:upperCorner>30 40</gml:upperCorner>",
        "<gml:beginPosition>2020-01-01</gml:beginPosition>",
        "<gml:endPosition>2021-01-01</gml:endPosition>",
        "</gml:EnvelopeWithTimePeriod></gml:boundedBy>"
    );
    let document =
        gml::gml32_collection(&[&parcel("p1", &format!("{envelope}<app:area>1</app:area>"))]);
    let read = crate::support::read_with(&document, "Parcel", None, &options);
    assert_eq!(read.column_names(), ["@id", "boundedBy", "area"]);
    let boxes = read.batches[0]
        .column_by_name("boundedBy")
        .expect("a box column")
        .as_struct();
    let value = |name: &str| {
        boxes
            .column_by_name(name)
            .expect(name)
            .as_primitive::<Float64Type>()
            .value(0)
    };
    assert_eq!(
        [value("xmin"), value("ymin"), value("xmax"), value("ymax")],
        [10.0, 20.0, 30.0, 40.0]
    );
}

#[test]
fn a_crs_without_projjson_is_written_as_an_authority_code() {
    // PROJJSON exists for EPSG codes only; other CRSs fall back to
    // `authority:code` (`docs/geometry.md`, "CRS metadata").
    let document = gml::gml32_collection(&[&parcel(
        "p1",
        "<app:geom><gml:Point srsName=\"urn:ogc:def:crs:OGC:1.3:CRS84\"><gml:pos>21 52</gml:pos></gml:Point></app:geom>",
    )]);
    let (read, _) = read_scanned(&document, "Parcel");
    let metadata = read
        .field("geom")
        .metadata()
        .get("ARROW:extension:metadata")
        .cloned()
        .unwrap_or_default();
    assert!(
        metadata.contains("authority_code") && metadata.contains("OGC:CRS84"),
        "{metadata}"
    );

    let (read, _) = read_scanned(
        &gml::gml32_collection(&[&parcel(
            "p1",
            &format!("<app:geom>{}</app:geom>", point(1.0, 2.0)),
        )]),
        "Parcel",
    );
    let metadata = read
        .field("geom")
        .metadata()
        .get("ARROW:extension:metadata")
        .cloned()
        .unwrap_or_default();
    assert!(
        metadata.contains("projjson"),
        "EPSG codes get PROJJSON: {metadata}"
    );
}

#[test]
fn a_compound_crs_with_an_unknown_part_is_its_known_part_and_reported() {
    // `docs/geometry.md`, "CRS metadata": the CRS is EPSG:2180 alone, and
    // the read report says which part was left out.
    let srs = "urn:ogc:def:crs,crs:EPSG::2180,crs:PL-XYZ";
    let document = gml::gml32_collection(&[&parcel(
        "p1",
        &format!(
            "<app:geom><gml:Point srsName=\"{srs}\"><gml:pos>2 1 5</gml:pos></gml:Point></app:geom>"
        ),
    )]);
    let (read, _) = read_scanned(&document, "Parcel");
    let metadata = read
        .field("geom")
        .metadata()
        .get("ARROW:extension:metadata")
        .cloned()
        .unwrap_or_default();
    let metadata: serde_json::Value = serde_json::from_str(&metadata).expect("JSON metadata");
    assert_eq!(metadata["crs"]["id"]["code"], 2180, "{metadata}");
    let unknown: Vec<&str> = read
        .report
        .warnings
        .iter()
        .filter(|warning| warning.kind == xeibe_arrow::report::WarningKind::UnknownCrs)
        .map(|warning| warning.message.as_str())
        .collect();
    assert!(
        unknown.iter().any(|message| message.contains("\"PL-XYZ\"")),
        "{unknown:?}"
    );
}

#[test]
fn an_array_property_is_read_as_the_matching_multi_geometry() {
    // `gml:pointArrayProperty`, `curveArrayProperty` and `surfaceArrayProperty`
    // hold several geometries: one value of the Multi kind, also for one part
    // (`docs/geometry.md`, "Empty, invalid and degenerate geometry").
    let line = |a: &str| {
        format!(
            "<gml:LineString srsName=\"EPSG:2180\"><gml:posList>{a}</gml:posList></gml:LineString>"
        )
    };
    let polygon = format!("<gml:Polygon srsName=\"EPSG:2180\">{RING}</gml:Polygon>");
    let document = gml::gml32_collection(&[
        &parcel(
            "p1",
            &format!(
                concat!(
                    "<gml:pointArrayProperty>{}{}{}</gml:pointArrayProperty>",
                    "<gml:curveArrayProperty>{}{}</gml:curveArrayProperty>",
                    "<gml:surfaceArrayProperty>{}{}</gml:surfaceArrayProperty>"
                ),
                point(1.0, 2.0),
                point(3.0, 4.0),
                point(5.0, 6.0),
                line("0 0 1 1"),
                line("2 2 3 3"),
                polygon,
                polygon
            ),
        ),
        &parcel(
            "p2",
            &format!(
                "<gml:pointArrayProperty>{}</gml:pointArrayProperty>",
                point(7.0, 8.0)
            ),
        ),
    ]);

    // A read's own sample: WKB.
    let read = read_document(&document, "Parcel");
    let points = read.geometries("pointArrayProperty");
    assert_wkt(
        points[0].as_ref().expect("points"),
        "MULTIPOINT ((1 2),(3 4),(5 6))",
    );
    assert_wkt(points[1].as_ref().expect("points"), "MULTIPOINT ((7 8))");
    assert_wkt(
        read.geometries("curveArrayProperty")[0]
            .as_ref()
            .expect("curves"),
        "MULTILINESTRING ((0 0,1 1),(2 2,3 3))",
    );
    assert_wkt(
        read.geometries("surfaceArrayProperty")[0]
            .as_ref()
            .expect("surfaces"),
        "MULTIPOLYGON (((0 0,1 0,1 1,0 0)),((0 0,1 0,1 1,0 0)))",
    );

    // A full scan types an array property by its Multi kind: a native Multi
    // column.
    let (read, settings) = read_scanned(&document, "Parcel");
    assert_eq!(
        scanned_type(&settings, "pointArrayProperty"),
        "geometry(MultiPoint)"
    );
    assert_eq!(
        scanned_type(&settings, "curveArrayProperty"),
        "geometry(MultiLineString)"
    );
    assert_eq!(
        scanned_type(&settings, "surfaceArrayProperty"),
        "geometry(MultiPolygon)"
    );
    let points = read.native_geometries("pointArrayProperty");
    assert_wkt(
        points[0].as_ref().expect("points"),
        "MULTIPOINT ((1 2),(3 4),(5 6))",
    );
    assert_wkt(points[1].as_ref().expect("points"), "MULTIPOINT ((7 8))");
}

#[test]
fn a_second_geometry_in_an_ordinary_property_is_a_feature_error() {
    // Only GML's array properties hold several geometries; anywhere else a
    // second one is a second value where the column holds one. It is not a
    // geometry error, so `NullGeometry` doesn't keep the feature.
    let document = gml::gml32_collection(&[
        &parcel("p1", &format!("<app:geom>{}</app:geom>", point(1.0, 2.0))),
        &parcel(
            "p2",
            &format!(
                "<app:geom>{}{}</app:geom>",
                point(3.0, 4.0),
                point(5.0, 6.0)
            ),
        ),
    ]);
    for policy in [OnFeatureError::Error, OnFeatureError::NullGeometry] {
        let options = ReadOptions {
            on_feature_error: policy,
            ..ReadOptions::default()
        };
        let failed = match read(sources(&document), "Parcel", None, &options) {
            Err(_) => true,
            Ok(reader) => reader.into_iter().any(|batch| batch.is_err()),
        };
        assert!(failed, "{policy:?} stops the read");
    }
    let skipping = ReadOptions {
        on_feature_error: OnFeatureError::Skip,
        ..ReadOptions::default()
    };
    let read = read_with(&document, "Parcel", None, &skipping);
    assert_eq!(read.rows(), 1);
    assert!(
        read.report.skipped[0].1.contains("second geometry"),
        "{:?}",
        read.report.skipped
    );
}

#[test]
fn a_broken_part_nulls_the_whole_array() {
    // With `NullGeometry`, a geometry error nulls the column's value, never
    // leaves the parts that could be read.
    let document = gml::gml32_collection(&[&parcel(
        "p1",
        &format!(
            "<app:area>1</app:area><gml:pointArrayProperty>{}<gml:Point srsName=\"EPSG:2180\"><gml:pos>x y</gml:pos></gml:Point></gml:pointArrayProperty>",
            point(1.0, 2.0)
        ),
    )]);
    let options = ReadOptions {
        on_feature_error: OnFeatureError::NullGeometry,
        ..ReadOptions::default()
    };
    let read = read_with(&document, "Parcel", None, &options);
    assert_eq!(read.i64s("area"), [Some(1)]);
    assert_eq!(read.geometries("pointArrayProperty"), [None]);
}

/// A GML 3.2 collection whose `boundedBy` envelope has `attributes` and the
/// corners `lower` and `upper`.
fn bounded_collection(attributes: &str, lower: &str, upper: &str, members: &[&str]) -> String {
    let envelope = format!(
        "<gml:boundedBy><gml:Envelope {attributes}><gml:lowerCorner>{lower}</gml:lowerCorner>\
         <gml:upperCorner>{upper}</gml:upperCorner></gml:Envelope></gml:boundedBy>"
    );
    gml::collection(gml::GML_32, "gml:featureMember", members, "", &envelope)
}

#[test]
fn geometries_inherit_the_collection_s_srs_name_and_dimension() {
    // A geometry without srsName or srsDimension takes the collection's
    // `boundedBy`'s (`docs/geometry.md`, "srsName inheritance").
    let document = bounded_collection(
        r#"srsName="EPSG:2180" srsDimension="3""#,
        "0 0 0",
        "10 10 10",
        &[&parcel(
            "p1",
            "<app:geom><gml:LineString><gml:posList>0 0 1 1 1 2</gml:posList></gml:LineString></app:geom>",
        )],
    );
    let read = read_document(&document, "Parcel");
    assert_eq!(
        read.field("geom")
            .metadata()
            .get(meta::SRS_NAME)
            .map(String::as_str),
        Some("EPSG:2180")
    );
    assert_wkt(
        read.geometries("geom")[0].as_ref().expect("a line"),
        "LINESTRING Z (0 0 1,1 1 2)",
    );
}

#[test]
fn the_inherited_srs_name_decides_the_axis_order() {
    // The URN form of EPSG:4326 is latitude first, so the positions are
    // swapped, as they would be with the srsName on the geometry.
    let document = bounded_collection(
        r#"srsName="urn:ogc:def:crs:EPSG::4326""#,
        "49 14",
        "55 24",
        &[&parcel(
            "p1",
            "<app:geom><gml:Point><gml:pos>52 21</gml:pos></gml:Point></app:geom>",
        )],
    );
    let read = read_document(&document, "Parcel");
    assert_eq!(
        read.field("geom")
            .metadata()
            .get(meta::AXIS_SWAPPED)
            .map(String::as_str),
        Some("true")
    );
    assert_wkt(
        read.geometries("geom")[0].as_ref().expect("a point"),
        "POINT (21 52)",
    );
}

#[test]
fn a_feature_s_bounded_by_comes_before_the_collection_s() {
    let document = bounded_collection(
        r#"srsName="EPSG:2180""#,
        "0 0",
        "10 10",
        &[&parcel(
            "p1",
            concat!(
                r#"<gml:boundedBy><gml:Envelope srsName="EPSG:2176"><gml:lowerCorner>1 1</gml:lowerCorner>"#,
                "<gml:upperCorner>2 2</gml:upperCorner></gml:Envelope></gml:boundedBy>",
                "<app:geom><gml:Point><gml:pos>1 2</gml:pos></gml:Point></app:geom>"
            ),
        )],
    );
    let read = read_document(&document, "Parcel");
    assert_eq!(
        read.field("geom")
            .metadata()
            .get(meta::SRS_NAME)
            .map(String::as_str),
        Some("EPSG:2176")
    );
    assert_wkt(
        read.geometries("geom")[0].as_ref().expect("a point"),
        "POINT (1 2)",
    );
}

#[test]
fn a_scan_reports_the_extent_the_collection_declares() {
    let document = bounded_collection(
        r#"srsName="EPSG:2180""#,
        "100 200",
        "300 400",
        &[&parcel(
            "p1",
            &format!("<app:geom>{}</app:geom>", point(150.0, 250.0)),
        )],
    );
    let declared = scan(
        sources(&document),
        ScanExtent::Full,
        &ReadOptions::default(),
    )
    .expect("a scan");
    assert_eq!(declared.extent(), Some([100.0, 200.0, 300.0, 400.0]));
    let plain = gml::gml32_collection(&[&parcel(
        "p1",
        &format!("<app:geom>{}</app:geom>", point(150.0, 250.0)),
    )]);
    let undeclared =
        scan(sources(&plain), ScanExtent::Full, &ReadOptions::default()).expect("a scan");
    assert_eq!(undeclared.extent(), None);
}

// ------------------------------------------------------------------ GML 3.3

#[test]
fn gml_33_compact_encodings_read_as_the_geometry_they_abbreviate() {
    // OGC 10-129r1 §7 (`docs/geometry.md`, "GML 3.3").
    let document = gml::gml33_collection(&[
        &parcel(
            "p1",
            r#"<app:geom><gmlce:SimplePolygon srsName="EPSG:2180"><gml:posList>0 0 1 0 1 1 0 1</gml:posList></gmlce:SimplePolygon></app:geom>"#,
        ),
        &parcel(
            "p2",
            r#"<app:geom><gmlce:SimpleTriangle srsName="EPSG:2180"><gml:posList>5 5 6 5 6 6</gml:posList></gmlce:SimpleTriangle></app:geom>"#,
        ),
    ]);
    let scanned = scan(
        sources(&document),
        ScanExtent::Full,
        &ReadOptions::default(),
    )
    .expect("a scan");
    let schema = scanned.arrow_schema("Parcel").expect("a schema");
    assert_eq!(
        schema.metadata().get(meta::VERSIONS).map(String::as_str),
        Some("3.3")
    );

    let (read, settings) = read_scanned(&document, "Parcel");
    assert_eq!(scanned_type(&settings, "geom"), "geometry(Polygon)");
    let polygons = read.native_geometries("geom");
    assert_wkt(
        polygons[0].as_ref().expect("a polygon"),
        "POLYGON ((0 0,1 0,1 1,0 1,0 0))",
    );
    assert_wkt(
        polygons[1].as_ref().expect("a polygon"),
        "POLYGON ((5 5,6 5,6 6,5 5))",
    );
}

#[test]
fn gml_33_compact_curves_keep_their_arcs() {
    let document = gml::gml33_collection(&[
        &parcel(
            "p1",
            r#"<app:geom><gmlce:SimpleArc srsName="EPSG:2180"><gml:posList>0 0 1 1 2 0</gml:posList></gmlce:SimpleArc></app:geom>"#,
        ),
        &parcel(
            "p2",
            concat!(
                r#"<app:geom><gml:MultiCurve srsName="EPSG:2180"><gml:curveMember>"#,
                "<gmlce:SimpleCircle><gml:posList>0 0 1 1 2 0</gml:posList></gmlce:SimpleCircle>",
                "</gml:curveMember></gml:MultiCurve></app:geom>"
            ),
        ),
    ]);
    let read = read_document(&document, "Parcel");
    assert_eq!(extension_name(&read.field("geom")), Some("geoarrow.wkb"));
    let curves = read.geometries("geom");
    assert_wkt(
        curves[0].as_ref().expect("an arc"),
        "CIRCULARSTRING (0 0,1 1,2 0)",
    );
    assert_wkt(
        curves[1].as_ref().expect("a circle"),
        "MULTICURVE (CIRCULARSTRING (0 0,1 1,2 0,1 -1,0 0))",
    );
}

#[test]
fn a_gml_33_tin_is_a_geometry_error() {
    // Like `gml:Tin` (`docs/geometry.md`, "Unsupported geometry").
    let document = gml::gml33_collection(&[&parcel(
        "p1",
        concat!(
            "<app:area>1</app:area><app:geom><gmltin:TIN><gml:patches><gmltin:SimpleTrianglePatch>",
            "<gml:posList>0 0 0 1 1 1</gml:posList></gmltin:SimpleTrianglePatch></gml:patches></gmltin:TIN></app:geom>"
        ),
    )]);
    let options = ReadOptions {
        on_feature_error: OnFeatureError::NullGeometry,
        ..ReadOptions::default()
    };
    let read = read_with(&document, "Parcel", None, &options);
    assert_eq!(read.i64s("area"), [Some(1)], "the feature is kept");
    assert_eq!(read.geometries("geom"), [None]);
}

#[test]
fn to_wkb_turns_native_columns_into_wkb_keeping_crs_and_path() {
    let document = gml::gml32_collection(&[&parcel(
        "p1",
        &format!(
            "<app:geom>{}</app:geom><app:shape><gml:Polygon srsName=\"EPSG:2180\">{RING}</gml:Polygon></app:shape>",
            point(1.0, 2.0)
        ),
    )]);
    let scan = scan(
        sources(&document),
        ScanExtent::Full,
        &ReadOptions::default(),
    )
    .expect("a scan");
    let native = scan.arrow_schema("Parcel").expect("a schema");
    assert_eq!(
        extension_name(native.field_with_name("geom").unwrap()),
        Some("geoarrow.point")
    );

    let wkb = xeibe_arrow::to_wkb(&native).expect("to_wkb");
    for name in ["geom", "shape"] {
        let (before, after) = (
            native.field_with_name(name).unwrap(),
            wkb.field_with_name(name).unwrap(),
        );
        assert_eq!(extension_name(after), Some("geoarrow.wkb"), "{name}");
        assert_eq!(
            after.metadata().get(meta::PATH),
            before.metadata().get(meta::PATH),
            "{name}"
        );
        assert_eq!(
            after.metadata().get("ARROW:extension:metadata"),
            before.metadata().get("ARROW:extension:metadata"),
            "{name}: the CRS is kept"
        );
    }
    assert_eq!(
        wkb.field_with_name("@id").unwrap(),
        native.field_with_name("@id").unwrap()
    );
    assert_eq!(wkb.metadata(), native.metadata());

    let read = read_with(
        &document,
        "Parcel",
        Some(std::sync::Arc::new(wkb)),
        &ReadOptions::default(),
    );
    assert_wkt(read.geometries("geom")[0].as_ref().unwrap(), "POINT (1 2)");
    assert_wkt(
        read.geometries("shape")[0].as_ref().unwrap(),
        "POLYGON ((0 0, 1 0, 1 1, 0 0))",
    );
}

/// Options that ask for geometry id columns.
fn with_geometry_ids() -> ReadOptions {
    let mut options = ReadOptions::default();
    options.inference.gml.geometry_id = xeibe_schema::options::IdMode::Column;
    options
}

#[test]
fn geometry_ids_are_dropped_by_default_and_a_column_on_request() {
    let document = gml::gml32_collection(&[
        &parcel(
            "p1",
            r#"<app:geom><gml:Point gml:id="g1" srsName="EPSG:2180"><gml:pos>1 2</gml:pos></gml:Point></app:geom>"#,
        ),
        &parcel("p2", &format!("<app:geom>{}</app:geom>", point(3.0, 4.0))),
    ]);
    let read = read_document(&document, "Parcel");
    assert_eq!(read.column_names(), ["@id", "geom"]);

    let read = read_with(&document, "Parcel", None, &with_geometry_ids());
    assert_eq!(read.column_names(), ["@id", "geom", "geom.@id"]);
    assert_eq!(
        read.field("geom.@id")
            .metadata()
            .get(meta::PATH)
            .map(String::as_str),
        Some("geom/*/@id")
    );
    assert_eq!(read.strings("geom.@id"), [Some("g1".into()), None]);
    let geometries = read.geometries("geom");
    assert_wkt(geometries[0].as_ref().expect("a point"), "POINT (1 2)");
}

#[test]
fn geometry_ids_of_a_repeated_property_are_a_list_aligned_with_it() {
    let point = |id: &str, x: f64| {
        format!(
            r#"<app:pos><gml:Point gml:id="{id}" srsName="EPSG:2180"><gml:pos>{x} 0</gml:pos></gml:Point></app:pos>"#
        )
    };
    let document = gml::gml32_collection(&[
        &parcel("p1", &format!("{}{}", point("a", 1.0), point("b", 2.0))),
        &parcel(
            "p2",
            &format!(
                "<app:pos>{}</app:pos>{}",
                self::point(3.0, 0.0),
                point("c", 4.0)
            ),
        ),
    ]);
    let read = read_with(&document, "Parcel", None, &with_geometry_ids());
    assert_eq!(read.column_names(), ["@id", "pos", "pos.@id"]);
    let ids = |ids: &[Option<&str>]| Some(ids.iter().map(|id| id.map(String::from)).collect());
    assert_eq!(
        read.string_lists("pos.@id"),
        [ids(&[Some("a"), Some("b")]), ids(&[None, Some("c")])]
    );
}

#[test]
fn a_gml_2_geometry_gid_is_its_id_column() {
    let document = gml::gml2_collection(&[concat!(
        "<app:Parcel fid=\"p1\"><app:geom>",
        "<gml:Point gid=\"g1\" srsName=\"EPSG:2180\"><gml:coordinates>1,2</gml:coordinates></gml:Point>",
        "</app:geom></app:Parcel>"
    )]);
    let read = read_with(&document, "Parcel", None, &with_geometry_ids());
    assert_eq!(read.column_names(), ["@id", "geom", "geom.@id"]);
    assert_eq!(
        read.field("geom.@id")
            .metadata()
            .get(meta::PATH)
            .map(String::as_str),
        Some("geom/*/@gid")
    );
    assert_eq!(read.strings("geom.@id"), [Some("g1".into())]);
}

#[test]
fn a_geometry_propertys_own_attributes_follow_the_generic_rules() {
    // GML 3.1's `priorityLocation` has a `priority`: a column when it
    // varies, else the geometry column's metadata. A link on the property is
    // the geometry by reference; one that leads out of the feature is kept
    // in a column, and the geometry is null there.
    let point = r#"<gml:Point srsName="EPSG:2180"><gml:pos>1 2</gml:pos></gml:Point>"#;
    let document = gml::gml31_collection(&[
        &parcel(
            "p1",
            &format!(r#"<gml:priorityLocation priority="high">{point}</gml:priorityLocation>"#),
        ),
        &parcel(
            "p2",
            &format!(r#"<gml:priorityLocation priority="low">{point}</gml:priorityLocation>"#),
        ),
        &parcel(
            "p3",
            r##"<gml:priorityLocation priority="low" xlink:href="#elsewhere"/>"##,
        ),
    ]);
    let read = read_document(&document, "Parcel");
    assert_eq!(
        read.column_names(),
        ["@id", "priorityLocation", "@priority", "@href"]
    );
    assert_eq!(
        read.strings("@href"),
        [None, None, Some("elsewhere".into())]
    );
    assert!(read.geometries("priorityLocation")[2].is_none());
    assert_eq!(
        read.strings("@priority"),
        [Some("high".into()), Some("low".into()), Some("low".into())]
    );
    assert_eq!(
        read.field("@priority")
            .metadata()
            .get(meta::PATH)
            .map(String::as_str),
        Some("priorityLocation/@priority")
    );

    let constant = gml::gml31_collection(&[&parcel(
        "p1",
        &format!(r#"<gml:priorityLocation priority="high">{point}</gml:priorityLocation>"#),
    )]);
    let read = read_document(&constant, "Parcel");
    assert_eq!(read.column_names(), ["@id", "priorityLocation"]);
    assert_eq!(
        read.field("priorityLocation")
            .metadata()
            .get(&format!("{}priority", meta::ATTR_PREFIX))
            .map(String::as_str),
        Some("high")
    );
}
