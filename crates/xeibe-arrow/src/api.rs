//! The two user-facing operations: [`scan`] and [`read`]
//! (see `docs/architecture.md#user-facing-api-scan-and-read`).

use std::collections::BTreeMap;
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};

use arrow_schema::{DataType, Field, Schema, SchemaRef};
use geoarrow_schema::{Crs, GeoArrowType, Metadata};
use indexmap::IndexMap;
use xeibe_core::parallel::{One, Sequential};
use xeibe_core::{FeatureChunk, QName, SourceId, Sources};
use xeibe_geom::axis::{AxisContext, decide};
use xeibe_geom::{AxisKey, AxisOrderMode, AxisOrderOptions, SrsName};
use xeibe_schema::rules::meta;
use xeibe_schema::{
    DatasetObservation, ElementNode, InferenceOptions, LayerSchema, Merge, SampleOptions,
    ScanExtent, ScanOptions, Scanner, bind_schema, infer_schema,
};

use crate::axis::{AxisDecisions, SharedContexts};
use crate::geometry_column::geoarrow_type;
use crate::pipeline::{ChunkStream, LayerSelector, Pipeline, ReadPlan, lock};
use crate::route::RouteTree;
use crate::{LayerReader, ReadOptions, ReadReport, Settings};

/// List every layer with its inferred schema. Full, or the first N features of
/// the input (late layers may then be missing).
pub fn scan(
    sources: impl Into<Sources>,
    extent: ScanExtent,
    options: &ReadOptions,
) -> crate::Result<ScanResult> {
    let options = &options.effective();
    let scanner = Scanner::new(ScanOptions {
        extent,
        limits: options.inference.limits,
        layers: None,
        splitter: options.splitter.clone(),
        threads: options.threads.max(1),
    });
    let observation = scanner.run(sources.into())?;
    Ok(ScanResult {
        observation,
        options: options.clone(),
    })
}

