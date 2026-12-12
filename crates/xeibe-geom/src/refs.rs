//! Geometry given by reference to another geometry of the same feature
//! (`docs/geometry.md`, "Geometry by reference").
//!
//! A CityGML solid is usually a shell of `surfaceMember xlink:href="#…"`
//! pointing at polygons written inline elsewhere in the building (under
//! `boundedBy`'s wall and roof surfaces). Such a reference is followed when it
//! names a `gml:id` inside the same feature: the target is parsed in place
//! with a second reader over the same buffer, so orientation, the axis
//! decision, linearization and reprojection apply to it as to inline
//! geometry. References to anything outside the feature are not followed.
//!
//! The index of the feature's ids is built on the first reference followed,
//! by one pass over the feature's bytes; features without references never
//! build it.

use std::cell::OnceCell;
use std::collections::HashMap;

use xeibe_core::reader::{GmlReader, XmlEvent};
use xeibe_core::{NamespaceContext, ns};

/// Bound on references followed inside one another (a reference to a
/// geometry that holds a reference, …).
pub const MAX_REFERENCE_DEPTH: usize = 8;

/// The ids of one feature, for following references inside it.
#[derive(Debug, Default)]
pub struct FeatureRefs {
    /// Where the feature's start tag begins in the reader's origin buffer
    /// ([`GmlReader::origin_position`]).
    start: usize,
    /// The namespace bindings in scope at the feature, if they aren't the
    /// reader's [`GmlReader::context`].
    namespaces: Option<NamespaceContext>,
    index: OnceCell<Index>,
}

#[derive(Debug, Default)]
struct Index {
    /// `gml:id` → (position of the element's start tag in the reader's
    /// origin buffer, index of the
    /// namespace bindings in scope there in `contexts`).
    ids: HashMap<Box<str>, (usize, usize)>,
    contexts: Vec<NamespaceContext>,
}

impl FeatureRefs {
    /// The feature whose start tag `reader` has just returned.
    pub fn new(reader: &GmlReader<'_>) -> Self {
        FeatureRefs {
            start: reader.origin_position(reader.last_start_position()),
            namespaces: reader.namespaces_in_scope(),
            index: OnceCell::new(),
        }
    }

    /// The element of the feature an `xlink:href` names: its id, and a
    /// reader that has just returned the element's start tag. `None` if the
    /// href names nothing inside the feature.
    ///
    /// An href is `#id`, or a bare `id` that is one of the feature's ids.
    /// Anything else (another document, a URN, an id in another feature) is
    /// not followed.
    pub(crate) fn open<'a>(
        &self,
        reader: &GmlReader<'a>,
        href: &str,
    ) -> crate::Result<Option<(String, GmlReader<'a>)>> {
        let href = href.trim();
        let id = href.strip_prefix('#').unwrap_or(href);
        if id.is_empty() {
            return Ok(None);
        }
        let index = self.index.get_or_init(|| {
            let namespaces = self.namespaces.as_ref().unwrap_or(reader.context());
            Index::build(reader, self.start, namespaces)
        });
        let Some(&(position, context)) = index.ids.get(id) else {
            return Ok(None);
        };
        let mut target = reader.reader_at(position, &index.contexts[context]);
        match target.next_event()? {
            XmlEvent::Start { .. } => Ok(Some((id.to_string(), target))),
            _ => Ok(None),
        }
    }
}

