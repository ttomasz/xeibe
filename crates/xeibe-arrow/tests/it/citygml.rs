//! CityGML read end to end: features in `core:cityObjectMember`, solids as
//! MultiPolygon Z, and solids whose faces are references to the polygons of
//! the building's wall and roof surfaces (`docs/geometry.md`, "Solids",
//! "Geometry by reference").

use xeibe_arrow::report::WarningKind;
use xeibe_arrow::{OnFeatureError, ReadOptions, read};
use xeibe_schema::ScanExtent;
use xeibe_testkit::gml;
use xeibe_testkit::wkt::assert_wkt;

use crate::support::{
    Read, collect, extension_name, read_document, read_with, reopenable_sources, scan_document,
    sources,
};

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
fn each_boundary_surface_keeps_its_type() {
    // `boundedBy[]/*` merges WallSurface and RoofSurface; the element's name
    // says which each surface is, aligned with its geometry.
    let read = read_document(&city_model(), "Building");
    let types = read.string_lists("boundedBy.local-name()");
    let surfaces = read.geometry_lists("lod2MultiSurface");
    let wall_roof = Some(vec![
        Some("WallSurface".to_string()),
        Some("RoofSurface".to_string()),
    ]);
    assert_eq!(types, [wall_roof.clone(), wall_roof]);
    for row in &surfaces {
        assert_eq!(row.as_ref().map(Vec::len), Some(2));
    }
    assert_wkt(
        surfaces[0].as_ref().expect("surfaces")[1]
            .as_ref()
            .expect("the roof"),
        &format!("MULTIPOLYGON Z ({ROOF_WKT})"),
    );
}

#[test]
fn a_settings_file_may_ask_for_an_elements_name_anywhere() {
    use std::collections::HashMap;
    use std::sync::Arc;

    use arrow_schema::{DataType, Field};
    let column = |name: &str, path: &str| {
        Field::new(
            name,
            DataType::List(Arc::new(Field::new("item", DataType::Utf8View, true))),
            true,
        )
        .with_metadata(HashMap::from([(
            xeibe_schema::rules::meta::PATH.to_string(),
            path.to_string(),
        )]))
    };
    let schema = crate::support::schema_of(vec![
        column("surface", "boundedBy[]/local-name()"),
        column("type", "boundedBy[]/*/local-name()"),
    ]);
    let read = read_with(
        &city_model(),
        "Building",
        Some(schema),
        &ReadOptions::default(),
    );
    assert_eq!(
        read.string_lists("surface")[0],
        Some(vec![Some("boundedBy".to_string()); 2])
    );
    assert_eq!(
        read.string_lists("type")[1],
        Some(vec![
            Some("WallSurface".to_string()),
            Some("RoofSurface".to_string())
        ])
    );
}

#[test]
fn a_scan_decides_once_per_srs_name_not_per_geometry_column() {
    // `lod2Solid` and `lod2MultiSurface` share the key (source, srsName,
    // dialect): one decision, from the evidence of both. The walls and the
    // roofs, layers of their own too, have theirs.
    let scan = crate::support::scan_document(&city_model());
    let decisions = scan.axis_decisions();
    let layers: Vec<&str> = decisions
        .iter()
        .map(|(layer, _, _)| &*layer.local)
        .collect();
    assert_eq!(
        layers,
        ["Building", "WallSurface", "RoofSurface"],
        "{decisions:?}"
    );
    assert_eq!(decisions[0].1.srs_name.as_deref(), Some("EPSG:2180"));
}

/// A ground surface whose MultiSurface has the id `{id}`.
fn ground(id: &str) -> String {
    format!(
        "<bldg:boundedBy><bldg:GroundSurface><bldg:lod2MultiSurface>\
         <gml:MultiSurface gml:id=\"{id}\" srsName=\"EPSG:2180\"><gml:surfaceMember>{}</gml:surfaceMember>\
         </gml:MultiSurface></bldg:lod2MultiSurface></bldg:GroundSurface></bldg:boundedBy>",
        polygon(&format!("{id}-polygon"), WALL)
    )
}

fn footprint_by_reference(href: &str) -> String {
    format!("<bldg:lod0FootPrint xlink:href=\"{href}\"/>")
}

