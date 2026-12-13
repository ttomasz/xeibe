//! The curated samples in `tests/data`, read from the generated `samples.json`.
//!
//! The manifest carries what tests need as ground truth, above all the
//! **verified axis order** of every sample (`axis_order`, `axis.expected_first_xy`),
//! which `scripts/corpus/axis_evidence.py` checked against the CRS area of use and
//! places the features are known to lie in. GDAL disagrees with 4 of the 17
//! samples, so tests assert against this, never against GDAL
//! (`docs/geometry.md`, "Observed in real services").

use std::path::PathBuf;

use serde::Deserialize;

use crate::data_dir;
use crate::gdal::GdalReport;

#[derive(Debug, Clone, Deserialize)]
pub struct Sample {
    /// e.g. `pl-prg-address-points`.
    pub name: String,
    /// Path relative to `tests/data`.
    pub file: String,
    /// `"x/y"` or `"y/x"`: how the coordinates are written in this file.
    pub axis_order: String,
    /// What this sample is here for.
    #[serde(default)]
    pub covers: Vec<String>,
    /// Extraction rules and counts.
    #[serde(default)]
    pub extraction: serde_json::Value,
    pub gdal: GdalSummary,
    pub axis: AxisFacts,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GdalSummary {
    /// Path of the `*.gdal.txt` file, relative to `tests/data`.
    pub file: String,
    pub driver: String,
    pub layers: usize,
    /// Features per layer, in the order GDAL lists the layers.
    pub feature_counts: Vec<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AxisFacts {
    /// `"x/y"` or `"y/x"`.
    pub source_order: String,
    /// The first position of the first geometry, exactly as written in the file.
    pub first_position_as_written: Vec<f64>,
    /// The same position in output order (easting/longitude first). This is what
    /// a correct read must produce.
    pub expected_first_xy: Vec<f64>,
    /// What GDAL 3.13.3 made of it.
    pub gdal_first_xy: Option<Vec<f64>>,
    /// `Some(false)` for the samples GDAL reads in the wrong order; `None`
    /// where GDAL's first geometry starts at another position (CityGML: GDAL
    /// picks another geometry property first), so the two can't be compared.
    #[serde(default)]
    pub gdal_agrees: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
struct Manifest {
    samples: Vec<Sample>,
    /// CityGML samples, listed apart (group `citygml` in `samples.toml`).
    /// The two Montréal ones have no srsName, so no verified axis order.
    #[serde(default)]
    citygml: Vec<serde_json::Value>,
    /// IndoorGML samples (group `indoorgml`): local coordinates without an
    /// srsName, so no axis order to verify.
    #[serde(default)]
    indoorgml: Vec<GroupSample>,
}

/// A sample of a group without a verified axis order (IndoorGML's, in a
/// building's local coordinates).
#[derive(Debug, Clone, Deserialize)]
pub struct GroupSample {
    pub name: String,
    /// Path relative to `tests/data`.
    pub file: String,
    /// What this sample is here for.
    #[serde(default)]
    pub covers: Vec<String>,
}

impl Sample {
    pub fn path(&self) -> PathBuf {
        data_dir().join(&self.file)
    }

    pub fn bytes(&self) -> Vec<u8> {
        std::fs::read(self.path()).unwrap_or_else(|e| panic!("reading {}: {e}", self.file))
    }

    pub fn text(&self) -> String {
        String::from_utf8(self.bytes()).expect("samples are UTF-8")
    }

    /// GDAL's `ogrinfo -al` output for this sample.
    pub fn gdal_report(&self) -> GdalReport {
        crate::gdal::report(&self.gdal.file)
    }

    /// `true` if the file writes coordinates in the CRS's (y/x) order.
    pub fn is_yx(&self) -> bool {
        self.axis_order == "y/x"
    }

    /// Features in the whole file, over all layers.
    pub fn total_features(&self) -> u64 {
        self.gdal.feature_counts.iter().sum()
    }

    /// `true` if this sample is a saved WFS response.
    pub fn is_wfs(&self) -> bool {
        self.file.contains("/wfs/")
    }
}

/// Every sample in `tests/data/samples.json`.
pub fn samples() -> Vec<Sample> {
    let text = crate::read_data_str("samples.json");
    let manifest: Manifest = serde_json::from_str(&text).expect("samples.json parses");
    manifest.samples
}

/// The CityGML samples (group `citygml`) whose axis order is verified: all
/// but the two Montréal files, which have no srsName.
pub fn citygml_samples() -> Vec<Sample> {
    let text = crate::read_data_str("samples.json");
    let manifest: Manifest = serde_json::from_str(&text).expect("samples.json parses");
    manifest
        .citygml
        .into_iter()
        .filter(|sample| sample.get("axis_order").is_some())
        .map(|sample| serde_json::from_value(sample).expect("a CityGML sample entry"))
        .collect()
}

/// The IndoorGML samples (group `indoorgml`).
pub fn indoorgml_samples() -> Vec<GroupSample> {
    let text = crate::read_data_str("samples.json");
    let manifest: Manifest = serde_json::from_str(&text).expect("samples.json parses");
    manifest.indoorgml
}

/// One IndoorGML sample by name; panics if it is not in the manifest.
pub fn indoorgml_sample(name: &str) -> GroupSample {
    indoorgml_samples()
        .into_iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no IndoorGML sample named {name:?} in samples.json"))
}

/// One sample by name; panics if it is not in the manifest.
pub fn sample(name: &str) -> Sample {
    samples()
        .into_iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no sample named {name:?} in samples.json"))
}
