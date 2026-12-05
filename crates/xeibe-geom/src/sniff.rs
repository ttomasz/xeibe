//! Lightweight geometry scan used by scans and read samples: element kinds, curve
//! presence, srsName/srsDimension/axisLabels, dialect, and the first position
//! (for the axis-order range check). Does not build geometries.

use xeibe_core::reader::{GmlReader, XmlEvent};
use xeibe_core::{Dialect, QName};

use crate::dialect::DialectTracker;
use crate::epsg::CrsTable;
use crate::model::GeomKind;
use crate::parse::assemble::{DimensionInputs, crs_dimension, effective_dimension};
use crate::parse::coords::{CoordinatesFormat, parse_coordinates, parse_number};
use crate::parse::{
    ARC_SEGMENTS, Attrs, UNSUPPORTED, compact_curve, current_element, geom_kind, is_unsupported_33,
};
use crate::refs::{FeatureRefs, MAX_REFERENCE_DEPTH};

#[derive(Debug, Clone, Default)]
pub struct GeometrySniff {
    /// Kind of the outermost geometry element.
    pub kinds: Vec<GeomKind>,
    pub has_curves: bool,
    pub has_unsupported: bool,
    /// The geometry's srsName, else the inherited one, else the first one inside.
    pub srs_name: Option<String>,
    /// The geometry's `srsDimension`, else the first one inside.
    pub srs_dimension: Option<u8>,
    pub axis_labels: Option<String>,
    pub dialect: Option<Dialect>,
    /// First position, as written (no axis decision applied).
    pub first_position: Option<Vec<f64>>,
    pub by_reference: bool,
    /// The outermost geometry element has a `gml:id` (GML 3), or GML 2's
    /// `gid`.
    pub gml_id: bool,
    pub gid: bool,
    /// No position at all.
    pub empty: bool,
    /// An element in a GML 3.3 namespace (a compact encoding, TIN, …).
    pub gml_33: bool,
}

/// Called right after the reader returned a geometry's start element (as for
/// [`crate::GeometryParser::parse`]); consumes the element.
///
/// Only the first position's text is parsed; the rest of the coordinates are
/// skipped over as text.
pub fn sniff_geometry(
    reader: &mut GmlReader<'_>,
    inherited_srs: Option<&str>,
) -> crate::Result<GeometrySniff> {
    sniff_geometry_in(reader, inherited_srs, None)
}

/// [`sniff_geometry`] with an inherited `srsDimension` as well (a
/// `boundedBy`'s), which splits the first position like the geometry's own
/// would.
pub fn sniff_geometry_in(
    reader: &mut GmlReader<'_>,
    inherited_srs: Option<&str>,
    inherited_dimension: Option<u8>,
) -> crate::Result<GeometrySniff> {
    sniff_geometry_in_feature(reader, inherited_srs, inherited_dimension, None)
}

/// [`sniff_geometry_in`] of a geometry of the feature `refs` indexes: a
/// member given only by an `xlink:href` to a geometry of the same feature is
/// sniffed there, as [`crate::GeometryParser::parse_in_feature`] reads it.
/// Only references that can't be followed count as
/// [`GeometrySniff::by_reference`].
pub fn sniff_geometry_in_feature(
    reader: &mut GmlReader<'_>,
    inherited_srs: Option<&str>,
    inherited_dimension: Option<u8>,
    refs: Option<&FeatureRefs>,
) -> crate::Result<GeometrySniff> {
    let root = current_element(reader)?;
    let table = CrsTable::builtin();
    let kind = geom_kind(&root.name);
    let mut walk = Walk {
        sniff: GeometrySniff {
            kinds: vec![kind],
            has_unsupported: kind == GeomKind::Unsupported,
            has_curves: compact_curve(&root.name).is_some(),
            gml_33: root.name.is_gml_33(),
            gml_id: root.attrs.gml_id,
            gid: root.attrs.gid,
            ..GeometrySniff::default()
        },
        dialect: DialectTracker::default(),
        first_srs: None,
        table,
        refs,
        following: Vec::new(),
    };
    walk.dialect.observe(&root.name);
    let inherited = (
        inherited_dimension,
        inherited_srs.and_then(|s| crs_dimension(s, &walk.table)),
    );
    let scope = walk.observe(&root.attrs, inherited);
    // The geometry element itself given by reference is not followed (nor
    // read: see `Parser::geometry`).
    let root_href = root.attrs.href.is_some();
    let empty_root = walk.content(reader, scope)?;
    walk.sniff.by_reference |= root_href && empty_root;

    let mut sniff = walk.sniff;
    sniff.srs_name = root
        .attrs
        .srs_name
        .or_else(|| inherited_srs.map(str::to_string))
        .or(walk.first_srs);
    sniff.dialect = Some(walk.dialect.result());
    sniff.empty = sniff.first_position.is_none();
    Ok(sniff)
}