#[test]
fn a_geometry_property_given_by_reference_is_read_from_the_feature() {
    // CityGML 3.0's `lod0MultiSurface xlink:href` (SamplyCity): the footprint
    // is the ground surface's geometry. The link may also name a property
    // with an id, whose geometry is taken.
    let document = gml::citygml2_city_model(&[
        &building(
            "b1",
            &(footprint_by_reference("#b1-ground") + &ground("b1-ground")),
        ),
        &building(
            "b2",
            &(footprint_by_reference("#b2-edge")
                + &format!(
                    "<bldg:lod0RoofEdge gml:id=\"b2-edge\"><gml:MultiSurface srsName=\"EPSG:2180\">\
                     <gml:surfaceMember>{}</gml:surfaceMember></gml:MultiSurface></bldg:lod0RoofEdge>",
                    polygon("b2-edge-polygon", ROOF)
                )),
        ),
    ]);
    let read = read_document(&document, "Building");
    assert!(
        !read
            .column_names()
            .iter()
            .any(|name| name.ends_with("@href")),
        "every link was followed: {:?}",
        read.column_names()
    );
    let footprints = read.geometries("lod0FootPrint");
    assert_wkt(
        footprints[0].as_ref().expect("b1's footprint"),
        &format!("MULTIPOLYGON Z ({WALL_WKT})"),
    );
    assert_wkt(
        footprints[1].as_ref().expect("b2's footprint"),
        &format!("MULTIPOLYGON Z ({ROOF_WKT})"),
    );
}

#[test]
fn a_link_out_of_the_feature_is_kept_in_a_column() {
    // b2's footprint is b1's ground surface: another feature, not followed.
    let document = gml::citygml2_city_model(&[
        &building(
            "b1",
            &(footprint_by_reference("#b1-ground") + &ground("b1-ground")),
        ),
        &building("b2", &footprint_by_reference("#b1-ground")),
    ]);
    let read = read_document(&document, "Building");
    // The column holds every link of the property, followed or not.
    assert_eq!(
        read.strings("@href"),
        [Some("b1-ground".to_string()), Some("b1-ground".to_string())]
    );
    let footprints = read.geometries("lod0FootPrint");
    assert!(footprints[0].is_some());
    assert!(
        footprints[1].is_none(),
        "the geometry is null where the link is"
    );
}

