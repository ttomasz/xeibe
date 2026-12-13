//! CityGML implicit geometry placed during the read (`docs/geometry.md`,
//! "Implicit geometry").
//!
//! A tree's `ImplicitGeometry` holds a template in local coordinates, a
//! `transformationMatrix` and a `referencePoint`; the template is written
//! inline in one feature and named by `xlink:href` in the others. A template
//! inside the feature is read where it is ([`xeibe_geom::FeatureRefs`]).
//! Any other is looked up in its source's template table: one pass over the
//! whole source, made the first time a feature of the source needs it,
//! copies the XML of every inline template by its `gml:id`. Each is parsed
//! the first time a feature needs it, by that feature's worker, and its XML
//! is then let go: workers parse templates side by side. The pass opens
//! the source a second time, so whichever worker reads a feature, and
//! whether the template comes before it in the file or after, the answer is
//! the same. A source that can't be opened twice (stdin) has no table: its
//! features that refer to templates outside themselves get no placed
//! geometry, with a warning.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use xeibe_core::reader::{GmlReader, XmlEvent};
use xeibe_core::{FeatureSplitter, NamespaceContext, Source, SourceId, SplitterOptions, ns};
use xeibe_geom::model::{Coords, Point};
use xeibe_geom::{Geometry, ParseContext};

use crate::geometry_column::visit_coords;
use crate::pipeline::lock;

/// A source's templates by `gml:id`.
type Table = HashMap<Box<str>, Arc<Template>>;

/// One template of a source.
#[derive(Debug)]
pub(crate) struct Template {
    /// As written, until it is parsed: the geometry element, the namespace
    /// bindings in scope at it and the srsDimension it inherits.
    written: Mutex<Option<(String, NamespaceContext, Option<u8>)>>,
    /// Parsed, or why it couldn't be.
    parsed: OnceLock<Result<Geometry, String>>,
}

impl Template {
    /// The template parsed with `parse` the first time.
    pub(crate) fn geometry(&self, parse: &ParseTemplate<'_>) -> &Result<Geometry, String> {
        self.parsed.get_or_init(|| {
            let Some((xml, namespaces, srs_dimension)) = lock(&self.written).take() else {
                return Err("parsed before, and failed".into());
            };
            let mut reader = GmlReader::new(xml.as_bytes(), &namespaces, 0);
            match reader.next_event() {
                Ok(XmlEvent::Start { .. }) => {}
                _ => return Err("not an element".into()),
            }
            parse(&mut reader, &template_context(srs_dimension))
        })
    }
}

