//! Reads of the real CityGML samples in `tests/data` (group `citygml`):
//! feature counts, the verified axis order, solids and generic attributes
//! against GDAL's, implicit geometry placed and nested city objects as
//! layers (which GDAL doesn't do).

use xeibe_arrow::{OnFeatureError, ReadOptions, read};
use xeibe_geom::{AxisOrderMode, options::GeomEncoding};
use xeibe_testkit::samples::{Sample, citygml_samples};
use xeibe_testkit::wkt::{G, Tol, diff};

use crate::support::{Read, collect, extension_name, file_sources};

/// Geometry as WKB; TINs, which are unsupported, are null geometries.
fn options(axis: AxisOrderMode) -> ReadOptions {
    let mut options = ReadOptions::default();
    options.inference.geometry_encoding = GeomEncoding::Wkb;
    options.geometry.axis.mode = axis;
    options.on_feature_error = OnFeatureError::NullGeometry;
    options
}

fn read_layer(sample: &Sample, layer: &str, options: &ReadOptions) -> Read {
    let reader = read(file_sources(&sample.file), layer, None, options)
        .unwrap_or_else(|e| panic!("{}: reading {layer}: {e}", sample.name));
    collect(reader)
}

/// GDAL's layers but `Appearance`: appearances (`app:appearanceMember`) are
/// not read.
fn layer_names(sample: &Sample) -> Vec<String> {
    sample
        .gdal_report()
        .layers
        .iter()
        .map(|layer| layer.name.clone())
        .filter(|name| name != "Appearance")
        .collect()
}

/// Every vertex of every geometry column, lists included, of every layer.
fn vertices(sample: &Sample, options: &ReadOptions) -> Vec<Vec<f64>> {
    let mut out = Vec::new();
    for layer in layer_names(sample) {
        let read = read_layer(sample, &layer, options);
        for field in read.schema.fields() {
            let geometries: Vec<G> = match field.data_type() {
                arrow_schema::DataType::List(item) | arrow_schema::DataType::LargeList(item)
                    if extension_name(item).is_some() =>
                {
                    read.geometry_lists(field.name())
                        .into_iter()
                        .flatten()
                        .flatten()
                        .flatten()
                        .collect()
                }
                _ if extension_name(field).is_some() => read
                    .geometries(field.name())
                    .into_iter()
                    .flatten()
                    .collect(),
                _ => continue,
            };
            out.extend(geometries.iter().flat_map(G::vertices));
        }
    }
    out
}

fn tol() -> Tol {
    Tol {
        abs: 1e-6,
        rel: 0.0,
    }
}

/// Whether the sample's first position, in output order, is among the
/// vertices read.
fn reads_the_verified_order(sample: &Sample, options: &ReadOptions) -> bool {
    let expected = &sample.axis.expected_first_xy;
    vertices(sample, options)
        .iter()
        .any(|v| tol().matches(v[0], expected[0]) && tol().matches(v[1], expected[1]))
}

#[test]
fn every_layer_of_every_citygml_sample_reads_the_features_gdal_counted() {
    for sample in citygml_samples() {
        let report = sample.gdal_report();
        for (layer, expected) in report.layers.iter().zip(&sample.gdal.feature_counts) {
            if layer.name == "Appearance" {
                continue;
            }
            let read = read_layer(&sample, &layer.name, &options(AxisOrderMode::Auto));
            assert_eq!(
                read.rows() as u64,
                *expected,
                "{}: layer {}",
                sample.name,
                layer.name
            );
        }
    }
}

#[test]
fn an_explicit_axis_mode_reads_every_citygml_sample_in_the_verified_order() {
    for sample in citygml_samples() {
        let mode = if sample.is_yx() {
            AxisOrderMode::YX
        } else {
            AxisOrderMode::XY
        };
        assert!(
            reads_the_verified_order(&sample, &options(mode)),
            "{}: {:?} isn't among the vertices read",
            sample.name,
            sample.axis.expected_first_xy
        );
    }
}

#[test]
fn auto_finds_the_verified_axis_order_of_every_citygml_sample() {
    // GUGiK's 3D models are found by their producer quirk (`docs/geometry.md`,
    // "Observed in real services"), Poznań's `urn:ogc:def:crs:EPSG::2177`
    // written x/y by the range check: PL-2000 zone 6's eastings start with
    // 6 500 000 and its northings don't.
    let wrong: Vec<String> = citygml_samples()
        .into_iter()
        .filter(|sample| !reads_the_verified_order(sample, &options(AxisOrderMode::Auto)))
        .map(|sample| sample.name)
        .collect();
    assert!(wrong.is_empty(), "Auto read these wrongly: {wrong:?}");
}