#[test]
fn a_link_out_of_the_feature_without_a_column_for_it_is_a_feature_error() {
    // The schema (from a scan that saw no such link) can't hold it.
    use std::collections::HashMap;

    use arrow_schema::{DataType, Field};
    let document =
        gml::citygml2_city_model(&[&building("b2", &footprint_by_reference("#elsewhere"))]);
    let schema = crate::support::schema_of(vec![
        Field::new("lod0FootPrint", DataType::Binary, true).with_metadata(HashMap::from([(
            "ARROW:extension:name".to_string(),
            "geoarrow.wkb".to_string(),
        )])),
    ]);
    let failed = match read(
        sources(&document),
        "Building",
        Some(schema),
        &ReadOptions::default(),
    ) {
        Err(_) => true,
        Ok(reader) => reader.into_iter().any(|batch| batch.is_err()),
    };
    assert!(failed, "a link the schema has no column for");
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

// ---- implicit geometry ------------------------------------------------------

/// A tree placed by an implicit geometry: the template inline (with its
/// `gml:id`) or by reference, a matrix and a reference point in EPSG:2177,
/// which the feature's `boundedBy` gives.
fn tree(id: &str, template: &str) -> String {
    format!(
        "<veg:SolitaryVegetationObject gml:id=\"{id}\">\
         <gml:boundedBy><gml:Envelope srsName=\"urn:ogc:def:crs:EPSG::2177\" srsDimension=\"3\">\
         <gml:lowerCorner>5808400 6427300 50</gml:lowerCorner>\
         <gml:upperCorner>5808500 6427400 60</gml:upperCorner></gml:Envelope></gml:boundedBy>\
         <veg:lod2ImplicitRepresentation><core:ImplicitGeometry>\
         <core:transformationMatrix>2 0 0 0 0 2 0 0 0 0 2 0 0 0 0 1</core:transformationMatrix>\
         {template}\
         <core:referencePoint><gml:Point><gml:pos srsDimension=\"3\">5808404.5 6427315.8 57.6</gml:pos>\
         </gml:Point></core:referencePoint>\
         </core:ImplicitGeometry></veg:lod2ImplicitRepresentation></veg:SolitaryVegetationObject>"
    )
}

const CROWN: &str = "<core:relativeGMLGeometry><gml:MultiSurface gml:id=\"crown\">\
     <gml:surfaceMember><gml:Polygon><gml:exterior><gml:LinearRing>\
     <gml:posList srsDimension=\"3\">0 0 0 1 0 0 1 2 0 0 0 0</gml:posList>\
     </gml:LinearRing></gml:exterior></gml:Polygon></gml:surfaceMember>\
     </gml:MultiSurface></core:relativeGMLGeometry>";
const CROWN_WKT: &str = "MULTIPOLYGON Z (((0 0 0,1 0 0,1 2 0,0 0 0)))";

/// The second tree reuses the first one's template.
fn trees() -> String {
    gml::citygml2_city_model(&[
        &tree("t1", CROWN),
        &tree("t2", "<core:relativeGMLGeometry xlink:href=\"#crown\"/>"),
    ])
}

fn layer_of_trees(options: &ReadOptions) -> crate::support::Read {
    read_with(&trees(), "SolitaryVegetationObject", None, options)
}

#[test]
fn a_template_is_read_in_its_local_coordinates() {
    // EPSG:2177 is northing first and the URN promises it, so the reference
    // point is swapped; the template inherits no srsName and is never swapped.
    let read = layer_of_trees(&ReadOptions::default());
    let templates = read.geometries("relativeGMLGeometry");
    assert_wkt(templates[0].as_ref().expect("the template"), CROWN_WKT);
    assert!(templates[1].is_none(), "the second tree has only the link");
    let points = read.geometries("referencePoint");
    assert_wkt(
        points[0].as_ref().expect("a point"),
        "POINT Z (6427315.8 5808404.5 57.6)",
    );
}

#[test]
fn a_template_has_no_crs_and_is_not_reprojected() {
    let read = layer_of_trees(&ReadOptions::default());
    let crs = |column: &str| {
        read.field(column)
            .metadata()
            .get("ARROW:extension:metadata")
            .cloned()
            .unwrap_or_default()
    };
    assert!(
        !crs("relativeGMLGeometry").contains("crs"),
        "{}",
        crs("relativeGMLGeometry")
    );
    assert!(
        crs("referencePoint").contains("2177"),
        "{}",
        crs("referencePoint")
    );

    let mut converting = ReadOptions::default();
    converting.geometry.target_crs = Some("EPSG:4326".into());
    let read = layer_of_trees(&converting);
    assert_wkt(
        read.geometries("relativeGMLGeometry")[0]
            .as_ref()
            .expect("the template"),
        CROWN_WKT,
    );
    let point = read.geometries("referencePoint")[0]
        .clone()
        .expect("a point");
    let lon = point.first_vertex().expect("a vertex")[0];
    assert!(
        (16.0..18.0).contains(&lon),
        "the point is converted: {point}"
    );
}

#[test]
fn a_shared_template_is_joined_by_its_id() {
    // The tree that reuses a template keeps the link, without its `#`; the
    // tree that holds it gives the template's id.
    let read = layer_of_trees(&ReadOptions::default());
    assert_eq!(read.strings("@href"), [None, Some("crown".to_string())]);
    assert_eq!(
        read.strings("relativeGMLGeometry.@id"),
        [Some("crown".to_string()), None]
    );
}

#[test]
fn a_template_is_no_part_of_the_extent() {
    let scan = xeibe_arrow::scan(sources(&trees()), ScanExtent::Full, &ReadOptions::default())
        .expect("a scan");
    let layer = &scan.layers()[0];
    let [min_x, min_y, _, _] = layer.extent.expect("an extent");
    assert!(min_x > 1e6 && min_y > 1e6, "{:?}", layer.extent);
}

#[test]
fn the_settings_give_the_reference_point_a_crs_and_the_template_none() {
    // A read with them needs no sample of the data: the template's CRS is
    // none by design, not unknown.
    let scan = xeibe_arrow::scan(sources(&trees()), ScanExtent::Full, &ReadOptions::default())
        .expect("a scan");
    let settings = scan.to_settings().expect("settings");
    let layer = settings.layers.values().next().expect("a layer");
    let crs = |column: &str| match &layer[column] {
        xeibe_arrow::ColumnSpec::Detailed { crs, .. } => crs.clone(),
        xeibe_arrow::ColumnSpec::Type(_) => None,
    };
    assert_eq!(
        crs("referencePoint").as_deref(),
        Some("urn:ogc:def:crs:EPSG::2177")
    );
    assert_eq!(crs("relativeGMLGeometry"), None);

    let schema = settings
        .schema("SolitaryVegetationObject")
        .expect("a schema");
    let read = read_with(
        &trees(),
        "SolitaryVegetationObject",
        Some(schema),
        &ReadOptions::default(),
    );
    let has_crs = |column: &str| {
        read.field(column)
            .metadata()
            .get("ARROW:extension:metadata")
            .is_some_and(|metadata| metadata.contains("\"crs\""))
    };
    assert!(has_crs("referencePoint"));
    assert!(!has_crs("relativeGMLGeometry"));
    assert_eq!(
        crs("lod2ImplicitRepresentation").as_deref(),
        Some("urn:ogc:def:crs:EPSG::2177")
    );
    assert!(has_crs("lod2ImplicitRepresentation"));
}

// ---- implicit geometry placed --------------------------------------------------

/// The trees of [`trees`] placed: the crown scaled by 2 at the reference
/// point. The matrix's x and y are the reference point's as written,
/// northing then easting here, so the placed crown is swapped with it.
const PLACED_WKT: &str = "MULTIPOLYGON Z (((6427315.8 5808404.5 57.6,6427315.8 5808406.5 57.6,\
     6427319.8 5808406.5 57.6,6427315.8 5808404.5 57.6)))";

/// Read from a source that can be opened twice, as a file can.
fn read_reopenable(document: &str, layer: &str, options: &ReadOptions) -> Read {
    collect(read(reopenable_sources(document), layer, None, options).expect("a reader"))
}

fn template_warnings(read: &Read) -> Vec<String> {
    read.report
        .warnings
        .iter()
        .filter(|warning| warning.kind == WarningKind::ImplicitTemplate)
        .map(|warning| warning.message.clone())
        .collect()
}

/// A city furniture with an implicit geometry in EPSG:25832 (easting
/// first): `matrix`, if any, and `template`.
fn furniture(id: &str, matrix: Option<&str>, template: &str) -> String {
    let matrix = matrix
        .map(|matrix| format!("<core:transformationMatrix>{matrix}</core:transformationMatrix>"))
        .unwrap_or_default();
    format!(
        "<frn:CityFurniture xmlns:frn=\"http://www.opengis.net/citygml/cityfurniture/2.0\" \
         gml:id=\"{id}\"><frn:lod2ImplicitRepresentation><core:ImplicitGeometry>{matrix}{template}\
         <core:referencePoint><gml:Point srsName=\"EPSG:25832\">\
         <gml:pos srsDimension=\"3\">500000 5900000 10</gml:pos></gml:Point></core:referencePoint>\
         </core:ImplicitGeometry></frn:lod2ImplicitRepresentation></frn:CityFurniture>"
    )
}

#[test]
fn an_implicit_geometry_is_its_template_placed_at_its_reference_point() {
    // The second tree's template is in the first tree.
    let read = read_reopenable(
        &trees(),
        "SolitaryVegetationObject",
        &ReadOptions::default(),
    );
    let placed = read.geometries("lod2ImplicitRepresentation");
    assert_eq!(placed.len(), 2);
    for tree in &placed {
        assert_wkt(tree.as_ref().expect("a placed tree"), PLACED_WKT);
    }
    assert_eq!(template_warnings(&read), Vec::<String>::new());
    let metadata = read
        .field("lod2ImplicitRepresentation")
        .metadata()
        .get("ARROW:extension:metadata")
        .cloned()
        .unwrap_or_default();
    assert!(metadata.contains("2177"), "{metadata}");
    // The parts are columns as before.
    assert_wkt(
        read.geometries("relativeGMLGeometry")[0]
            .as_ref()
            .expect("the template"),
        CROWN_WKT,
    );
}

#[test]
fn a_template_later_in_the_file_is_found_whichever_thread_reads_the_tree() {
    let document = gml::citygml2_city_model(&[
        &tree("t1", "<core:relativeGMLGeometry xlink:href=\"#crown\"/>"),
        &tree("t2", "<core:relativeGMLGeometry xlink:href=\"#crown\"/>"),
        &tree("t3", CROWN),
    ]);
    for threads in [1, 4] {
        let mut options = ReadOptions {
            threads,
            preserve_order: true,
            ..ReadOptions::default()
        };
        // A chunk per tree.
        options.splitter.target_chunk_bytes = 1;
        let read = read_reopenable(&document, "SolitaryVegetationObject", &options);
        let placed = read.geometries("lod2ImplicitRepresentation");
        assert_eq!(placed.len(), 3, "{threads} threads");
        for tree in &placed {
            assert_wkt(tree.as_ref().expect("a placed tree"), PLACED_WKT);
        }
    }
}

#[test]
fn a_template_in_a_feature_of_another_layer_is_found() {
    // Without a matrix, the template is only moved.
    let document = gml::citygml2_city_model(&[
        &tree("t1", CROWN),
        &furniture(
            "f1",
            None,
            "<core:relativeGMLGeometry xlink:href=\"#crown\"/>",
        ),
    ]);
    let read = read_reopenable(&document, "CityFurniture", &ReadOptions::default());
    assert_wkt(
        read.geometries("lod2ImplicitRepresentation")[0]
            .as_ref()
            .expect("placed"),
        "MULTIPOLYGON Z (((500000 5900000 10,500001 5900000 10,500001 5900002 10,500000 5900000 10)))",
    );
}

#[test]
fn a_matrix_turns_the_template() {
    // A quarter turn counterclockwise, in a CRS with easting first.
    let document = gml::citygml2_city_model(&[&furniture(
        "f1",
        Some("0 -1 0 0  1 0 0 0  0 0 1 0  0 0 0 1"),
        CROWN,
    )]);
    let read = read_reopenable(&document, "CityFurniture", &ReadOptions::default());
    assert_wkt(
        read.geometries("lod2ImplicitRepresentation")[0]
            .as_ref()
            .expect("placed"),
        "MULTIPOLYGON Z (((500000 5900000 10,500000 5900001 10,499998 5900001 10,500000 5900000 10)))",
    );
}

#[test]
fn a_template_not_found_is_a_warning_not_an_error() {
    let document = gml::citygml2_city_model(&[
        &tree("t1", CROWN),
        &tree("t2", "<core:relativeGMLGeometry xlink:href=\"#missing\"/>"),
    ]);
    let read = read_reopenable(
        &document,
        "SolitaryVegetationObject",
        &ReadOptions::default(),
    );
    let placed = read.geometries("lod2ImplicitRepresentation");
    assert!(placed[0].is_some());
    assert!(placed[1].is_none(), "nothing to place");
    let warnings = template_warnings(&read);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("#missing"), "{warnings:?}");
}

