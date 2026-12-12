//! Reads of the real CityGML samples in `tests/data` (group `citygml`):
//! feature counts, the verified axis order, and solids against GDAL's.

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