#[test]
fn solids_and_tins_match_gdal() {
    // GDAL makes a solid a PolyhedralSurface of the same polygons, in the
    // same order, and a TriangulatedSurface a TIN of the same triangles.
    // Where GDAL reads the other axis order, its geometry is compared
    // swapped.
    let mut compared = 0;
    let mut tins = 0;
    for sample in citygml_samples() {
        let report = sample.gdal_report();
        for layer in &report.layers {
            let Some(column) = layer.geometry_column.as_deref() else {
                continue;
            };
            let tin = layer
                .features
                .iter()
                .filter_map(|feature| feature.wkt.as_deref())
                .any(|wkt| wkt.starts_with("TIN"));
            if !column.ends_with("Solid") && !tin {
                continue;
            }
            let read = read_layer(&sample, &layer.name, &options(AxisOrderMode::Auto));
            let ours = read.geometries(column);
            assert_eq!(ours.len(), layer.features.len(), "{}", sample.name);
            for (feature, ours) in layer.features.iter().zip(ours) {
                let Some(wkt) = feature.wkt.as_deref() else {
                    assert!(ours.is_none(), "{}: GDAL has no solid", sample.name);
                    continue;
                };
                let as_multipolygon = wkt.replace("POLYHEDRALSURFACE", "MULTIPOLYGON").replacen(
                    "TIN",
                    "MULTIPOLYGON",
                    1,
                );
                let mut gdal = G::parse(&as_multipolygon)
                    .unwrap_or_else(|e| panic!("{}: GDAL's WKT: {e}", sample.name));
                if sample.axis.gdal_agrees == Some(false) {
                    gdal = gdal.swapped_xy();
                }
                let ours = ours.unwrap_or_else(|| panic!("{}: no solid", sample.name));
                if let Some(message) = diff(&ours, &gdal, tol()) {
                    panic!("{}: {message}", sample.name);
                }
                compared += 1;
                tins += usize::from(tin);
            }
        }
    }
    assert!(compared >= 5, "only {compared} solids and TINs compared");
    assert!(tins >= 1, "no TIN compared");
}