#[test]
fn a_source_read_once_places_only_the_templates_inside_each_feature() {
    // stdin can't be read a second time for the templates of other features.
    let read = read_with(
        &trees(),
        "SolitaryVegetationObject",
        None,
        &ReadOptions::default(),
    );
    let placed = read.geometries("lod2ImplicitRepresentation");
    assert_wkt(placed[0].as_ref().expect("the first tree"), PLACED_WKT);
    assert!(placed[1].is_none());
    let warnings = template_warnings(&read);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("could not be looked up"),
        "{warnings:?}"
    );
}

#[test]
fn a_placed_geometry_is_reprojected_and_its_template_is_not() {
    let mut options = ReadOptions::default();
    options.geometry.target_crs = Some("EPSG:4326".into());
    let read = read_reopenable(&trees(), "SolitaryVegetationObject", &options);
    for tree in read.geometries("lod2ImplicitRepresentation") {
        let tree = tree.expect("a placed tree");
        let lon = tree.first_vertex().expect("a vertex")[0];
        assert!((16.0..18.0).contains(&lon), "{tree}");
    }
    assert_wkt(
        read.geometries("relativeGMLGeometry")[0]
            .as_ref()
            .expect("the template"),
        CROWN_WKT,
    );
}

// ---- nested city objects ------------------------------------------------------