/// How a template is parsed: from a reader that has just returned its start
/// tag, in `context`.
pub(crate) type ParseTemplate<'a> =
    dyn Fn(&mut GmlReader<'_>, &ParseContext) -> Result<Geometry, String> + 'a;

/// The sources of a read, for their template tables.
///
/// Sources are recorded as the read opens them. Once the read's schema is
/// known, [`Templates::enable`] says whether any column places implicit
/// geometry; if none does, the sources are let go at once, so that a source
/// held in memory (a WFS page) isn't kept for nothing.
#[derive(Debug)]
pub struct Templates {
    /// How the pass over a source finds its features: the read's member
    /// rules, every layer.
    splitter: SplitterOptions,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    enabled: Option<bool>,
    sources: HashMap<SourceId, Arc<SourceTemplates>>,
}

#[derive(Debug)]
struct SourceTemplates {
    source: Source,
    /// The templates by `gml:id`, or why the source has no table.
    table: OnceLock<Result<Table, String>>,
}

impl Templates {
    pub fn new(mut splitter: SplitterOptions) -> Self {
        splitter.layers = None;
        Templates {
            splitter,
            state: Mutex::new(State::default()),
        }
    }

    /// The read opens source `id`.
    pub(crate) fn register(&self, id: SourceId, source: &Source) {
        let mut state = lock(&self.state);
        if state.enabled != Some(false) {
            state.sources.insert(
                id,
                Arc::new(SourceTemplates {
                    source: source.clone(),
                    table: OnceLock::new(),
                }),
            );
        }
    }

    /// Whether the read places implicit geometry, and so needs the sources.
    pub(crate) fn enable(&self, enabled: bool) {
        let mut state = lock(&self.state);
        state.enabled = Some(enabled);
        if !enabled {
            state.sources.clear();
        }
    }

    fn source(&self, source: SourceId) -> Option<Arc<SourceTemplates>> {
        lock(&self.state).sources.get(&source).cloned()
    }

    /// The template with `gml:id` `id` in source `source`, the source's
    /// table made first if it hasn't been. `Ok(None)`: the source has none;
    /// `Err`: its table can't be made (the source can't be opened a second
    /// time, or a pass over it failed).
    pub(crate) fn find(&self, source: SourceId, id: &str) -> Result<Option<Arc<Template>>, String> {
        let Some(templates) = self.source(source) else {
            return Err("the read keeps no template table for the source".into());
        };
        let table = templates
            .table
            .get_or_init(|| collect(&templates.source, &self.splitter));
        match table {
            Ok(table) => Ok(table.get(id).cloned()),
            Err(message) => Err(message.clone()),
        }
    }

    /// The template with `gml:id` `id` in source `source`, if the source's
    /// table has been made already: an inline template needn't be parsed
    /// again.
    pub(crate) fn made(&self, source: SourceId, id: &str) -> Option<Arc<Template>> {
        let templates = self.source(source)?;
        match templates.table.get()? {
            Ok(table) => table.get(id).cloned(),
            Err(_) => None,
        }
    }
}

/// Every inline template of `source`, as written: one pass over it.
fn collect(source: &Source, options: &SplitterOptions) -> Result<Table, String> {
    let failed = |error: &dyn std::fmt::Display| {
        format!(
            "templates given by reference could not be looked up in {}: {error}",
            source.name()
        )
    };
    let reader = source.open().map_err(|error| failed(&error))?;
    let mut table = HashMap::new();
    for chunk in FeatureSplitter::new(reader, SourceId(0), options.clone()) {
        let chunk = chunk.map_err(|error| failed(&error))?;
        // `relativeGMLGeometry` (1.0, 2.0) and `relativeGeometry` (3.0).
        if memchr::memmem::find(&chunk.bytes, b"relativeG").is_none() {
            continue;
        }
        // A template in local coordinates inherits only the srsDimension.
        let srs_dimension = match chunk.collection_bounded_by.as_deref() {
            Some(raw) => {
                xeibe_geom::parse::collection_bounded_by(raw)
                    .map_err(|error| failed(&error))?
                    .1
                    .srs_dimension
            }
            None => None,
        };
        let mut reader = GmlReader::for_chunk(&chunk);
        // Inside a template property without a link: its geometry is next.
        let mut inline = false;
        loop {
            match reader.next_event().map_err(|error| failed(&error))? {
                XmlEvent::Start { name, attrs } => {
                    if xeibe_geom::parse::is_implicit_template(&name) && name.ns.is_some() {
                        inline = attrs.get(&xlink_href()).is_none();
                        continue;
                    }
                    if !std::mem::take(&mut inline) {
                        continue;
                    }
                    let id = gml_id(&attrs);
                    drop(attrs);
                    let namespaces = reader
                        .namespaces_in_scope()
                        .unwrap_or_else(|| reader.context().clone());
                    let start = reader.last_start_position();
                    reader.skip_element().map_err(|error| failed(&error))?;
                    if let Some(id) = id.filter(|id| !table.contains_key(id.as_str())) {
                        let written = (reader.raw_since(start), namespaces, srs_dimension);
                        let template = Template {
                            written: Mutex::new(Some(written)),
                            parsed: OnceLock::new(),
                        };
                        table.insert(Box::from(id), Arc::new(template));
                    }
                }
                XmlEvent::Text(_) => {}
                XmlEvent::End { .. } => inline = false,
                XmlEvent::Eof => break,
            }
        }
    }
    Ok(table)
}

/// How an implicit geometry's template is read: in local coordinates, with
/// no srsName inherited and nothing swapped.
pub(crate) fn template_context(srs_dimension: Option<u8>) -> ParseContext {
    ParseContext {
        srs_name: None,
        srs_dimension,
        axis: Some(xeibe_geom::AxisDecision {
            swap: false,
            reason: "an implicit geometry's template, in local coordinates".into(),
            conflicts: Vec::new(),
        }),
    }
}

/// An element's `gml:id` (GML 3.1 or 3.2), trimmed; `None` if empty.
pub(crate) fn gml_id(attrs: &xeibe_core::reader::Attributes<'_>) -> Option<String> {
    attrs
        .iter_raw()
        .find_map(|(namespace, local, value)| {
            (local == "id" && matches!(namespace, Some(ns::GML | ns::GML_32)))
                .then(|| value.trim().to_string())
        })
        .filter(|id| !id.is_empty())
}

fn xlink_href() -> xeibe_core::QName {
    xeibe_core::QName::new(Some(ns::XLINK), "href")
}

/// A `transformationMatrix`: 16 numbers, a 4×4 matrix row by row.
pub(crate) fn parse_matrix(text: &str) -> Result<[f64; 16], String> {
    let numbers: Vec<f64> = text
        .split_ascii_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| format!("transformationMatrix {:?} is not 16 numbers", text.trim()))?;
    numbers.try_into().map_err(|numbers: Vec<f64>| {
        format!(
            "transformationMatrix has {} numbers, not 16 (a 4×4 matrix row by row)",
            numbers.len()
        )
    })
}