/// (srsDimension, CRS dimension) in scope.
type SniffScope = (Option<u8>, Option<u8>);

/// State of one sniff.
struct Walk<'r> {
    sniff: GeometrySniff,
    dialect: DialectTracker,
    first_srs: Option<String>,
    table: CrsTable,
    refs: Option<&'r FeatureRefs>,
    /// The ids of the references being followed.
    following: Vec<String>,
}

impl Walk<'_> {
    /// The content of the element whose start the reader returned last, up
    /// to its end tag. Returns whether it had no child element.
    ///
    /// An element with an `xlink:href` and no child element is followed into
    /// the feature when it can be, else it is a geometry by reference.
    fn content(&mut self, reader: &mut GmlReader<'_>, scope: SniffScope) -> crate::Result<bool> {
        // Per open element (this one first): its scope, and its href while
        // it has had no child element.
        let mut open: Vec<(SniffScope, Option<String>)> = vec![(scope, None)];
        let mut empty_root = true;
        while let Some(&(parent, _)) = open.last() {
            let (name, attrs) = match reader.next_event()? {
                XmlEvent::Start { name, attrs } => (name, Attrs::read(&attrs)),
                XmlEvent::End { .. } => {
                    let (scope, href) = open.pop().expect("an open element");
                    if let Some(href) = href {
                        self.reference(reader, &href, scope)?;
                    }
                    continue;
                }
                XmlEvent::Text(_) => continue,
                XmlEvent::Eof => {
                    return Err(crate::Error::Core(xeibe_core::Error::Xml {
                        location: reader.location(),
                        message: "unexpected end of input inside a geometry".into(),
                    }));
                }
            };
            if open.len() == 1 {
                empty_root = false;
            }
            // The parent has content: its href (if any) is not a reference.
            if let Some(last) = open.last_mut() {
                last.1 = None;
            }
            if let Some(scope) = self.start(reader, &name, &attrs, parent)? {
                open.push((scope, attrs.href));
            }
        }
        Ok(empty_root)
    }

    /// A start element inside the geometry: record it. Returns the scope of
    /// its content, or `None` if it was read to its end tag already (the
    /// first position's carrier).
    fn start(
        &mut self,
        reader: &mut GmlReader<'_>,
        name: &QName,
        attrs: &Attrs,
        parent: SniffScope,
    ) -> crate::Result<Option<SniffScope>> {
        self.dialect.observe(name);
        let scope = self.observe(attrs, parent);
        if name.is_gml_33() {
            self.sniff.gml_33 = true;
            self.sniff.has_curves |= compact_curve(name).is_some();
            self.sniff.has_unsupported |= is_unsupported_33(name);
        } else if name.is_gml() {
            let local = &*name.local;
            if ARC_SEGMENTS.contains(&local) {
                self.sniff.has_curves = true;
            } else if UNSUPPORTED.contains(&local) {
                self.sniff.has_unsupported = true;
            }
            if self.sniff.first_position.is_none() && is_carrier(name) {
                // The carrier's text (or, for `coord`, its children) ends here.
                self.sniff.first_position = first_position(reader, name, attrs, scope)?;
                return Ok(None);
            }
        }
        Ok(Some(scope))
    }

    /// An element given only by an `xlink:href`, whose content had `scope`:
    /// sniff the geometry it names in the feature, if it can be followed.
    fn reference(
        &mut self,
        reader: &GmlReader<'_>,
        href: &str,
        scope: SniffScope,
    ) -> crate::Result<()> {
        let target = match self.refs {
            Some(refs) => refs.open(reader, href)?,
            None => None,
        };
        let Some((id, mut target)) = target else {
            self.sniff.by_reference = true;
            return Ok(());
        };
        if self.following.contains(&id) || self.following.len() >= MAX_REFERENCE_DEPTH {
            // The reader rejects it; nothing to sniff.
            return Ok(());
        }
        let elem = current_element(&target)?;
        self.following.push(id);
        let result = match self.start(&mut target, &elem.name, &elem.attrs, scope) {
            Ok(Some(scope)) => self.content(&mut target, scope).map(drop),
            Ok(None) => Ok(()),
            Err(error) => Err(error),
        };
        self.following.pop();
        result
    }

    /// Record an element's attributes; returns the scope of its content.
    fn observe(&mut self, attrs: &Attrs, parent: SniffScope) -> SniffScope {
        let (mut srs_dimension, mut crs) = parent;
        if let Some(srs) = &attrs.srs_name {
            crs = crs_dimension(srs, &self.table);
            if self.first_srs.is_none() {
                self.first_srs = Some(srs.clone());
            }
        }
        if let Some(dimension) = attrs.srs_dimension {
            srs_dimension = Some(dimension);
            self.sniff.srs_dimension.get_or_insert(dimension);
        }
        if self.sniff.axis_labels.is_none() {
            self.sniff.axis_labels.clone_from(&attrs.axis_labels);
        }
        (srs_dimension, crs)
    }
}

