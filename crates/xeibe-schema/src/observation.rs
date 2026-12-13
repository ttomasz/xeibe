use std::collections::BTreeSet;
use std::sync::Arc;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use xeibe_core::{GmlVersion, QName};

use crate::geometry_stats::union_bbox;
use crate::{ElementNode, Merge};

/// Everything a scan observed. Kept in memory only; the settings file stores
/// schemas, not trees.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DatasetObservation {
    pub gml_versions: BTreeSet<GmlVersion>,
    pub layers: IndexMap<QName, LayerObservation>,
    /// The scan stopped before the end of the input (sampled scan).
    pub sampled: bool,
    /// Per-source context for axis decisions (FME, producer, WFS request),
    /// indexed by `SourceId` when the observation comes from one
    /// [`crate::Scanner::run`].
    pub source_context: Vec<SourceContext>,
    /// Namespace URI → the prefix it was first declared with, for readable
    /// `gml:path` metadata. Bounded; URIs without an entry get `ns1`, `ns2`, ….
    pub prefixes: IndexMap<Arc<str>, String>,
    /// Union of the collections' `boundedBy` envelopes (as written): the
    /// extent the producer declares for the whole dataset, all layers.
    #[serde(default)]
    pub extent: Option<[f64; 4]>,
    /// Sources in which the splitter found no feature collection or feature
    /// member (ISO metadata next to the GML in a zip, say), by name. They
    /// keep their index in `source_context`.
    #[serde(default)]
    pub skipped_sources: Vec<String>,
    /// Sources with CityGML appearances of the city model
    /// (`app:appearanceMember`: textures and materials), which are not read:
    /// `(name, count)`. A sampled scan counts those before its last feature.
    #[serde(default)]
    pub appearance_members: Vec<(String, u64)>,
    /// [`DatasetObservation::add_nested_layers`] has run.
    #[serde(default)]
    pub nested_layers: bool,
}