/// A wall surface `id`, with a window `window` in it if given (CityGML 2.0's
/// `opening`).
fn wall(id: &str, window: Option<&str>) -> String {
    let surface = |property: &str, id: &str| {
        format!(
            "<bldg:{property}><gml:MultiSurface srsName=\"EPSG:2180\"><gml:surfaceMember>{}\
             </gml:surfaceMember></gml:MultiSurface></bldg:{property}>",
            polygon(&format!("{id}-polygon"), WALL)
        )
    };
    let opening = window
        .map(|window| {
            format!(
                "<bldg:opening><bldg:Window gml:id=\"{window}\">{}</bldg:Window></bldg:opening>",
                surface("lod3MultiSurface", window)
            )
        })
        .unwrap_or_default();
    format!(
        "<bldg:boundedBy><bldg:WallSurface gml:id=\"{id}\">{}{opening}</bldg:WallSurface></bldg:boundedBy>",
        surface("lod2MultiSurface", id)
    )
}

fn part(id: &str, body: &str) -> String {
    format!(
        "<bldg:consistsOfBuildingPart><bldg:BuildingPart gml:id=\"{id}\">{body}\
         </bldg:BuildingPart></bldg:consistsOfBuildingPart>"
    )
}

/// `b1`: a wall `w1` with a window, and a part `p1` with a wall `w2` and a
/// part `p2` in it with a wall `w3`. `b2`: a wall `w4`.
fn nested_city() -> String {
    gml::citygml2_city_model(&[
        &building(
            "b1",
            &(wall("w1", Some("window1"))
                + &part("p1", &(wall("w2", None) + &part("p2", &wall("w3", None))))),
        ),
        &building("b2", &wall("w4", None)),
    ])
}

fn some(values: &[&str]) -> Vec<Option<String>> {
    values.iter().map(|value| Some(value.to_string())).collect()
}

/// A layer's local name, feature count and the types it is nested in.
type Listed = (String, u64, Vec<(String, u64)>);

#[test]
fn a_scan_lists_nested_city_objects_as_layers() {
    let scan = scan_document(&nested_city());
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
    let named = |name: &str, count: u64, nested_in: &[(&str, u64)]| {
        let nested_in = nested_in
            .iter()
            .map(|(parent, n)| (parent.to_string(), *n))
            .collect();
        (name.to_string(), count, nested_in)
    };
    assert_eq!(
        layers,
        [
            named("Building", 2, &[]),
            named("WallSurface", 4, &[("Building", 2), ("BuildingPart", 2)]),
            named("Window", 1, &[("WallSurface", 1)]),
            named("BuildingPart", 2, &[("Building", 1), ("BuildingPart", 1)]),
        ]
    );
}