impl FeatureRefs {
    /// The geometry a geometry *property* given only by an `xlink:href`
    /// stands for (CityGML 3.0's `lod0MultiSurface xlink:href="#…"`): a
    /// reader that has just returned the geometry element's start tag, as
    /// [`crate::GeometryParser::parse_in_feature`] and
    /// [`crate::sniff::sniff_geometry_in_feature`] take it. The href may
    /// name the geometry, or a property with a `gml:id`, whose geometry (or
    /// whose own href, followed in turn) is taken. `None` when it leads to
    /// no geometry of the feature: another feature, another document,
    /// something that isn't geometry, a cycle.
    pub fn open_geometry<'a>(
        &self,
        reader: &GmlReader<'a>,
        href: &str,
    ) -> crate::Result<Option<GmlReader<'a>>> {
        let mut href = href.to_string();
        let mut followed: Vec<String> = Vec::new();
        while followed.len() < MAX_REFERENCE_DEPTH {
            let Some((id, mut target)) = self.open(reader, &href)? else {
                return Ok(None);
            };
            if followed.contains(&id) {
                return Ok(None);
            }
            followed.push(id);
            let Some((name, attrs)) = target.current_start() else {
                return Ok(None);
            };
            if is_geometry(&name) {
                return Ok(Some(target));
            }
            let own_href = attrs
                .iter_raw()
                .find(|(namespace, local, _)| *namespace == Some(ns::XLINK) && *local == "href")
                .map(|(_, _, value)| value.to_string());
            drop(attrs);
            // A property: the geometry inside it, else where its link leads.
            loop {
                match target.next_event()? {
                    XmlEvent::Start { name, .. } => {
                        return Ok(is_geometry(&name).then_some(target));
                    }
                    XmlEvent::Text(_) => {}
                    XmlEvent::End { .. } | XmlEvent::Eof => break,
                }
            }
            match own_href {
                Some(next) => href = next,
                None => return Ok(None),
            }
        }
        Ok(None)
    }
}

/// A geometry element: one we read, or one that is a geometry error when
/// read (`Tin` of control points, splines, grids, GML 3.3's TINs).
fn is_geometry(name: &xeibe_core::QName) -> bool {
    if name.is_gml_33() {
        return crate::parse::is_gml_33_geometry(name);
    }
    name.is_gml()
        && (crate::parse::geom_kind(name) != crate::GeomKind::Unsupported
            || crate::parse::UNSUPPORTED.contains(&&*name.local))
}

impl Index {
    /// Every `gml:id` from the feature's start tag to its end tag. Malformed
    /// XML ends the index where it is; the reader of the feature reports it.
    fn build(reader: &GmlReader<'_>, start: usize, namespaces: &NamespaceContext) -> Index {
        let mut index = Index {
            ids: HashMap::new(),
            contexts: vec![namespaces.clone()],
        };
        let mut feature = reader.reader_at(start, namespaces);
        // The bindings in scope in each open element's content.
        let mut open: Vec<usize> = Vec::new();
        loop {
            let (id, declarations) = match feature.next_event() {
                Ok(XmlEvent::Start { attrs, .. }) => {
                    let id = attrs
                        .iter_raw()
                        .find(|(namespace, local, _)| {
                            *local == "id" && matches!(*namespace, Some(ns::GML | ns::GML_32))
                        })
                        .map(|(_, _, value)| Box::<str>::from(value.trim()));
                    let declarations: Vec<(Option<String>, String)> = attrs
                        .namespace_declarations()
                        .map(|(prefix, uri)| (prefix.map(str::to_string), uri.to_string()))
                        .collect();
                    (id, declarations)
                }
                Ok(XmlEvent::End { .. }) => {
                    open.pop();
                    if open.is_empty() {
                        break;
                    }
                    continue;
                }
                Ok(XmlEvent::Text(_)) => continue,
                Ok(XmlEvent::Eof) | Err(_) => break,
            };
            let outer = open.last().copied().unwrap_or(0);
            if let Some(id) = id {
                // The element's own declarations are read with its start tag.
                let position = feature.origin_position(feature.last_start_position());
                index.ids.entry(id).or_insert((position, outer));
            }
            let mut inner = outer;
            if !declarations.is_empty() {
                let mut context = index.contexts[outer].clone();
                for (prefix, uri) in &declarations {
                    context.declare(prefix.as_deref(), uri);
                }
                index.contexts.push(context);
                inner = index.contexts.len() - 1;
            }
            open.push(inner);
        }
        index
    }
}