/// Bound on [`DatasetObservation::prefixes`].
pub(crate) const MAX_PREFIXES: usize = 256;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SourceContext {
    pub fme_produced: bool,
    pub producer: Option<String>,
    pub wfs_version: Option<String>,
    pub requested_srs: Option<String>,
    pub requested_bbox: Option<[f64; 4]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerObservation {
    pub feature_count: u64,
    /// The feature element itself.
    pub root: ElementNode,
    /// Union of geometry bboxes (as written), for layer listings. Built from
    /// the first position of each geometry, which is what the scan reads.
    pub extent: Option<[f64; 4]>,
    /// A nested type's layer (a CityGML wall, an IndoorGML room): the types
    /// of the objects its elements are in (the nearest one), with counts.
    /// Empty for top-level features.
    #[serde(default)]
    pub nested_in: IndexMap<QName, u64>,
}

impl DatasetObservation {
    /// A layer by local name (`AD_PunktAdresowy`), prefixed name
    /// (`prgad:AD_PunktAdresowy`) or Clark notation (`{uri}AD_PunktAdresowy`).
    ///
    /// A prefixed name is resolved with the prefixes the scan saw; if the
    /// prefix is unknown, the local name decides. A local name shared by
    /// layers in different namespaces is ambiguous.
    pub fn layer(&self, name: &str) -> crate::Result<(&QName, &LayerObservation)> {
        if name.starts_with('{') {
            return self
                .layers
                .iter()
                .find(|(qname, _)| qname.to_clark() == name)
                .ok_or_else(|| crate::Error::UnknownLayer(name.to_string()));
        }
        let (prefix, local) = match name.split_once(':') {
            Some((prefix, local)) => (Some(prefix), local),
            None => (None, name),
        };
        let uri = prefix.and_then(|prefix| {
            self.prefixes
                .iter()
                .find(|(_, p)| p.as_str() == prefix)
                .map(|(uri, _)| uri.clone())
        });
        let mut matches = self.layers.iter().filter(|(qname, _)| {
            &*qname.local == local
                && uri
                    .as_ref()
                    .is_none_or(|uri| qname.ns.as_ref() == Some(uri))
        });
        let first = matches
            .next()
            .ok_or_else(|| crate::Error::UnknownLayer(name.to_string()))?;
        if let Some(other) = matches.next() {
            return Err(crate::Error::UnknownLayer(format!(
                "{name} is ambiguous: {} and {}",
                first.0, other.0
            )));
        }
        Ok(first)
    }

    /// Add a layer for each nested type (a CityGML wall, window or
    /// building part, an IndoorGML room or node;
    /// [`xeibe_core::nested::is_nested_type`]) found inside
    /// the features, made of the subtrees of its elements, wherever they are
    /// (`docs/schema-inference.md`, "CityGML nested features"). A nested
    /// type that is also a top-level feature adds to that layer. Runs once,
    /// on a whole scan's observation: what it adds must not be merged again.
    pub fn add_nested_layers(&mut self) {
        if std::mem::replace(&mut self.nested_layers, true) {
            return;
        }
        let mut found: IndexMap<QName, LayerObservation> = IndexMap::new();
        for (feature_type, layer) in &self.layers {
            collect_nested(&layer.root, feature_type, &mut found);
        }
        for (name, mut nested) in found {
            nested.root.parents_with = nested.root.instances;
            match self.layers.get_mut(&name) {
                Some(existing) => existing.merge(nested),
                None => {
                    self.layers.insert(name, nested);
                }
            }
        }
    }

    /// Remember the prefix of a namespace URI, if it has none yet.
    pub(crate) fn note_prefix(&mut self, uri: &str, prefix: &str) {
        if self.prefixes.len() < MAX_PREFIXES && !self.prefixes.contains_key(uri) {
            self.prefixes.insert(Arc::from(uri), prefix.to_string());
        }
    }
}

impl Merge for DatasetObservation {
    fn merge(&mut self, other: Self) {
        self.gml_versions.extend(other.gml_versions);
        let mut reorder = false;
        for (name, layer) in other.layers {
            match self.layers.get_mut(&name) {
                Some(existing) => existing.merge(layer),
                None => {
                    self.layers.insert(name, layer);
                    reorder = true;
                }
            }
        }
        if reorder {
            // Layers in order of their first feature, whatever the merge order.
            self.layers.sort_by_cached_key(|_, layer| {
                layer.root.first_seen.map_or((1, 0, 0), |(s, o)| (0, s, o))
            });
        }
        self.sampled |= other.sampled;
        self.source_context.extend(other.source_context);
        self.extent = union_bbox(self.extent, other.extent);
        self.skipped_sources.extend(other.skipped_sources);
        self.appearance_members.extend(other.appearance_members);
        for (uri, prefix) in other.prefixes {
            self.note_prefix(&uri, &prefix);
        }
    }
}

impl Merge for LayerObservation {
    fn merge(&mut self, other: Self) {
        self.feature_count += other.feature_count;
        self.root.merge(other.root);
        self.extent = union_bbox(self.extent, other.extent);
        for (parent, count) in other.nested_in {
            *self.nested_in.entry(parent).or_default() += count;
        }
    }
}

/// The nested types below `node`, which is in an object of type
/// `parent`, into `found`.
fn collect_nested(
    node: &ElementNode,
    parent: &QName,
    found: &mut IndexMap<QName, LayerObservation>,
) {
    for (name, child) in &node.children {
        if !xeibe_core::nested::is_nested_type(name) {
            collect_nested(child, parent, found);
            continue;
        }
        let layer = found
            .entry(name.clone())
            .or_insert_with(|| LayerObservation {
                feature_count: 0,
                root: ElementNode::new(&name.local, None),
                extent: None,
                nested_in: IndexMap::new(),
            });
        layer.feature_count += child.instances;
        *layer.nested_in.entry(parent.clone()).or_default() += child.instances;
        layer.root.merge(child.clone());
        layer.extent = union_bbox(layer.extent, geometry_extent(child));
        collect_nested(child, name, found);
    }
}

/// The extent of the geometries below `node`: the first positions the scan
/// read, as for a layer's extent.
fn geometry_extent(node: &ElementNode) -> Option<[f64; 4]> {
    let own = node.geometry.as_ref().and_then(|stats| {
        stats
            .axis_evidence
            .values()
            .map(|evidence| evidence.sampled_bbox)
            .reduce(union_bbox)
            .flatten()
    });
    node.children
        .values()
        .map(geometry_extent)
        .fold(own, union_bbox)
}