/// Read one layer. With `schema: None` the schema is inferred from the first
/// `options.sample.features_per_layer` features of that layer (conservative
/// types), then frozen; the reader's schema is known once the sample is complete.
///
/// The schema is the projection: only the paths of its columns are read.
/// A value that doesn't fit its column is a feature error
/// (`options.on_feature_error`).
///
/// `layer` is a local name (`AD_PunktAdresowy`), a prefixed name
/// (`prgad:AD_PunktAdresowy`) or Clark notation (`{uri}AD_PunktAdresowy`).
///
/// When the sample holds the whole layer (the input ended before the sample
/// was full), the schema describes all the data: `min_typed_values` does not
/// apply.
pub fn read(
    sources: impl Into<Sources>,
    layer: &str,
    schema: Option<SchemaRef>,
    options: &ReadOptions,
) -> crate::Result<LayerReader> {
    let options = &options.effective();
    let mut selector = LayerSelector::parse(layer);
    let mut splitter = options.splitter.clone();
    // A nested type (a CityGML wall, an IndoorGML room) is inside features
    // of other types.
    let nested = xeibe_core::nested::is_nested_type(&selector.filter());
    splitter.layers = (!nested).then(|| vec![selector.filter()]);
    let contexts: SharedContexts = Arc::default();
    let stream = ChunkStream::new(sources.into(), splitter, contexts.clone());
    let source_warnings = stream.warnings();
    let templates = stream.templates();
    let helper = stream.helper();
    // The sample is taken in order on this thread; the workers read the rest.
    let mut chunks = Sequential::new(stream);

    // A sample: for the schema, and for `Auto` axis evidence.
    // A given schema's geometry columns need one too when their CRS is to
    // come from the data: not when it names it (a settings file's `crs`, as
    // the scan writes it), nor for an implicit geometry's template, which
    // has none.
    let has_geometry = schema
        .as_ref()
        .is_none_or(|schema| schema.fields().iter().any(|f| reads_geometry(f)));
    let crs_from_data = options.geometry.crs_override.is_none()
        && schema.as_ref().is_some_and(|schema| {
            schema
                .fields()
                .iter()
                .any(|f| is_geometry(f) && !has_crs(f) && !is_template_column(f))
        });
    let needs_sample = schema.is_none()
        || (has_geometry && (crs_from_data || needs_axis_evidence(&options.geometry.axis)));
    let sample = if needs_sample {
        Some(take_sample(&mut chunks, &contexts, options)?)
    } else {
        None
    };

    let layer_name = match &sample {
        Some(sample) => match sample.observation.layer(layer) {
            Ok((name, _)) => Some(name.clone()),
            Err(error) if schema.is_none() => return Err(error.into()),
            Err(_) => None,
        },
        None => None,
    };
    if let Some(name) = &layer_name {
        selector = LayerSelector::Exact(name.clone());
    }
    let qname = layer_name.clone().unwrap_or_else(|| selector.filter());
    let inference = options.inference.for_layer(&qname.to_clark());

    let layer_schema = match &schema {
        None => {
            let sample = sample.as_ref().expect("a read without a schema samples");
            let sample_options = sample_options(&options.sample, sample.complete);
            infer_schema(
                &sample.observation,
                &qname,
                &options.inference,
                Some(&sample_options),
            )?
        }
        Some(schema) => bind_schema(
            &qname,
            &with_namespaces(schema, &options.namespaces),
            &options.inference,
        )?,
    };

    // Output columns: the projection.
    let base = layer_schema.schema.clone();
    let wanted = |name: &str| {
        options
            .projection
            .as_ref()
            .is_none_or(|names| names.iter().any(|n| n == name))
    };
    let mut fields: Vec<Field> = Vec::new();
    let mut columns: Vec<Option<usize>> = Vec::new();
    let srs = options.geometry.crs_override.clone().or_else(|| {
        let layer = sample.as_ref()?.observation.layers.get(&qname)?;
        let mut srs = BTreeMap::new();
        collect_srs(&layer.root, true, &mut srs);
        srs.into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .map(|(name, _)| name)
    });
    let conversions =
        crate::reproject::Conversions::new(&options.geometry, options.grid_loader.clone())?
            .map(Arc::new);
    if let Some(conversions) = &conversions {
        // Before the read, so that a grid that can't be loaded fails it
        // now: the srsNames of the sample, and those of a given schema.
        let mut seen = BTreeMap::new();
        if let Some(layer) = sample
            .as_ref()
            .and_then(|sample| sample.observation.layers.get(&qname))
        {
            collect_srs(&layer.root, true, &mut seen);
        }
        if schema.is_some() {
            for field in base.fields().iter().filter(|f| is_geometry(f)) {
                if let Some(srs) = field.metadata().get(meta::SRS_NAME) {
                    seen.entry(srs.clone()).or_default();
                }
            }
        }
        for srs in seen.keys() {
            conversions.prepare(Some(srs))?;
        }
    }
    for (index, field) in base.fields().iter().enumerate() {
        if wanted(field.name()) {
            columns.push(Some(fields.len()));
            // An implicit geometry's template is in local coordinates: no CRS.
            let template = layer_schema.routes.get(index).is_some_and(|route| {
                route.attribute.is_none()
                    && route
                        .source_path
                        .last()
                        .is_some_and(xeibe_geom::parse::is_implicit_template)
            });
            let field = match (&schema, &srs) {
                // A given schema without a CRS takes the data's; `crs_override`
                // replaces any.
                (Some(_), Some(srs))
                    if is_geometry(field)
                        && (!has_crs(field) || options.geometry.crs_override.is_some())
                        && !template =>
                {
                    with_crs(field, srs)?
                }
                _ => field.as_ref().clone(),
            };
            // Converted geometries are in the target CRS, whatever the schema says.
            let field = match &options.geometry.target_crs {
                Some(target) if is_geometry(&field) && !template => with_crs(&field, target)?,
                _ => field,
            };
            fields.push(field);
        } else {
            columns.push(None);
        }
    }
    let built = Arc::new(Schema::new_with_metadata(fields, base.metadata().clone()));
    let routes = RouteTree::new(&layer_schema, &columns, built.fields())?;
    let output = match &options.location_column {
        None => built.clone(),
        Some(name) => {
            if built.field_with_name(name).is_ok() {
                return Err(crate::Error::Option {
                    key: "location_column".into(),
                    message: format!("the layer already has a column {name:?}"),
                });
            }
            let mut fields = built.fields().to_vec();
            fields.push(Arc::new(crate::pipeline::location_field(name)));
            Arc::new(Schema::new_with_metadata(fields, built.metadata().clone()))
        }
    };
    let empty = DatasetObservation::default();
    let observation = sample.as_ref().map_or(&empty, |sample| &sample.observation);
    let axis = routes
        .geometry_columns
        .iter()
        .map(|column| {
            AxisDecisions::from_observation(
                observation,
                &qname.to_clark(),
                column,
                &options.geometry.axis,
            )
            .with_contexts(contexts.clone())
        })
        .collect();

    // The settings this read uses: its options, with the axis decisions as a
    // plain mode (as `xeibe gml scan` writes them), and the layer's schema.
    let mut used = Settings::new(options.clone());
    used.options.geometry.axis = plain_axis(observation, &options.geometry.axis);
    used.set_schema(&display_name(observation, &qname), &layer_schema.schema)?;
    let mut report = ReadReport::default();
    if schema.is_none() {
        report.inferred = Some(used.clone());
    }
    let report = Arc::new(Mutex::new(report));

    // A column at a CityGML `lod…ImplicitRepresentation` places its
    // templates, which may be anywhere in the source.
    let places_implicit = layer_schema
        .schema
        .fields()
        .iter()
        .any(|field| reads_geometry(field) && is_implicit_representation_column(field));
    templates.enable(places_implicit);
    let plan = Arc::new(ReadPlan {
        layer_name: layer.to_string(),
        selector,
        schema: output,
        built,
        location: options.location_column.is_some(),
        has_geometry: !routes.geometry_columns.is_empty(),
        routes,
        axis,
        geometry: options.geometry.clone(),
        conversions,
        on_feature_error: options.on_feature_error,
        strip_local_href_hash: inference.gml.strip_local_href_hash,
        empty_as_null: inference.types.empty_as_null,
        batch_size: options.batch_size.max(1),
        templates: places_implicit.then_some(templates),
        nested,
    });
    let buffered = sample.map(|sample| sample.chunks).unwrap_or_default();
    let rest = chunks.rest(buffered.into_iter().map(Ok).collect());
    let batches =
        Pipeline::new(options.clone(), plan.clone(), report.clone()).start(rest, helper)?;
    Ok(LayerReader::new(
        batches,
        report,
        plan,
        source_warnings,
        used,
    ))
}