/// `YYYY-MM-DD` of a day since 1970-01-01 (proleptic Gregorian).
fn civil(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// A value of one of our scalar columns as text, or `None` for a type this
/// comparison leaves out.
fn values_as_text(read: &Read, column: &str) -> Option<Vec<Option<String>>> {
    use arrow_schema::{DataType, TimeUnit};
    let text = |values: Vec<Option<String>>| Some(values);
    match read.data_type(column) {
        DataType::Utf8View | DataType::Utf8 | DataType::LargeUtf8 => text(read.strings(column)),
        DataType::Int64 => text(
            read.i64s(column)
                .into_iter()
                .map(|v| v.map(|v| v.to_string()))
                .collect(),
        ),
        DataType::Float64 => text(
            read.f64s(column)
                .into_iter()
                .map(|v| v.map(|v| v.to_string()))
                .collect(),
        ),
        DataType::Date32 => text(
            read.dates(column)
                .into_iter()
                .map(|v| v.map(|days| civil(days.into())))
                .collect(),
        ),
        DataType::Timestamp(TimeUnit::Microsecond, _) => text(
            read.timestamps(column)
                .into_iter()
                .map(|v| {
                    v.map(|micros| {
                        let seconds = micros.div_euclid(1_000_000);
                        let time = seconds.rem_euclid(86_400);
                        format!(
                            "{} {:02}:{:02}:{:02}",
                            civil(seconds.div_euclid(86_400)),
                            time / 3600,
                            time / 60 % 60,
                            time % 60
                        )
                    })
                })
                .collect(),
        ),
        _ => None,
    }
}

/// GDAL's text and ours mean the same value: equal numbers, or equal text
/// once GDAL's `YYYY/MM/DD` dates are written with dashes.
fn same_value(gdal: &str, ours: &str) -> bool {
    if let (Ok(a), Ok(b)) = (gdal.parse::<f64>(), ours.parse::<f64>()) {
        return (a - b).abs() <= 1e-9 * a.abs().max(1.0);
    }
    let bytes = gdal.as_bytes();
    let date = bytes.len() >= 10 && bytes[4] == b'/' && bytes[7] == b'/';
    let gdal = if date {
        gdal.replacen('/', "-", 2)
    } else {
        gdal.to_string()
    };
    let midnight = |text: &str| text.strip_suffix(" 00:00:00").unwrap_or(text).to_string();
    midnight(&gdal) == midnight(ours)
}

#[test]
fn generic_attributes_match_gdal() {
    // GDAL makes each CityGML 1.0/2.0 generic attribute of a feature a
    // field named after it, as the scan does.
    let mut compared = 0;
    for sample in citygml_samples() {
        let report = sample.gdal_report();
        for layer in &report.layers {
            if layer.name == "Appearance" {
                continue;
            }
            // Outside a CityModel (Espoo's WFS response) GDAL makes no
            // generic attribute a field: it lists every value in `value`.
            let gdal_lists_them = layer
                .fields
                .iter()
                .any(|(name, kind)| name == "value" && kind.ends_with("List"));
            if gdal_lists_them {
                continue;
            }
            let read = read_layer(&sample, &layer.name, &options(AxisOrderMode::Auto));
            for field in read.schema.fields() {
                let path = field
                    .metadata()
                    .get(xeibe_schema::rules::meta::PATH)
                    .map_or("", String::as_str);
                let top_level_generic = path.contains("[@name=") && !path.contains("[]");
                if !top_level_generic {
                    continue;
                }
                let gdal_field = |name: &str| {
                    layer
                        .fields
                        .iter()
                        .find(|(field, _)| field == name)
                        .map(|(_, kind)| kind.as_str())
                };
                // GDAL 3.13 doesn't know `gen:dateAttribute`: it reads one
                // as a field `value` (a list of every value, where a feature
                // has more than one of them).
                // GDAL adds `_` to a name that differs from an earlier one
                // only in case (`google_url_` after `GOOGLE_URL`).
                let renamed = format!("{}_", field.name());
                let (gdal_name, kind) = match gdal_field(field.name()) {
                    Some(kind) => (field.name().as_str(), kind),
                    None if gdal_field(&renamed).is_some() => {
                        (renamed.as_str(), gdal_field(&renamed).expect("checked"))
                    }
                    None if gdal_field("value").is_some() && path.contains("dateAttribute[") => {
                        ("value", gdal_field("value").expect("checked"))
                    }
                    None => {
                        // GDAL leaves out a generic attribute that is always
                        // empty; ours is a column of nulls.
                        let ours = values_as_text(&read, field.name()).unwrap_or_default();
                        assert!(
                            ours.iter().all(Option::is_none),
                            "{}: GDAL has no field {:?} in {}",
                            sample.name,
                            field.name(),
                            layer.name
                        );
                        continue;
                    }
                };
                if kind.contains("List") {
                    continue;
                }
                let Some(ours) = values_as_text(&read, field.name()) else {
                    continue;
                };
                let nested: Vec<String> = read
                    .column_names()
                    .into_iter()
                    .filter(|name| name.ends_with(&format!(".{}", field.name())))
                    .collect();
                for (index, ours) in ours.iter().enumerate() {
                    let gdal = layer
                        .attr(index, gdal_name)
                        .filter(|value| *value != "(null)");
                    match (gdal, ours.as_deref()) {
                        (None, None) => {}
                        (Some(gdal), Some(ours)) if same_value(gdal, ours) => {}
                        // GDAL gives a building the generic attribute of its
                        // building part where the building has none; ours is
                        // in the part's column (`consistsOfBuildingPart.x`).
                        (Some(_), None) if !nested.is_empty() => {}
                        // A field GDAL typed as a number takes text that
                        // isn't one as 0 (`-` in Poznań's trees); ours is a
                        // text column and keeps it.
                        (Some(_), Some(ours))
                            if (kind.starts_with("Integer") || kind.starts_with("Real"))
                                && ours.parse::<f64>().is_err() => {}
                        (gdal, ours) => panic!(
                            "{}: {} feature {index}, {}: GDAL {gdal:?}, ours {ours:?}",
                            sample.name,
                            layer.name,
                            field.name()
                        ),
                    }
                    compared += 1;
                }
            }
        }
    }
    assert!(compared >= 300, "only {compared} values compared");
}

#[test]
fn the_appearances_that_are_not_read_are_reported() {
    // GDAL reads them as a layer `Appearance`; the scan lists them, and a
    // read of any layer warns.
    use xeibe_arrow::report::WarningKind;
    let mut reported = Vec::new();
    for sample in citygml_samples() {
        let gdal = sample
            .gdal_report()
            .layer("Appearance")
            .map_or(0, |layer| layer.feature_count);
        let scan = xeibe_arrow::scan(
            file_sources(&sample.file),
            xeibe_schema::ScanExtent::Full,
            &options(AxisOrderMode::Auto),
        )
        .expect("a scan");
        let counted: u64 = scan.appearance_members().iter().map(|(_, n)| n).sum();
        assert_eq!(counted, gdal, "{}", sample.name);

        let layer = &layer_names(&sample)[0];
        let reader = read(
            file_sources(&sample.file),
            layer,
            None,
            &options(AxisOrderMode::Auto),
        )
        .expect("a read");
        let read = collect(reader);
        let warnings: Vec<&str> = read
            .report
            .warnings
            .iter()
            .filter(|warning| warning.kind == WarningKind::SkippedAppearance)
            .map(|warning| warning.message.as_str())
            .collect();
        assert_eq!(warnings.len(), usize::from(gdal > 0), "{}", sample.name);
        if gdal > 0 {
            assert!(warnings[0].contains("CityGML appearance"), "{warnings:?}");
            reported.push(sample.name);
        }
    }
    assert!(!reported.is_empty(), "{reported:?}");

    // Montréal's textured building, which has no srsName to check an axis
    // order by, so it isn't one of the samples above.
    let montreal = "samples/ca/montreal-citygml1-textured-building.gml";
    let scan = xeibe_arrow::scan(
        file_sources(montreal),
        xeibe_schema::ScanExtent::Full,
        &ReadOptions::default(),
    )
    .expect("a scan");
    assert_eq!(scan.appearance_members().len(), 1);
    assert_eq!(scan.appearance_members()[0].1, 1);
}

#[test]
fn every_implicit_geometry_is_placed_around_its_reference_point() {
    // Poznań's trees: the first refers to the template the second holds.
    // GDAL reads templates unplaced, so there is nothing of its to compare
    // with; a tree's crown is centred on its reference point.
    let mut placed = 0;
    for sample in citygml_samples() {
        for layer in layer_names(&sample) {
            let read = read_layer(&sample, &layer, &options(AxisOrderMode::Auto));
            let Some(column) = read
                .column_names()
                .into_iter()
                .find(|name| name.ends_with("ImplicitRepresentation"))
            else {
                continue;
            };
            let points = read.geometries("referencePoint");
            for (tree, point) in read.geometries(&column).into_iter().zip(points) {
                let point = point.expect("a reference point");
                let tree = tree.unwrap_or_else(|| panic!("{}: a tree not placed", sample.name));
                let at = point.first_vertex().expect("a position");
                let vertices = tree.vertices();
                let (xs, ys) = (vertices.iter().map(|v| v[0]), vertices.iter().map(|v| v[1]));
                let (min_x, max_x) = (
                    xs.clone().fold(f64::INFINITY, f64::min),
                    xs.fold(f64::NEG_INFINITY, f64::max),
                );
                let (min_y, max_y) = (
                    ys.clone().fold(f64::INFINITY, f64::min),
                    ys.fold(f64::NEG_INFINITY, f64::max),
                );
                assert!(
                    (min_x..=max_x).contains(&at[0]) && (min_y..=max_y).contains(&at[1]),
                    "{}: {point} outside ({min_x} {min_y}, {max_x} {max_y})",
                    sample.name
                );
                assert!(
                    max_x - min_x < 50.0 && max_y - min_y < 50.0,
                    "{}: {tree}",
                    sample.name
                );
                placed += 1;
            }
        }
    }
    assert!(placed >= 2, "only {placed} implicit geometries placed");
}

#[test]
fn every_nested_city_object_is_a_row_that_knows_where_it_is() {
    // Walls and roofs in buildings, NRW's building parts, Ingolstadt's
    // windows in their walls, relief components in their relief features.
    let mut layers = Vec::new();
    for sample in citygml_samples() {
        let options = options(AxisOrderMode::Auto);
        let scan = xeibe_arrow::scan(
            file_sources(&sample.file),
            xeibe_schema::ScanExtent::Full,
            &options,
        )
        .unwrap_or_else(|e| panic!("{}: {e}", sample.name));
        for layer in scan
            .layers()
            .into_iter()
            .filter(|layer| !layer.nested_in.is_empty())
        {
            let name = layer.name.to_clark();
            let read = read_layer(&sample, &name, &options);
            assert_eq!(
                read.rows() as u64,
                layer.feature_count,
                "{}: {name}",
                sample.name
            );
            for column in ["parent.local-name()", "feature.@id"] {
                assert!(
                    read.strings(column).iter().all(Option::is_some),
                    "{}: {name}: a row without {column}",
                    sample.name
                );
            }
            let parents = read.strings("parent.local-name()");
            layers.push((sample.name.clone(), layer.name.local.to_string(), parents));
        }
    }
    let parents_of = |sample: &str, layer: &str| {
        layers
            .iter()
            .find(|(name, local, _)| name.contains(sample) && local == layer)
            .map(|(_, _, parents)| parents.iter().flatten().cloned().collect::<Vec<_>>())
            .unwrap_or_else(|| panic!("no {layer} layer in {sample}"))
    };
    assert!(
        parents_of("ingolstadt", "WindowSurface")
            .iter()
            .all(|p| p == "WallSurface")
    );
    assert!(
        parents_of("nrw", "BuildingPart")
            .iter()
            .all(|p| p == "Building")
    );
    assert!(
        parents_of("nrw", "WallSurface")
            .iter()
            .any(|p| p == "BuildingPart")
    );
    assert!(
        layers.len() >= 10,
        "only {} nested layers read",
        layers.len()
    );
}