#[test]
fn a_nested_layer_has_a_row_per_element_and_says_where_it_is() {
    let read = read_document(&nested_city(), "WallSurface");
    assert_eq!(read.strings("@id"), some(&["w1", "w2", "w3", "w4"]));
    assert_eq!(read.strings("parent.@id"), some(&["b1", "p1", "p2", "b2"]));
    assert_eq!(
        read.strings("parent.local-name()"),
        some(&["Building", "BuildingPart", "BuildingPart", "Building"])
    );
    assert_eq!(read.strings("feature.@id"), some(&["b1", "b1", "b1", "b2"]));
    for wall in read.native_geometries("lod2MultiSurface") {
        assert_wkt(
            &wall.expect("a wall"),
            &format!("MULTIPOLYGON Z ({WALL_WKT})"),
        );
    }
    // The wall's own window is in its row too.
    assert_eq!(
        read.strings("opening.@id"),
        [Some("window1".to_string()), None, None, None]
    );
}

#[test]
fn a_building_part_in_a_building_part_is_a_row_of_its_own() {
    let read = read_document(&nested_city(), "BuildingPart");
    assert_eq!(read.strings("@id"), some(&["p1", "p2"]));
    assert_eq!(read.strings("parent.@id"), some(&["b1", "p1"]));
    assert_eq!(read.strings("feature.@id"), some(&["b1", "b1"]));
}

#[test]
fn a_window_knows_its_wall() {
    let read = read_document(&nested_city(), "Window");
    assert_eq!(read.strings("@id"), some(&["window1"]));
    assert_eq!(read.strings("parent.@id"), some(&["w1"]));
    assert_eq!(read.strings("parent.local-name()"), some(&["WallSurface"]));
    assert_eq!(read.strings("feature.@id"), some(&["b1"]));
}

#[test]
fn the_building_layer_still_holds_its_walls_as_lists() {
    let read = read_document(&nested_city(), "Building");
    assert_eq!(read.rows(), 2);
    assert!(
        !read
            .column_names()
            .iter()
            .any(|name| name.starts_with("parent."))
    );
}

#[test]
fn a_settings_file_reads_a_nested_layer_without_a_sample() {
    let settings = scan_document(&nested_city())
        .to_settings()
        .expect("settings");
    let schema = settings.schema("WallSurface").expect("a schema");
    let field = schema
        .field_with_name("parent.@id")
        .expect("the parent's id");
    assert_eq!(
        field.metadata().get("gml:path").map(String::as_str),
        Some("parent()/@id")
    );
    let read = read_with(
        &nested_city(),
        "WallSurface",
        Some(schema),
        &ReadOptions::default(),
    );
    assert_eq!(read.strings("parent.@id"), some(&["b1", "p1", "p2", "b2"]));
    assert_eq!(read.strings("feature.@id"), some(&["b1", "b1", "b1", "b2"]));
}

#[test]
fn a_nested_layer_reads_the_same_on_several_threads() {
    let mut options = ReadOptions {
        threads: 4,
        preserve_order: true,
        ..ReadOptions::default()
    };
    // A chunk per building.
    options.splitter.target_chunk_bytes = 1;
    let read = read_with(&nested_city(), "WallSurface", None, &options);
    assert_eq!(read.strings("@id"), some(&["w1", "w2", "w3", "w4"]));
    assert_eq!(read.strings("parent.@id"), some(&["b1", "p1", "p2", "b2"]));
}

#[test]
fn a_nested_element_inherits_the_srs_name_of_its_features_envelope() {
    // EPSG:2177 is northing first, and a URN promises it: the wall, which
    // has no srsName of its own, is swapped as the building's envelope says.
    let document = gml::citygml2_city_model(&[&building(
        "b1",
        "<gml:boundedBy><gml:Envelope srsName=\"urn:ogc:def:crs:EPSG::2177\" srsDimension=\"3\">\
         <gml:lowerCorner>5808400 6427300 50</gml:lowerCorner>\
         <gml:upperCorner>5808500 6427400 60</gml:upperCorner></gml:Envelope></gml:boundedBy>\
         <bldg:boundedBy><bldg:WallSurface gml:id=\"w1\"><bldg:lod2MultiSurface><gml:MultiSurface>\
         <gml:surfaceMember><gml:Polygon><gml:exterior><gml:LinearRing><gml:posList srsDimension=\"3\">\
         5808400 6427300 50 5808401 6427300 50 5808401 6427300 51 5808400 6427300 50\
         </gml:posList></gml:LinearRing></gml:exterior></gml:Polygon></gml:surfaceMember>\
         </gml:MultiSurface></bldg:lod2MultiSurface></bldg:WallSurface></bldg:boundedBy>",
    )]);
    let read = read_document(&document, "WallSurface");
    let wall = read.native_geometries("lod2MultiSurface")[0]
        .clone()
        .expect("a wall");
    assert_eq!(
        wall.first_vertex().expect("a vertex")[..2],
        [6427300.0, 5808400.0]
    );
    let metadata = read
        .field("lod2MultiSurface")
        .metadata()
        .get("ARROW:extension:metadata")
        .cloned()
        .unwrap_or_default();
    assert!(metadata.contains("2177"), "{metadata}");
}