/// The chunks buffered before the workers start, and what they showed.
struct Sample {
    chunks: Vec<FeatureChunk>,
    observation: DatasetObservation,
    /// The input ended within the sample: it is the whole layer.
    complete: bool,
}

/// Take chunks until `sample.features_per_layer` features of the layer (or
/// `max_buffer_bytes`) are in, or the input ends, and scan them on all
/// threads: the workers aren't running yet.
fn take_sample(
    stream: &mut Sequential<ChunkStream>,
    contexts: &SharedContexts,
    options: &ReadOptions,
) -> crate::Result<Sample> {
    let scanner = Scanner::new(ScanOptions {
        extent: ScanExtent::Full,
        limits: options.inference.limits,
        layers: None,
        splitter: options.splitter.clone(),
        threads: 1,
    });
    let mut sample = Sample {
        chunks: Vec::new(),
        observation: DatasetObservation::default(),
        complete: false,
    };
    let budget = options.sample.features_per_layer;
    let (mut features, mut bytes) = (0u64, 0u64);
    // A chunk after the sample, taken only to tell whether there is more.
    let mut after = None;
    // A panic while splitting goes on to the caller, as it would without a
    // sample.
    let mut next = || {
        stream
            .next()
            .map(|chunk| chunk.unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    };
    loop {
        let Some(chunk) = next() else {
            sample.complete = true;
            break;
        };
        let chunk = chunk?;
        features += chunk.features;
        bytes += chunk.bytes.len() as u64;
        sample.chunks.push(chunk);
        // More features than the budget: some go unscanned.
        if features > budget {
            break;
        }
        if features == budget || bytes >= options.sample.max_buffer_bytes {
            match next() {
                None => sample.complete = true,
                Some(chunk) => after = Some(chunk?),
            }
            break;
        }
    }
    sample.observation = scan_sample(&scanner, &sample.chunks, budget, options.threads)?;
    sample.chunks.extend(after);
    sample.observation.source_context = lock(contexts).clone();
    sample.observation.sampled = !sample.complete;
    sample.observation.add_nested_layers();
    Ok(sample)
}

/// The first `budget` features of `chunks`, scanned on up to `threads`
/// threads and merged in chunk order.
fn scan_sample(
    scanner: &Scanner,
    chunks: &[FeatureChunk],
    budget: u64,
    threads: usize,
) -> crate::Result<DatasetObservation> {
    // Only the first `budget` features count, even where a chunk holds more.
    let mut left = budget;
    let budgets: Vec<u64> = chunks
        .iter()
        .map(|chunk| {
            let take = chunk.features.min(left);
            left -= take;
            take
        })
        .collect();
    let threads = threads.clamp(1, chunks.len().max(1));
    let per_worker = xeibe_core::parallel::fold(
        threads,
        1,
        "xeibe-sample",
        One::new(chunks.iter().zip(budgets).enumerate()),
        None,
        Vec::new,
        |scanned, (i, (chunk, mut budget))| {
            let observation = scanner
                .scan_chunk_limited(chunk, &mut budget)
                .map(|(observation, _)| observation);
            let failed = observation.is_err();
            scanned.push((i, observation));
            if failed {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        },
    )
    .map_err(xeibe_core::Error::from)?;
    let mut scanned: Vec<(usize, xeibe_schema::Result<DatasetObservation>)> =
        per_worker.into_iter().flatten().collect();
    scanned.sort_by_key(|(i, _)| *i);
    let mut observation = DatasetObservation::default();
    for (_, scanned) in scanned {
        observation.merge(scanned?);
    }
    Ok(observation)
}

fn sample_options(options: &SampleOptions, complete: bool) -> SampleOptions {
    let mut options = options.clone();
    if complete {
        // Every value of the layer was seen: there is no unseen data to be
        // careful about.
        options.min_typed_values = 0;
    }
    options
}

/// `Auto` somewhere in the axis options needs evidence from a sample.
fn needs_axis_evidence(options: &AxisOrderOptions) -> bool {
    fn auto(mode: &AxisOrderMode) -> bool {
        match mode {
            AxisOrderMode::Auto => true,
            AxisOrderMode::GmlVersion { gml2, gml3 } => auto(gml2) || auto(gml3),
            _ => false,
        }
    }
    auto(&options.mode) || options.overrides.values().any(auto)
}

/// A given schema with the options' namespaces, unless it declares its own.
fn with_namespaces(schema: &SchemaRef, namespaces: &IndexMap<String, String>) -> Schema {
    let mut schema = schema.as_ref().clone();
    if !namespaces.is_empty() && !schema.metadata().contains_key(meta::NS) {
        let json = serde_json::to_string(namespaces).expect("strings serialize");
        schema.metadata.insert(meta::NS.to_string(), json);
    }
    schema
}

/// The field has GeoArrow CRS metadata.
fn has_crs(field: &Field) -> bool {
    GeoArrowType::from_extension_field(field)
        .ok()
        .flatten()
        .is_some_and(|typ| typ.metadata().crs().crs_value().is_some())
}

/// The geometry field with the CRS of `srs`: PROJJSON for an EPSG code or a
/// compound of them, else `authority:code`, else the srsName as written (as
/// the rule engine writes it for inferred schemas).
pub(crate) fn with_crs(field: &Field, srs: &str) -> crate::Result<Field> {
    let crs = match SrsName::parse(srs).crs {
        Some(crs) => match crs.projjson() {
            Some(value) => Crs::from_projjson(value),
            None => Crs::from_authority_code(crs.authority_code()),
        },
        None => Crs::from_unknown_crs_type(srs.to_string()),
    };
    let typ = geoarrow_type(field)?.with_metadata(Arc::new(Metadata::new(crs, None)));
    let with = typ.to_field(field.name(), field.is_nullable());
    let mut metadata = with.metadata().clone();
    for (key, value) in field.metadata() {
        if !key.starts_with("ARROW:extension:") {
            metadata.insert(key.clone(), value.clone());
        }
    }
    metadata.insert(meta::SRS_NAME.to_string(), srs.to_string());
    Ok(with.with_metadata(metadata))
}

/// The column takes geometry: a GeoArrow type, `geometry[]`, or plain WKB
/// (`bytea`, `bytea[]`).
/// A geometry column whose path ends at a CityGML implicit geometry's
/// property (`lod1ImplicitRepresentation`, …): the placed geometry.
fn is_implicit_representation_column(field: &Field) -> bool {
    let path = field
        .metadata()
        .get(meta::PATH)
        .map_or(field.name().as_str(), String::as_str);
    let last = path.rsplit('/').next().unwrap_or(path);
    let step = last.strip_suffix("[]").unwrap_or(last);
    let local = step.rsplit([':', '}']).next().unwrap_or(step);
    local.ends_with("ImplicitRepresentation")
}

/// A column whose path ends at an implicit geometry's template property
/// (`docs/geometry.md`, "Implicit geometry"), judged by its last step's local
/// name.
fn is_template_column(field: &Field) -> bool {
    let path = field
        .metadata()
        .get(meta::PATH)
        .map_or(field.name().as_str(), String::as_str);
    let last = path.rsplit('/').next().unwrap_or(path);
    let step = last.strip_suffix("[]").unwrap_or(last);
    let local = step.rsplit_once(':').map_or(step, |(_, local)| local);
    xeibe_geom::parse::is_implicit_template(&QName::new(None, local))
}

fn reads_geometry(field: &Field) -> bool {
    let item = match field.data_type() {
        DataType::List(item) | DataType::LargeList(item) if !is_geometry(field) => item.as_ref(),
        _ => field,
    };
    is_geometry(item) || *item.data_type() == DataType::Binary
}

fn is_geometry(field: &Field) -> bool {
    field
        .metadata()
        .get("ARROW:extension:name")
        .is_some_and(|name| name.starts_with("geoarrow."))
}

/// `prefix:local` with the prefix the input used, else Clark notation.
fn display_name(observation: &DatasetObservation, name: &QName) -> String {
    match &name.ns {
        Some(uri) => match observation.prefixes.get(uri) {
            Some(prefix) => format!("{prefix}:{}", name.local),
            None => name.to_clark(),
        },
        None => name.local.to_string(),
    }
}

/// The axis decisions of every geometry key as one mode, plus overrides for
/// the srsNames decided the other way (`docs/geometry.md`, "Decision key and
/// scope"). Without geometry, the options are kept as they are.
fn plain_axis(observation: &DatasetObservation, options: &AxisOrderOptions) -> AxisOrderOptions {
    // srsName → swaps decided for it (per source and dialect).
    let mut decided: BTreeMap<Option<String>, Vec<bool>> = BTreeMap::new();
    for layer in observation.layers.values() {
        for (key, evidence) in layer_evidence(&layer.root) {
            let context = axis_context(observation, key.source.0);
            let decision = decide(&key, &evidence, &context, options);
            decided
                .entry(key.srs_name.clone())
                .or_default()
                .push(decision.swap);
        }
    }
    let all: Vec<bool> = decided.values().flatten().copied().collect();
    if all.is_empty() {
        return options.clone();
    }
    let majority = |swaps: &[bool]| swaps.iter().filter(|swap| **swap).count() * 2 > swaps.len();
    let mode = |swap: bool| {
        if swap {
            AxisOrderMode::YX
        } else {
            AxisOrderMode::XY
        }
    };
    let overall = majority(&all);
    let mut overrides = IndexMap::new();
    for (srs_name, swaps) in decided {
        let Some(srs_name) = srs_name else { continue };
        let swap = majority(&swaps);
        if swap != overall {
            overrides.insert(srs_name, mode(swap));
        }
    }
    AxisOrderOptions {
        mode: mode(overall),
        overrides,
        crs_table: options.crs_table.clone(),
    }
}

fn axis_context(observation: &DatasetObservation, source: u32) -> AxisContext {
    let Some(context) = observation.source_context.get(source as usize) else {
        return AxisContext::default();
    };
    AxisContext {
        fme_produced: context.fme_produced,
        producer: context.producer.clone(),
        wfs_version: context.wfs_version.clone(),
        requested_srs: context.requested_srs.as_deref().map(SrsName::parse),
        requested_bbox: context.requested_bbox,
        source: None,
    }
}

/// Axis evidence of the geometry properties below a feature (not its `boundedBy`).
/// The layer's axis evidence per decision key, merged over its geometry
/// columns: a decision is per key, never per column, as in a read.
fn layer_evidence(root: &ElementNode) -> BTreeMap<AxisKey, xeibe_geom::AxisEvidence> {
    let mut evidence = Vec::new();
    collect_geometry(root, true, &mut evidence);
    let mut merged: BTreeMap<AxisKey, xeibe_geom::AxisEvidence> = BTreeMap::new();
    for (key, evidence) in evidence {
        let key = AxisKey {
            source: SourceId(key.source),
            srs_name: key.srs_name.clone(),
            dialect: key.dialect,
        };
        match merged.get_mut(&key) {
            Some(existing) => existing.merge(evidence.clone()),
            None => {
                merged.insert(key, evidence.clone());
            }
        }
    }
    merged
}

fn collect_geometry<'n>(
    node: &'n ElementNode,
    feature: bool,
    out: &mut Vec<(
        &'n xeibe_schema::geometry_stats::ColumnAxisKey,
        &'n xeibe_geom::AxisEvidence,
    )>,
) {
    if let Some(stats) = &node.geometry {
        out.extend(stats.axis_evidence.iter());
    }
    for (name, child) in &node.children {
        if feature && name.is_gml_named("boundedBy") {
            continue;
        }
        collect_geometry(child, false, out);
    }
}

/// Result of [`scan`]. In memory; save what is worth keeping with [`Self::to_settings`].
pub struct ScanResult {
    observation: DatasetObservation,
    options: ReadOptions,
}

/// Summary of one feature type, like QGIS's sub-layer list.
#[derive(Debug, Clone)]
pub struct LayerInfo {
    pub name: QName,
    /// Features seen; a lower bound for a sampled scan.
    pub feature_count: u64,
    pub geometry_columns: Vec<String>,
    pub crs: Vec<String>,
    pub extent: Option<[f64; 4]>,
    /// A nested type (a CityGML wall, an IndoorGML room): the types of the
    /// objects its elements are in, with counts. Empty for top-level
    /// features.
    pub nested_in: Vec<(QName, u64)>,
}

impl ScanResult {
    pub fn observation(&self) -> &DatasetObservation {
        &self.observation
    }

    /// Sources skipped because they hold no feature collection or feature
    /// member, by name.
    pub fn skipped_sources(&self) -> &[String] {
        &self.observation.skipped_sources
    }

    /// Sources with CityGML appearances (`app:appearanceMember`), which are
    /// not read: `(name, count)`.
    pub fn appearance_members(&self) -> &[(String, u64)] {
        &self.observation.appearance_members
    }

    /// `false` for a sampled scan: the layer list may be incomplete.
    pub fn is_complete(&self) -> bool {
        !self.observation.sampled
    }

    /// The extent the collections declare in their `boundedBy`, as written,
    /// for all layers together. `None` if no collection has one.
    pub fn extent(&self) -> Option<[f64; 4]> {
        self.observation.extent
    }

    pub fn layers(&self) -> Vec<LayerInfo> {
        self.observation
            .layers
            .iter()
            .map(|(name, layer)| {
                let geometry_columns = infer_schema(
                    &self.observation,
                    name,
                    &self.options.inference,
                    self.sampled(),
                )
                .map(|schema| {
                    schema
                        .schema
                        .fields()
                        .iter()
                        .filter(|field| is_geometry(field) && !is_box(field))
                        .map(|field| field.name().clone())
                        .collect()
                })
                .unwrap_or_default();
                let mut srs: BTreeMap<String, u64> = BTreeMap::new();
                collect_srs(&layer.root, true, &mut srs);
                let mut crs: Vec<(String, u64)> = srs.into_iter().collect();
                crs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                LayerInfo {
                    name: name.clone(),
                    feature_count: layer.feature_count,
                    geometry_columns,
                    crs: crs.into_iter().map(|(name, _)| name).collect(),
                    extent: layer.extent,
                    nested_in: layer
                        .nested_in
                        .iter()
                        .map(|(name, count)| (name.clone(), *count))
                        .collect(),
                }
            })
            .collect()
    }

    /// Schema of one layer with the scan's options.
    pub fn schema(&self, layer: &str) -> crate::Result<LayerSchema> {
        self.schema_with(layer, &self.options.inference)
    }

    /// Schema of one layer with other options, without another pass.
    pub fn schema_with(
        &self,
        layer: &str,
        options: &InferenceOptions,
    ) -> crate::Result<LayerSchema> {
        let (name, _) = self.observation.layer(layer)?;
        let options = InferenceOptions {
            geometry: self.options.geometry.clone(),
            ..options.clone()
        };
        Ok(infer_schema(
            &self.observation,
            name,
            &options,
            self.sampled(),
        )?)
    }

    pub fn arrow_schema(&self, layer: &str) -> crate::Result<SchemaRef> {
        Ok(Arc::new(self.schema(layer)?.schema))
    }

    /// Reason and evidence for every field (`xeibe gml scan --explain`).
    pub fn explain(&self, layer: &str) -> crate::Result<String> {
        Ok(xeibe_schema::explain::explain(&self.schema(layer)?))
    }

    /// The axis decision of every geometry key (source, srsName, dialect) per
    /// layer, with the scan's options. `xeibe gml scan` prints their conflicts.
    pub fn axis_decisions(&self) -> Vec<(QName, AxisKey, xeibe_geom::AxisDecision)> {
        let options = &self.options.geometry.axis;
        let mut out = Vec::new();
        for (name, layer) in &self.observation.layers {
            for (key, evidence) in layer_evidence(&layer.root) {
                let context = axis_context(&self.observation, key.source.0);
                let decision = decide(&key, &evidence, &context, options);
                out.push((name.clone(), key, decision));
            }
        }
        out
    }

    /// Options used, the axis-order decision (one mode; per-srsName overrides only
    /// for keys decided differently) and one `column → type` map per layer.
    pub fn to_settings(&self) -> crate::Result<Settings> {
        let mut settings = Settings::new(self.options.clone());
        settings.options.geometry.axis = plain_axis(&self.observation, &self.options.geometry.axis);
        for name in self.observation.layers.keys() {
            let schema = infer_schema(
                &self.observation,
                name,
                &self.options.inference,
                self.sampled(),
            )?;
            settings.set_schema(&display_name(&self.observation, name), &schema.schema)?;
        }
        Ok(settings)
    }

    /// The conservative rules, for a sampled scan.
    fn sampled(&self) -> Option<&SampleOptions> {
        self.observation.sampled.then_some(&self.options.sample)
    }
}

fn is_box(field: &Field) -> bool {
    field
        .metadata()
        .get("ARROW:extension:name")
        .is_some_and(|name| name == "geoarrow.box")
}

/// srsNames of the geometry properties below a feature, with counts.
fn collect_srs(node: &ElementNode, feature: bool, out: &mut BTreeMap<String, u64>) {
    if let Some(stats) = &node.geometry {
        for (srs, count) in &stats.srs {
            *out.entry(srs.clone()).or_default() += count;
        }
    }
    for (name, child) in &node.children {
        if feature && name.is_gml_named("boundedBy") {
            continue;
        }
        collect_srs(child, false, out);
    }
}