/// Place a template: each position p becomes M·(p, 1) + `origin` (12-019
/// §8.3), with z = 0 for a template without heights. M's x and y are
/// those of the reference point as written; `swapped` says the reference
/// point (`origin`) was read with its first two axes swapped, so they are
/// swapped in M·p too. The result has the template's dimension.
pub(crate) fn place(
    geometry: &mut Geometry,
    matrix: &[f64; 16],
    swapped: bool,
    origin: Option<&[f64]>,
) {
    let origin = [0, 1, 2].map(|i| origin.and_then(|o| o.get(i)).copied().unwrap_or(0.0));
    let m = matrix;
    let transform = |position: &mut [f64]| {
        let (x, y) = (position[0], position[1]);
        let z = position
            .get(2)
            .copied()
            .filter(|z| !z.is_nan())
            .unwrap_or(0.0);
        let mut placed = [
            m[0] * x + m[1] * y + m[2] * z + m[3],
            m[4] * x + m[5] * y + m[6] * z + m[7],
            m[8] * x + m[9] * y + m[10] * z + m[11],
        ];
        if swapped {
            placed.swap(0, 1);
        }
        for (i, value) in position.iter_mut().enumerate().take(3) {
            *value = placed[i] + origin[i];
        }
    };
    visit_coords(
        geometry,
        &mut |coords: &mut Coords| {
            let size = coords.size();
            coords.values.chunks_exact_mut(size).for_each(transform);
        },
        &mut |point: &mut Point| {
            if let Some(coord) = point.coord.as_mut().filter(|coord| coord.len() >= 2) {
                transform(coord);
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_matrix_is_16_numbers() {
        assert!(parse_matrix("1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1").is_ok());
        assert!(parse_matrix("1 0 0").unwrap_err().contains("3 numbers"));
        assert!(
            parse_matrix("1 0 x")
                .unwrap_err()
                .contains("not 16 numbers")
        );
    }

    #[test]
    fn placing_scales_rotates_and_moves() {
        // A quarter turn and a scale of 2, then the reference point.
        let matrix = [
            0.0, -2.0, 0.0, 0.0, //
            2.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 2.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ];
        let mut point = Geometry::Point(Point {
            coord: Some(vec![1.0, 0.0, 1.0]),
        });
        place(&mut point, &matrix, false, Some(&[100.0, 200.0, 10.0]));
        assert_eq!(
            point,
            Geometry::Point(Point {
                coord: Some(vec![100.0, 202.0, 12.0])
            })
        );
        // Read swapped, the reference point is (200, 100): M·p is swapped too.
        let mut point = Geometry::Point(Point {
            coord: Some(vec![1.0, 0.0, 1.0]),
        });
        place(&mut point, &matrix, true, Some(&[200.0, 100.0, 10.0]));
        assert_eq!(
            point,
            Geometry::Point(Point {
                coord: Some(vec![202.0, 100.0, 12.0])
            })
        );
    }
}