// ---- generic attributes ------------------------------------------------------

/// A building with CityGML 2.0 generic attributes, written as `body`.
fn with_generic_attributes(id: &str, body: &str) -> String {
    format!("<bldg:Building gml:id=\"{id}\">{body}</bldg:Building>")
}

fn generic(kind: &str, name: &str, value: &str) -> String {
    format!("<gen:{kind} name=\"{name}\"><gen:value>{value}</gen:value></gen:{kind}>")
}

fn buildings_with_generic_attributes() -> String {
    gml::citygml2_city_model(&[
        &with_generic_attributes(
            "b1",
            &(generic("stringAttribute", "owner", "city")
                + &generic("intAttribute", "storeys", "3")
                + &generic("doubleAttribute", "height", "9.5")
                + &generic("dateAttribute", "surveyed", "2015-02-18")
                + "<gen:measureAttribute name=\"area\"><gen:value uom=\"m2\">120.5</gen:value></gen:measureAttribute>"),
        ),
        &with_generic_attributes(
            "b2",
            &(generic("intAttribute", "storeys", "12")
                + &generic("stringAttribute", "owner", "state")),
        ),
    ])
}

#[test]
fn each_generic_attribute_is_a_column_of_its_own_type() {
    // GDAL's reading too: a column per name, not a list of names and one of
    // values.
    let read = read_document(&buildings_with_generic_attributes(), "Building");
    assert_eq!(
        read.column_names(),
        ["@id", "owner", "storeys", "height", "surveyed", "area"]
    );
    assert_eq!(
        read.strings("owner"),
        [Some("city".to_string()), Some("state".to_string())]
    );
    assert_eq!(read.i64s("storeys"), [Some(3), Some(12)]);
    assert_eq!(read.f64s("height"), [Some(9.5), None]);
    assert_eq!(read.dates("surveyed"), [Some(16_484), None]);
    assert_eq!(read.f64s("area"), [Some(120.5), None]);
    // The unit of measure is the same throughout: kept in the metadata.
    assert_eq!(
        read.field("area")
            .metadata()
            .get("gml:attr:uom")
            .map(String::as_str),
        Some("m2")
    );
}

#[test]
fn a_generic_attributes_path_names_it_by_its_key() {
    let scan = scan_document(&buildings_with_generic_attributes());
    let settings = scan.to_settings().expect("settings");
    let layer = settings.layers.values().next().expect("a layer");
    let path = |column: &str| match &layer[column] {
        xeibe_arrow::ColumnSpec::Detailed { path, .. } => path.clone(),
        xeibe_arrow::ColumnSpec::Type(_) => None,
    };
    assert_eq!(
        path("owner").as_deref(),
        Some("stringAttribute[@name='owner']/value")
    );
    assert_eq!(
        path("area").as_deref(),
        Some("measureAttribute[@name='area']/value")
    );
}

#[test]
fn the_members_of_a_generic_attribute_set_are_columns_too() {
    // Named like any column: the set's name only where two would clash.
    let set = "<gen:genericAttributeSet name=\"survey\">".to_string()
        + &generic("stringAttribute", "method", "ALS")
        + &generic("intAttribute", "year", "2011")
        + "</gen:genericAttributeSet>";
    let document = gml::citygml2_city_model(&[&with_generic_attributes("b1", &set)]);
    let read = read_document(&document, "Building");
    assert_eq!(read.column_names(), ["@id", "method", "year"]);
    assert_eq!(read.i64s("year"), [Some(2011)]);
}

#[test]
fn the_generic_attributes_of_boundary_surfaces_are_lists_aligned_with_them() {
    let surface = |kind: &str, material: &str| {
        format!(
            "<bldg:boundedBy><bldg:{kind}>{}</bldg:{kind}></bldg:boundedBy>",
            generic("stringAttribute", "material", material)
        )
    };
    let body = surface("WallSurface", "brick")
        + "<bldg:boundedBy><bldg:WallSurface/></bldg:boundedBy>"
        + &surface("RoofSurface", "tiles");
    let document = gml::citygml2_city_model(&[&with_generic_attributes("b1", &body)]);
    let read = read_document(&document, "Building");
    assert_eq!(
        read.string_lists("material"),
        [Some(vec![
            Some("brick".to_string()),
            None,
            Some("tiles".to_string())
        ])]
    );
}