fn is_carrier(name: &QName) -> bool {
    matches!(
        &*name.local,
        "pos" | "posList" | "coordinates" | "coord" | "lowerCorner"
    )
}

/// Read a carrier up to its end tag and return its first position.
fn first_position(
    reader: &mut GmlReader<'_>,
    name: &QName,
    attrs: &Attrs,
    (srs_dimension, crs): (Option<u8>, Option<u8>),
) -> crate::Result<Option<Vec<f64>>> {
    if &*name.local == "coord" {
        return coord_position(reader);
    }
    let text = element_text(reader)?;
    let position = if &*name.local == "coordinates" {
        let format = CoordinatesFormat {
            decimal: attrs.decimal.clone().unwrap_or_else(|| ".".into()),
            cs: attrs.cs.clone().unwrap_or_else(|| ",".into()),
            ts: attrs.ts.clone().unwrap_or_else(|| " ".into()),
        };
        // Only the first tuple, unless it can't be told apart.
        let first = match format.ts.chars().next() {
            Some(ts) if !ts.is_whitespace() => text.trim().split(ts).next().unwrap_or_default(),
            _ if text.contains(',') => text.split_whitespace().next().unwrap_or_default(),
            _ => text.as_str(),
        };
        parse_coordinates(first, &format)
            .ok()
            .and_then(|coords| coords.first().map(<[f64]>::to_vec))
    } else {
        let single = &*name.local != "posList";
        let mut tokens = text.split_ascii_whitespace();
        let inputs = DimensionInputs {
            own: attrs.srs_dimension.or(attrs.dimension),
            inherited: srs_dimension,
            crs,
            count: attrs.count,
            single_position: single,
        };
        // The number of values only matters for rule 4 (a `pos`, or `count`).
        let values = if inputs.own.or(inputs.inherited).or(inputs.crs).is_none()
            && (single || inputs.count.is_some())
        {
            tokens.clone().count()
        } else {
            0
        };
        let (dimension, _) = effective_dimension(inputs, values);
        let position: Option<Vec<f64>> = tokens
            .by_ref()
            .take(dimension)
            .map(|token| parse_number(token).ok())
            .collect();
        position.filter(|position| position.len() == dimension)
    };
    Ok(position)
}

/// The text of the current element, up to its end tag.
fn element_text(reader: &mut GmlReader<'_>) -> crate::Result<String> {
    let mut text = String::new();
    loop {
        match reader.next_event()? {
            XmlEvent::Text(more) => text.push_str(&more),
            XmlEvent::Start { .. } => reader.skip_element()?,
            XmlEvent::End { .. } | XmlEvent::Eof => return Ok(text),
        }
    }
}

/// GML 2 `coord`: `X`, `Y`, optional `Z`.
fn coord_position(reader: &mut GmlReader<'_>) -> crate::Result<Option<Vec<f64>>> {
    let mut xyz = [None; 3];
    loop {
        let axis = match reader.next_event()? {
            XmlEvent::Start { name, .. } => match &*name.local {
                "X" => Some(0),
                "Y" => Some(1),
                "Z" => Some(2),
                _ => None,
            },
            XmlEvent::End { .. } | XmlEvent::Eof => break,
            XmlEvent::Text(_) => continue,
        };
        match axis {
            Some(axis) => xyz[axis] = parse_number(element_text(reader)?.trim()).ok(),
            None => reader.skip_element()?,
        }
    }
    Ok(match xyz {
        [Some(x), Some(y), z] => Some([x, y].into_iter().chain(z).collect()),
        _ => None,
    })
}