#[test]
fn a_name_with_a_quote_or_a_slash_survives_the_settings() {
    let document = gml::citygml2_city_model(&[&with_generic_attributes(
        "b1",
        &(generic("stringAttribute", "it's/odd", "yes")
            + &generic("stringAttribute", "plain", "no")),
    )]);
    let scan = scan_document(&document);
    let settings = scan.to_settings().expect("settings");
    let text = serde_json::to_string(&settings).expect("settings as JSON");
    assert!(
        text.contains("stringAttribute[@name='it''s/odd']/value"),
        "{text}"
    );
    let settings: xeibe_arrow::Settings = serde_json::from_str(&text).expect("settings back");
    let schema = settings.schema("Building").expect("a schema");
    let read = read_with(&document, "Building", Some(schema), &ReadOptions::default());
    assert_eq!(read.strings("it's/odd"), [Some("yes".to_string())]);
    assert_eq!(read.strings("plain"), [Some("no".to_string())]);
}

#[test]
fn a_settings_file_may_key_a_step_on_an_attribute() {
    use std::collections::HashMap;

    use arrow_schema::{DataType, Field};
    let column = |name: &str, data_type: DataType, path: &str| {
        Field::new(name, data_type, true).with_metadata(HashMap::from([(
            xeibe_schema::rules::meta::PATH.to_string(),
            path.to_string(),
        )]))
    };
    let schema = crate::support::schema_of(vec![
        // Double quotes, a prefix, and `*` for any type of generic attribute.
        column(
            "owner",
            DataType::Utf8View,
            "gen:stringAttribute[@name=\"owner\"]/value",
        ),
        column("storeys", DataType::Int64, "*[@name='storeys']/value"),
    ]);
    let schema = std::sync::Arc::new(schema.as_ref().clone().with_metadata(HashMap::from([(
        xeibe_schema::rules::meta::NS.to_string(),
        format!("{{\"gen\": \"{}\"}}", gml::CITYGML_2_GENERICS),
    )])));
    let read = read_with(
        &buildings_with_generic_attributes(),
        "Building",
        Some(schema),
        &ReadOptions::default(),
    );
    assert_eq!(
        read.strings("owner"),
        [Some("city".to_string()), Some("state".to_string())]
    );
    assert_eq!(read.i64s("storeys"), [Some(3), Some(12)]);
}

/// A CityGML 3.0 building whose generic attributes are `(type, name,
/// value)`: `genericAttribute` properties holding the name in an element.
fn citygml3_building(id: &str, attributes: &[(&str, &str, &str)]) -> String {
    let attributes: String = attributes
        .iter()
        .map(|(kind, name, value)| {
            format!(
                "<genericAttribute><gen:{kind}><gen:name>{name}</gen:name>\
                 <gen:value>{value}</gen:value></gen:{kind}></genericAttribute>"
            )
        })
        .collect();
    format!(
        "<cityObjectMember><bldg:Building gml:id=\"{id}\">{attributes}</bldg:Building></cityObjectMember>"
    )
}

fn citygml3_city_model(buildings: &[String]) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <CityModel xmlns=\"http://www.opengis.net/citygml/3.0\" \
         xmlns:gen=\"http://www.opengis.net/citygml/generics/3.0\" \
         xmlns:bldg=\"http://www.opengis.net/citygml/building/3.0\" \
         xmlns:gml=\"http://www.opengis.net/gml/3.2\">{}</CityModel>",
        buildings.concat()
    )
}

#[test]
fn citygml_3_generic_attributes_are_named_by_their_name_element() {
    let document = citygml3_city_model(&[
        citygml3_building(
            "b1",
            &[
                ("StringAttribute", "owner", "city"),
                ("IntAttribute", "storeys", "3"),
            ],
        ),
        citygml3_building("b2", &[("IntAttribute", "storeys", "12")]),
    ]);
    let read = read_document(&document, "Building");
    assert_eq!(read.column_names(), ["@id", "owner", "storeys"]);
    assert_eq!(read.strings("owner"), [Some("city".to_string()), None]);
    assert_eq!(read.i64s("storeys"), [Some(3), Some(12)]);

    let scan = scan_document(&document);
    let settings = scan.to_settings().expect("settings");
    let layer = settings.layers.values().next().expect("a layer");
    match &layer["storeys"] {
        xeibe_arrow::ColumnSpec::Detailed { path, .. } => assert_eq!(
            path.as_deref(),
            Some("genericAttribute[*/name='storeys']/*/value")
        ),
        other => panic!("{other:?}"),
    }
}
