//! Full geometry parser: GML element subtree → [`Geometry`] in output axis order.
//!
//! One recursive-descent `Parser` per geometry. It reads the element tree
//! through [`GmlReader`], builds the model in the order the coordinates are
//! written, and applies the axis decision once at the end: the decision key
//! includes the dialect, which is only known once the geometry's structure
//! has been seen. The element parsers live in the submodules, as `impl
//! Parser` blocks.

mod aggregates;
pub(crate) mod assemble;
pub(crate) mod coords;
mod curves;
mod envelope;
mod primitives;
mod solids;
mod surfaces;

use std::borrow::Cow;
use std::cell::RefCell;

pub use coords::{CoordinatesFormat, parse_coordinates, parse_pos_list, swap_xy};
pub use envelope::parse_envelope;

use xeibe_core::reader::{Attributes, GmlReader, XmlEvent};
use xeibe_core::{Dialect, QName, RawElement, ns};

use crate::axis::AxisDecision;
use crate::crs::SrsName;
use crate::dialect::DialectTracker;
use crate::epsg::{CrsInfo, CrsTable};
use crate::error::Error;
use crate::linearize::linearize;
use crate::model::{Envelope, GeomKind, Geometry, Surface};
use crate::options::{CurveMode, GeometryOptions};
use crate::refs::{FeatureRefs, MAX_REFERENCE_DEPTH};

/// Values inherited from enclosing elements.
#[derive(Debug, Clone, Default)]
pub struct ParseContext {
    /// Nearest srsName: collection `boundedBy` → feature `boundedBy` → geometry → …
    pub srs_name: Option<String>,
    pub srs_dimension: Option<u8>,
    /// Axis decision already resolved by the caller. When set it is applied
    /// as is and the [`AxisResolver`] is not asked.
    pub axis: Option<AxisDecision>,
}

#[derive(Debug, Clone)]
pub struct ParsedGeometry {
    /// Always `Some` from [`GeometryParser::parse`].
    pub geometry: Option<Geometry>,
    /// Kind of the outermost source element.
    pub source_kind: GeomKind,
    /// The geometry's srsName: its own, else the inherited one, else the
    /// first one declared inside it.
    pub srs_name: Option<String>,
    pub dialect: Dialect,
    /// Its first two axes were swapped by the axis decision.
    pub swapped: bool,
    pub warnings: Vec<String>,
}

/// Resolves the axis decision for a (srsName, dialect) pair; implemented by
/// the dataset reader, which holds the per-key decisions (settings overrides or sampled evidence).
pub trait AxisResolver {
    fn resolve(&self, srs_name: Option<&str>, dialect: Dialect) -> AxisDecision;
}

pub struct GeometryParser<'o> {
    options: &'o GeometryOptions,
    dimensions: CrsDimensions,
}

impl<'o> GeometryParser<'o> {
    pub fn new(options: &'o GeometryOptions) -> Self {
        GeometryParser {
            options,
            dimensions: CrsDimensions::default(),
        }
    }

    /// Parse the geometry element whose `Start` event the reader has just
    /// returned (the caller took the event; the element is read back with
    /// [`GmlReader::current_start`]). Consumes the element, also when it
    /// fails: the reader is then after the element's end tag if the XML
    /// allows it, so the caller can go on with the next property.
    ///
    /// Unsupported geometry (and geometry given by `xlink:href`) is an error
    /// ([`Error::Unsupported`], [`Error::ByReference`]); the caller applies
    /// `OnFeatureError`. `curves = Linearize` is applied here.
    pub fn parse(
        &self,
        reader: &mut GmlReader<'_>,
        context: &ParseContext,
        axis: &dyn AxisResolver,
    ) -> crate::Result<ParsedGeometry> {
        self.parse_in_feature(reader, context, axis, None)
    }

    /// [`Self::parse`] of a geometry of the feature `refs` indexes: a member
    /// given only by an `xlink:href` to a geometry of the same feature is
    /// read from there ([`crate::refs`]). Other references are errors, as
    /// without `refs`.
    pub fn parse_in_feature(
        &self,
        reader: &mut GmlReader<'_>,
        context: &ParseContext,
        axis: &dyn AxisResolver,
        refs: Option<&FeatureRefs>,
    ) -> crate::Result<ParsedGeometry> {
        let root = current_element(reader)?;
        let source_kind = geom_kind(&root.name);
        let mut parser = Parser::new(self.options, Some(axis), context, &self.dimensions);
        parser.refs = refs;
        parser.srs_name = root
            .attrs
            .srs_name
            .clone()
            .or_else(|| context.srs_name.clone());
        parser.dialect.observe(&root.name);
        let scope = parser.root_scope(context);

        match parser.geometry(reader, root, scope) {
            Ok(mut geometry) => {
                let swapped = parser.swap();
                if swapped {
                    swap_geometry(&mut geometry);
                }
                if let CurveMode::Linearize(linearize_options) = &self.options.curves {
                    geometry = linearize(geometry, linearize_options);
                }
                Ok(ParsedGeometry {
                    geometry: Some(geometry),
                    source_kind,
                    dialect: parser.dialect.result(),
                    srs_name: parser.srs_name,
                    swapped,
                    warnings: parser.warnings,
                })
            }
            Err(error) => {
                // Leave the reader after the element if possible; the
                // original error is the one worth reporting.
                let _ = parser.recover(reader);
                Err(error)
            }
        }
    }

    /// Parse a `boundedBy` (whose `Start` has just been returned; an
    /// `Envelope` or `Box` start works too), for srsName inheritance and bbox
    /// columns. `gml:Null` gives `None`.
    ///
    /// The envelope's srsName is its own or the inherited one. Its corners
    /// are as written, unless `context.axis` holds a decision to apply.
    pub fn parse_bounded_by(
        &self,
        reader: &mut GmlReader<'_>,
        context: &ParseContext,
    ) -> crate::Result<Option<Envelope>> {
        Ok(self.parse_bounded_by_inherited(reader, context)?.0)
    }

    /// [`Self::parse_bounded_by`], and what the envelope hands down to the
    /// geometries it bounds: its srsName and srsDimension, else the ones of
    /// `context` (`docs/geometry.md`, "srsName inheritance"). The handed-down
    /// context holds no axis decision.
    pub fn parse_bounded_by_inherited(
        &self,
        reader: &mut GmlReader<'_>,
        context: &ParseContext,
    ) -> crate::Result<(Option<Envelope>, ParseContext)> {
        let first = current_element(reader)?;
        let mut parser = Parser::new(self.options, None, context, &self.dimensions);
        let scope = parser.root_scope(context);
        let swap = context.axis.as_ref().is_some_and(|decision| decision.swap);
        let result = (|| {
            let mut envelope = None;
            if is_envelope(&first.name) {
                envelope = Some((
                    parser.envelope(reader, &first, scope)?,
                    first.attrs.srs_dimension,
                ));
            } else {
                while let Some(child) = parser.next_child(reader)? {
                    if envelope.is_none() && is_envelope(&child.name) {
                        envelope = Some((
                            parser.envelope(reader, &child, scope)?,
                            child.attrs.srs_dimension,
                        ));
                    } else {
                        parser.skip(reader)?;
                    }
                }
            }
            Ok(envelope)
        })();
        let envelope = match result {
            Ok(envelope) => envelope,
            Err(error) => {
                let _ = parser.recover(reader);
                return Err(error);
            }
        };
        let mut inherited = ParseContext {
            srs_name: context.srs_name.clone(),
            srs_dimension: context.srs_dimension,
            axis: None,
        };
        let envelope = envelope.map(|(mut envelope, srs_dimension)| {
            if swap {
                envelope::swap_corners(&mut envelope);
            }
            if envelope.srs_name.is_none() {
                envelope.srs_name = context.srs_name.clone();
            }
            inherited.srs_name.clone_from(&envelope.srs_name);
            inherited.srs_dimension = srs_dimension.or(context.srs_dimension);
            envelope
        });
        Ok((envelope, inherited))
    }
}

/// The `boundedBy` of a feature collection, as the splitter keeps it
/// ([`xeibe_core::FeatureChunk::collection_bounded_by`]): its envelope as
/// written, and what it hands down to every feature of the collection (its
/// srsName and srsDimension). An envelope whose corners can't be read still
/// hands down its srsName and srsDimension; `gml:Null` hands down nothing.
pub fn collection_bounded_by(raw: &RawElement) -> crate::Result<(Option<Envelope>, ParseContext)> {
    let mut reader =
        GmlReader::new(&raw.bytes, &raw.namespaces, raw.byte_offset).with_source(raw.source);
    let mut depth = 0;
    let attrs = loop {
        match reader.next_event()? {
            XmlEvent::Start { name, attrs } => {
                depth += 1;
                // The first element inside the `boundedBy`.
                if depth == 2 {
                    if !is_envelope(&name) {
                        return Ok((None, ParseContext::default()));
                    }
                    break Attrs::read(&attrs);
                }
            }
            XmlEvent::End { .. } | XmlEvent::Eof => return Ok((None, ParseContext::default())),
            XmlEvent::Text(_) => {}
        }
    };
    let context = ParseContext {
        srs_name: attrs.srs_name,
        srs_dimension: attrs.srs_dimension,
        axis: None,
    };
    let options = GeometryOptions::default();
    let envelope = match GeometryParser::new(&options)
        .parse_bounded_by(&mut reader, &ParseContext::default())
    {
        Ok(envelope) => envelope,
        Err(Error::Core(error)) => return Err(Error::Core(error)),
        Err(_) => None,
    };
    Ok((envelope, context))
}

fn is_envelope(name: &QName) -> bool {
    name.is_gml_named("Envelope")
        || name.is_gml_named("EnvelopeWithTimePeriod")
        || name.is_gml_named("Box")
}

/// The source kind of a geometry element. A GML 3.3 compact encoding has
/// the kind of the geometry it abbreviates: `SimplePolygon` is a `Polygon`,
/// `SimpleArc` a `Curve`, `SimpleMultiPoint` a `MultiPoint`.
pub(crate) fn geom_kind(name: &QName) -> GeomKind {
    if is_compact_surface(name) {
        return GeomKind::Polygon;
    }
    if compact_curve(name).is_some() {
        return GeomKind::Curve;
    }
    if is_ce(name, "SimpleMultiPoint") {
        return GeomKind::MultiPoint;
    }
    if !name.is_gml() {
        return GeomKind::Unsupported;
    }
    match &*name.local {
        "Point" => GeomKind::Point,
        "LineString" => GeomKind::LineString,
        "LinearRing" => GeomKind::LinearRing,
        "Polygon" => GeomKind::Polygon,
        "Curve" => GeomKind::Curve,
        "OrientableCurve" => GeomKind::OrientableCurve,
        "CompositeCurve" => GeomKind::CompositeCurve,
        "Ring" => GeomKind::Ring,
        // Surfaces whose patches are polygons or triangles (§10.5.11–12).
        "Surface" | "PolyhedralSurface" | "TriangulatedSurface" | "Tin" => GeomKind::Surface,
        "OrientableSurface" => GeomKind::OrientableSurface,
        "CompositeSurface" => GeomKind::CompositeSurface,
        "PolygonPatch" | "Triangle" | "Rectangle" => GeomKind::Patch,
        "MultiPoint" => GeomKind::MultiPoint,
        "MultiLineString" => GeomKind::MultiLineString,
        "MultiCurve" => GeomKind::MultiCurve,
        "MultiPolygon" => GeomKind::MultiPolygon,
        "MultiSurface" => GeomKind::MultiSurface,
        "MultiGeometry" => GeomKind::MultiGeometry,
        // GML 3.2's `Shell` is a surface: a composite of the faces of a solid.
        "Shell" => GeomKind::CompositeSurface,
        "Solid" => GeomKind::Solid,
        "CompositeSolid" => GeomKind::CompositeSolid,
        "MultiSolid" => GeomKind::MultiSolid,
        "Envelope" | "EnvelopeWithTimePeriod" => GeomKind::Envelope,
        "Box" => GeomKind::Box,
        _ => GeomKind::Unsupported,
    }
}

/// GML's array properties (`gml:PointArrayPropertyType` and its siblings),
/// which hold several geometries of one kind: read as one Multi geometry
/// ([`crate::Geometry::from_parts`]). Any other property holds one geometry.
pub fn is_array_property(name: &QName) -> bool {
    [
        "pointArrayProperty",
        "curveArrayProperty",
        "surfaceArrayProperty",
        "solidArrayProperty",
    ]
    .iter()
    .any(|local| name.is_gml_named(local))
}

/// The property of a CityGML implicit geometry that holds its template
/// (`docs/geometry.md`, "Implicit geometry"): `relativeGMLGeometry` in
/// CityGML 1.0 and 2.0, `relativeGeometry` in 3.0. The template is in local
/// coordinates: it inherits no srsName, and no axis decision or reprojection
/// applies to it. A name without a namespace (a path in a settings file)
/// matches by its local name.
pub fn is_implicit_template(name: &QName) -> bool {
    let core = |versions: &[&str]| match name.ns.as_deref() {
        None => true,
        Some(namespace) => versions.contains(&namespace),
    };
    match &*name.local {
        "relativeGMLGeometry" => core(&ns::CITYGML_CORE[..2]),
        "relativeGeometry" => core(&ns::CITYGML_CORE[2..]),
        _ => false,
    }
}

/// A CityGML `ImplicitGeometry` (`docs/geometry.md`, "Implicit
/// geometry"): a template placed by a matrix and a reference point. A name
/// without a namespace matches by its local name.
pub fn is_implicit_geometry(name: &QName) -> bool {
    &*name.local == "ImplicitGeometry"
        && name
            .ns
            .as_deref()
            .is_none_or(|namespace| ns::CITYGML_CORE.contains(&namespace))
}

/// An element of a CityGML implicit geometry, by its local name, in a
/// CityGML core namespace (`transformationMatrix`, `referencePoint`, …).
pub fn is_implicit_part(name: &QName, local: &str) -> bool {
    &*name.local == local
        && name
            .ns
            .as_deref()
            .is_some_and(|namespace| ns::CITYGML_CORE.contains(&namespace))
}

/// GML 3.3 compact encodings of surfaces (OGC 10-129r1 §7.3–7.5): a polygon
/// given by the corners of its one ring, which needn't repeat the first.
const COMPACT_SURFACES: &[&str] = &["SimplePolygon", "SimpleRectangle", "SimpleTriangle"];

/// GML 3.3 compact encodings of curves (§7.6–7.12), each the compact form of
/// a `Curve` with one segment: `(element, segment)`. Their content is the
/// segment's, in the `gmlce` namespace.
const COMPACT_CURVES: &[(&str, &str)] = &[
    ("SimpleArcString", "ArcString"),
    ("SimpleArc", "Arc"),
    ("SimpleCircle", "Circle"),
    ("SimpleArcByCenterPoint", "ArcByCenterPoint"),
    ("SimpleCircleByCenterPoint", "CircleByCenterPoint"),
    ("SimpleArcStringByBulge", "ArcStringByBulge"),
    ("SimpleArcByBulge", "ArcByBulge"),
];

/// GML 3.3 geometry that is out of scope, like its GML 3.2 counterparts
/// (support matrix §5.1): triangulated surfaces (§8) and referenceable
/// grids (§10). `(namespace, element)`.
const UNSUPPORTED_33: &[(&str, &str)] = &[
    (ns::GML_33_TIN, "TriangulatedSurface"),
    (ns::GML_33_TIN, "TIN"),
    (ns::GML_33_RGRID, "ReferenceableGridByArray"),
    (ns::GML_33_RGRID, "ReferenceableGridByVectors"),
    (ns::GML_33_RGRID, "ReferenceableGridByTransformation"),
];

/// `local` in the GML 3.3 compact-encoding namespace.
fn is_ce(name: &QName, local: &str) -> bool {
    name.ns.as_deref() == Some(ns::GML_33_CE) && &*name.local == local
}

/// `gmlce:SimplePolygon`, `SimpleRectangle` or `SimpleTriangle`.
pub(crate) fn is_compact_surface(name: &QName) -> bool {
    COMPACT_SURFACES.iter().any(|local| is_ce(name, local))
}

/// A GML 3.3 compact curve (`gmlce:SimpleArc`, …) and the GML 3.2 segment it
/// abbreviates.
pub(crate) fn compact_curve(name: &QName) -> Option<(&'static str, &'static str)> {
    COMPACT_CURVES
        .iter()
        .copied()
        .find(|(local, _)| is_ce(name, local))
}

/// A GML 3.3 geometry element: a compact encoding, which is read, or a
/// triangulated surface or referenceable grid, which is unsupported. The rest
/// of GML 3.3 (linear referencing, basic types) is not geometry.
pub fn is_gml_33_geometry(name: &QName) -> bool {
    geom_kind(name) != GeomKind::Unsupported || is_unsupported_33(name)
}

/// A GML 3.3 geometry element that is out of scope.
pub(crate) fn is_unsupported_33(name: &QName) -> bool {
    UNSUPPORTED_33
        .iter()
        .any(|(namespace, local)| name.ns.as_deref() == Some(*namespace) && &*name.local == *local)
}

/// Curve segments given by points or by parameters (the ones we read).
pub(crate) const ARC_SEGMENTS: &[&str] = &[
    "Arc",
    "ArcString",
    "Circle",
    "ArcByCenterPoint",
    "CircleByCenterPoint",
    "ArcByBulge",
    "ArcStringByBulge",
];

/// Curve segments we read: `LineStringSegment` and the arcs.
pub(crate) const SEGMENTS: &[&str] = &[
    "LineStringSegment",
    "Arc",
    "ArcString",
    "Circle",
    "ArcByCenterPoint",
    "CircleByCenterPoint",
    "ArcByBulge",
    "ArcStringByBulge",
];

/// Geometry, segment and patch elements that are out of scope (support
/// matrix §5): they are geometry errors.
pub(crate) const UNSUPPORTED: &[&str] = &[
    "Cone",
    "Cylinder",
    "Sphere",
    "Grid",
    "RectifiedGrid",
    "GeometricComplex",
    "GeodesicString",
    "Geodesic",
    "CubicSpline",
    "BSpline",
    "Bezier",
    "Clothoid",
    "OffsetCurve",
    "LineStringSegment3D",
];

/// A start element with the attributes the geometry elements use, copied
/// out of the reader in one pass.
#[derive(Debug)]
pub(crate) struct Elem {
    pub name: QName,
    pub attrs: Attrs,
}

impl Elem {
    pub fn local(&self) -> &str {
        &self.name.local
    }

    /// `local` in one of the GML namespaces.
    pub fn is(&self, local: &str) -> bool {
        self.name.is_gml_named(local)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Attrs {
    pub srs_name: Option<String>,
    pub srs_dimension: Option<u8>,
    /// The GML 3.0 `posList dimension` (a synonym of `srsDimension`).
    pub dimension: Option<u8>,
    pub count: Option<usize>,
    pub num_arc: Option<usize>,
    /// `orientation="-"`.
    pub reversed: bool,
    /// The `xlink:href`, trimmed.
    pub href: Option<String>,
    /// A `gml:id` (GML 3), or GML 2's `gid`.
    pub gml_id: bool,
    pub gid: bool,
    pub interpolation: Option<String>,
    pub uom: Option<String>,
    pub axis_labels: Option<String>,
    /// `decimal`, `cs`, `ts` of `coordinates`.
    pub decimal: Option<String>,
    pub cs: Option<String>,
    pub ts: Option<String>,
}

impl Attrs {
    pub fn read(attrs: &Attributes<'_>) -> Self {
        let mut out = Attrs::default();
        for (namespace, local, value) in attrs.iter_raw() {
            match (namespace, local) {
                // Trimmed: decision keys, overrides and metadata see one spelling.
                (None, "srsName") => out.srs_name = Some(value.trim().to_string()),
                (None, "srsDimension") => out.srs_dimension = value.trim().parse().ok(),
                (None, "dimension") => out.dimension = value.trim().parse().ok(),
                (None, "count") => out.count = value.trim().parse().ok(),
                (None, "numArc") => out.num_arc = value.trim().parse().ok(),
                (None, "orientation") => out.reversed = value.trim() == "-",
                (Some(ns::XLINK), "href") => out.href = Some(value.trim().to_string()),
                (Some(ns::GML | ns::GML_32), "id") => out.gml_id = true,
                (None, "gid") => out.gid = true,
                (None, "interpolation") => out.interpolation = Some(value.into_owned()),
                (None, "uom") => out.uom = Some(value.into_owned()),
                (None, "axisLabels") => out.axis_labels = Some(value.into_owned()),
                (None, "decimal") => out.decimal = Some(value.into_owned()),
                (None, "cs") => out.cs = Some(value.into_owned()),
                (None, "ts") => out.ts = Some(value.into_owned()),
                _ => {}
            }
        }
        out
    }
}

/// The element whose `Start` the reader returned last.
pub(crate) fn current_element(reader: &GmlReader<'_>) -> crate::Result<Elem> {
    let (name, attrs) = reader.current_start().ok_or_else(|| {
        Error::Core(xeibe_core::Error::Xml {
            location: reader.location(),
            message: "the geometry parser must be called right after a start element".into(),
        })
    })?;
    Ok(Elem {
        attrs: Attrs::read(&attrs),
        name,
    })
}

/// Inherited values for the dimension rule (`docs/geometry.md`, "Dimension").
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Scope {
    /// `srsDimension` of the nearest ancestor that has one.
    pub srs_dimension: Option<u8>,
    /// Dimension of the CRS named by the nearest srsName.
    pub crs_dimension: Option<u8>,
}

/// CRS dimensions by srsName, remembered across the geometries of one
/// [`GeometryParser`]: the same few srsNames repeat for every feature.
#[derive(Default)]
pub(crate) struct CrsDimensions(RefCell<Vec<(String, Option<u8>)>>);

impl CrsDimensions {
    /// Bound on the srsNames remembered.
    const LIMIT: usize = 16;

    pub fn get(&self, srs_name: &str, table: &CrsTable) -> Option<u8> {
        if let Some((_, dimension)) = self.0.borrow().iter().find(|(srs, _)| srs == srs_name) {
            return *dimension;
        }
        let dimension = assemble::crs_dimension(srs_name, table);
        let mut known = self.0.borrow_mut();
        if known.len() >= Self::LIMIT {
            known.clear();
        }
        known.push((srs_name.to_string(), dimension));
        dimension
    }
}

/// Bound on the elements open inside one geometry, root included. The parser
/// recurses into members, so without it a deeply nested document (GML allows
/// composites of composites without end) overflows the stack and aborts the
/// process. Real geometry nests about a dozen elements deep.
pub const MAX_DEPTH: usize = 128;

/// State of one geometry parse.
pub(crate) struct Parser<'p> {
    pub table: Cow<'p, CrsTable>,
    /// The dimensions of srsNames in `table`.
    dimensions: &'p CrsDimensions,
    axis: Option<&'p dyn AxisResolver>,
    fixed: Option<bool>,
    /// See [`ParsedGeometry::srs_name`].
    pub srs_name: Option<String>,
    decisions: Vec<(Option<String>, Dialect, bool)>,
    pub dialect: DialectTracker,
    pub warnings: Vec<String>,
    /// Elements opened below (and including) the root and not yet closed.
    depth: usize,
    warned_srs: bool,
    /// The feature's ids, for references to its geometries.
    refs: Option<&'p FeatureRefs>,
    /// The ids of the references being followed, innermost last.
    following: Vec<String>,
}

impl<'p> Parser<'p> {
    pub fn new(
        options: &'p GeometryOptions,
        axis: Option<&'p dyn AxisResolver>,
        context: &ParseContext,
        dimensions: &'p CrsDimensions,
    ) -> Self {
        let table = match &options.axis.crs_table {
            Some(table) => Cow::Borrowed(table),
            None => Cow::Owned(CrsTable::builtin()),
        };
        Parser {
            table,
            dimensions,
            axis,
            fixed: context.axis.as_ref().map(|decision| decision.swap),
            srs_name: None,
            decisions: Vec::new(),
            dialect: DialectTracker::default(),
            warnings: Vec::new(),
            depth: 1,
            warned_srs: false,
            refs: None,
            following: Vec::new(),
        }
    }

    fn root_scope(&self, context: &ParseContext) -> Scope {
        Scope {
            srs_dimension: context.srs_dimension,
            crs_dimension: context
                .srs_name
                .as_deref()
                .and_then(|srs| self.crs_dimension(srs)),
        }
    }

    /// Dimension of the CRS an srsName names ([`assemble::crs_dimension`]).
    pub fn crs_dimension(&self, srs_name: &str) -> Option<u8> {
        self.dimensions.get(srs_name, &self.table)
    }

    /// Take an element's srsName and srsDimension into the scope of its
    /// content, and note the srsName for the geometry.
    pub fn enter(&mut self, elem: &Elem, scope: Scope) -> Scope {
        let mut scope = scope;
        if let Some(srs) = &elem.attrs.srs_name {
            scope.crs_dimension = self.crs_dimension(srs);
            match &self.srs_name {
                None => self.srs_name = Some(srs.clone()),
                Some(current) if current != srs && !self.warned_srs => {
                    self.warned_srs = true;
                    self.warnings.push(format!(
                        "srsName {srs:?} inside a geometry in {current:?}; the geometry's srsName is used"
                    ));
                }
                Some(_) => {}
            }
        }
        if let Some(dimension) = elem.attrs.srs_dimension {
            scope.srs_dimension = Some(dimension);
        }
        scope
    }

    /// Whether to swap, for the geometry's srsName and the dialect seen so
    /// far. Asked once per key.
    pub fn swap(&mut self) -> bool {
        if let Some(swap) = self.fixed {
            return swap;
        }
        let Some(axis) = self.axis else {
            return false;
        };
        let dialect = self.dialect.result();
        if let Some((_, _, swap)) = self
            .decisions
            .iter()
            .find(|(srs, d, _)| *srs == self.srs_name && *d == dialect)
        {
            return *swap;
        }
        let swap = axis.resolve(self.srs_name.as_deref(), dialect).swap;
        self.decisions.push((self.srs_name.clone(), dialect, swap));
        swap
    }

    /// Facts about the geometry's CRS, if it is in the table.
    pub fn crs_info(&self) -> Option<CrsInfo> {
        let srs = SrsName::parse(self.srs_name.as_deref()?);
        match srs.crs?.horizontal() {
            crate::crs::CrsRef::Code { authority, code } => self.table.get(authority, code),
            crate::crs::CrsRef::Compound(_) | crate::crs::CrsRef::Unresolved(_) => None,
        }
    }

    // ------------------------------------------------------------ events

    /// The next child element of the current element, or `None` at its end
    /// tag. Text between child elements is ignored.
    pub fn next_child(&mut self, reader: &mut GmlReader<'_>) -> crate::Result<Option<Elem>> {
        loop {
            match reader.next_event()? {
                XmlEvent::Start { name, attrs } => {
                    self.depth += 1;
                    if self.depth > MAX_DEPTH {
                        return Err(self.invalid(
                            reader,
                            format!("nested more than {MAX_DEPTH} elements deep"),
                        ));
                    }
                    let attrs = Attrs::read(&attrs);
                    self.dialect.observe(&name);
                    return Ok(Some(Elem { name, attrs }));
                }
                XmlEvent::End { .. } => {
                    self.depth = self.depth.saturating_sub(1);
                    return Ok(None);
                }
                XmlEvent::Text(_) => {}
                XmlEvent::Eof => return Err(unexpected_eof(reader)),
            }
        }
    }

    /// Skip the element whose start [`Self::next_child`] just returned.
    pub fn skip(&mut self, reader: &mut GmlReader<'_>) -> crate::Result<()> {
        reader.skip_element()?;
        self.depth = self.depth.saturating_sub(1);
        Ok(())
    }

    /// After an error: close every element still open, up to the root's end.
    fn recover(&mut self, reader: &mut GmlReader<'_>) -> crate::Result<()> {
        while self.depth > 0 {
            self.skip(reader)?;
        }
        Ok(())
    }

    /// Append the numbers in the current element's text to `out`, up to its
    /// end tag. Child elements are skipped.
    pub fn read_numbers(
        &mut self,
        reader: &mut GmlReader<'_>,
        out: &mut Vec<f64>,
    ) -> crate::Result<()> {
        loop {
            let result = match reader.next_event()? {
                XmlEvent::Text(text) => coords::parse_numbers(&text, out),
                XmlEvent::Start { .. } => {
                    self.depth += 1;
                    self.skip(reader)?;
                    Ok(())
                }
                XmlEvent::End { .. } => {
                    self.depth = self.depth.saturating_sub(1);
                    return Ok(());
                }
                XmlEvent::Eof => return Err(unexpected_eof(reader)),
            };
            result.map_err(|error| error.at(reader.location()))?;
        }
    }

    /// The current element's text, up to its end tag. Child elements are skipped.
    pub fn read_text(&mut self, reader: &mut GmlReader<'_>) -> crate::Result<String> {
        let mut out = String::new();
        loop {
            match reader.next_event()? {
                XmlEvent::Text(text) => out.push_str(&text),
                XmlEvent::Start { .. } => {
                    self.depth += 1;
                    self.skip(reader)?;
                }
                XmlEvent::End { .. } => {
                    self.depth = self.depth.saturating_sub(1);
                    return Ok(out);
                }
                XmlEvent::Eof => return Err(unexpected_eof(reader)),
            }
        }
    }

    /// Call `member` for every child element of a member property
    /// (`curveMember`, `baseSurface`, `pointMembers`, …), which must consume
    /// it. Content outside GML is passed on too: it is an unknown geometry.
    /// A property with no inline content but an `xlink:href` is a geometry
    /// by reference. Returns the number of members.
    pub fn members(
        &mut self,
        reader: &mut GmlReader<'_>,
        property: &Elem,
        scope: Scope,
        mut member: impl FnMut(&mut Self, &mut GmlReader<'_>, Elem, Scope) -> crate::Result<()>,
    ) -> crate::Result<usize> {
        let scope = self.enter(property, scope);
        let mut count = 0;
        while let Some(child) = self.next_child(reader)? {
            member(self, reader, child, scope)?;
            count += 1;
        }
        if count == 0
            && let Some(href) = &property.attrs.href
        {
            let Some((id, mut target)) = self.open_reference(reader, href)? else {
                return Err(Error::ByReference {
                    location: reader.location(),
                });
            };
            let elem = current_element(&target)?;
            self.dialect.observe(&elem.name);
            // The target is read as the property's content: one element
            // deeper, and back where we were after it (also after an error,
            // which leaves the target's elements open in `target`, not in
            // `reader`).
            let depth = self.depth;
            self.depth += 1;
            self.following.push(id);
            let result = member(self, &mut target, elem, scope);
            self.following.pop();
            self.depth = depth;
            result?;
            return Ok(1);
        }
        Ok(count)
    }

    /// The geometry an href names inside the feature, if it may be followed:
    /// its id and a reader on its start tag. A reference cycle, or references
    /// nested too deep, is an error.
    fn open_reference<'a>(
        &self,
        reader: &GmlReader<'a>,
        href: &str,
    ) -> crate::Result<Option<(String, GmlReader<'a>)>> {
        let Some(refs) = self.refs else {
            return Ok(None);
        };
        let Some((id, target)) = refs.open(reader, href)? else {
            return Ok(None);
        };
        if self.following.contains(&id) {
            return Err(self.invalid(reader, format!("a cycle of references through {id:?}")));
        }
        if self.following.len() >= MAX_REFERENCE_DEPTH {
            return Err(self.invalid(
                reader,
                format!("references nested more than {MAX_REFERENCE_DEPTH} deep"),
            ));
        }
        Ok(Some((id, target)))
    }

    // ------------------------------------------------------------ errors

    pub fn unsupported(&self, reader: &GmlReader<'_>, element: impl Into<String>) -> Error {
        Error::Unsupported {
            element: element.into(),
            location: reader.location(),
        }
    }

    pub fn invalid(&self, reader: &GmlReader<'_>, message: impl Into<String>) -> Error {
        Error::InvalidGeometry {
            message: message.into(),
            location: reader.location(),
        }
    }

    pub fn position_count(
        &self,
        reader: &GmlReader<'_>,
        element: &'static str,
        found: usize,
        expected: impl Into<String>,
    ) -> Error {
        Error::PositionCount {
            element,
            location: reader.location(),
            found,
            expected: expected.into(),
        }
    }

    /// The error for an element that is not a geometry of the expected kind:
    /// unsupported if it is out of scope (or not GML), else invalid.
    pub fn wrong_kind(&self, reader: &GmlReader<'_>, elem: &Elem, expected: &str) -> Error {
        if geom_kind(&elem.name) != GeomKind::Unsupported && !elem.name.is_gml() {
            // A GML 3.3 compact encoding of another kind.
            self.invalid(reader, format!("{} is not {expected}", elem.local()))
        } else if !elem.name.is_gml() {
            self.unsupported(reader, elem.name.to_clark())
        } else if UNSUPPORTED.contains(&elem.local()) {
            self.unsupported(reader, elem.local())
        } else {
            self.invalid(reader, format!("{} is not {expected}", elem.local()))
        }
    }

    // ------------------------------------------------------------ dispatch

    /// Any geometry element, consumed up to its end tag.
    pub fn geometry(
        &mut self,
        reader: &mut GmlReader<'_>,
        elem: Elem,
        scope: Scope,
    ) -> crate::Result<Geometry> {
        let href = elem.attrs.href.is_some();
        let geometry = if is_compact_surface(&elem.name) {
            assemble::surfaces_to_geometry(vec![self.simple_polygon(reader, &elem, scope)?])
        } else if compact_curve(&elem.name).is_some() {
            assemble::curve_to_geometry(self.curve(reader, elem, scope)?)
        } else if is_ce(&elem.name, "SimpleMultiPoint") {
            Geometry::MultiPoint(self.simple_multi_point(reader, &elem, scope)?)
        } else {
            self.gml_geometry(reader, elem, scope)?
        };
        if href && geometry.dim().is_none() {
            return Err(Error::ByReference {
                location: reader.location(),
            });
        }
        Ok(geometry)
    }

    /// A geometry element in one of the GML namespaces (2/3.1 or 3.2).
    fn gml_geometry(
        &mut self,
        reader: &mut GmlReader<'_>,
        elem: Elem,
        scope: Scope,
    ) -> crate::Result<Geometry> {
        if !elem.name.is_gml() {
            return Err(self.unsupported(reader, elem.name.to_clark()));
        }
        Ok(match elem.local() {
            "Point" => Geometry::Point(self.point(reader, &elem, scope)?),
            "LineString" => Geometry::LineString(self.line_string(reader, &elem, scope)?),
            "LinearRing" => Geometry::LineString(self.linear_ring(reader, &elem, scope)?),
            "Curve" | "OrientableCurve" | "CompositeCurve" | "Ring" => {
                assemble::curve_to_geometry(self.curve(reader, elem, scope)?)
            }
            "Polygon" | "Surface" | "OrientableSurface" => {
                assemble::surfaces_to_geometry(self.surfaces(reader, elem, scope)?)
            }
            // A MultiPolygon however many patches, like a solid's faces.
            // Empty patches are left out (GDAL's `POLYHEDRALSURFACE EMPTY`).
            "PolyhedralSurface" | "TriangulatedSurface" | "Tin" => {
                let mut surfaces = self.surfaces(reader, elem, scope)?;
                surfaces.retain(|surface| surface.dim().is_some());
                Geometry::MultiSurface(crate::model::MultiSurface(surfaces)).simplify_types()
            }
            // A patch outside a `Surface` isn't schema-valid; GDAL reads it.
            "PolygonPatch" | "Triangle" | "Rectangle" => {
                assemble::surfaces_to_geometry(vec![self.polygon(reader, &elem, scope)?])
            }
            "CompositeSurface" | "Shell" => {
                let surfaces = self.surfaces(reader, elem, scope)?;
                Geometry::MultiSurface(crate::model::MultiSurface(surfaces)).simplify_types()
            }
            "Solid" | "CompositeSolid" => {
                let surfaces = self.solid_surfaces(reader, elem, scope)?;
                Geometry::MultiSurface(crate::model::MultiSurface(surfaces)).simplify_types()
            }
            "MultiSolid" => self.multi_solid(reader, &elem, scope)?,
            "MultiPoint" | "MultiLineString" | "MultiCurve" | "MultiPolygon" | "MultiSurface"
            | "MultiGeometry" => self.aggregate(reader, &elem, scope)?,
            "Envelope" | "EnvelopeWithTimePeriod" | "Box" => {
                Geometry::Polygon(self.envelope(reader, &elem, scope)?.to_polygon())
            }
            other => return Err(self.unsupported(reader, other)),
        })
    }

    /// A surface element (`Polygon`, `Surface` and its kinds `PolyhedralSurface`,
    /// `TriangulatedSurface` and `Tin`, `OrientableSurface`,
    /// `CompositeSurface`, `Shell`, or a GML 3.3 `SimplePolygon`, `SimpleRectangle`,
    /// `SimpleTriangle`) as its surfaces.
    pub fn surfaces(
        &mut self,
        reader: &mut GmlReader<'_>,
        elem: Elem,
        scope: Scope,
    ) -> crate::Result<Vec<Surface>> {
        let surfaces = match elem.local() {
            _ if is_compact_surface(&elem.name) => vec![self.simple_polygon(reader, &elem, scope)?],
            "Polygon" if elem.name.is_gml() => vec![self.polygon(reader, &elem, scope)?],
            "Surface" | "PolyhedralSurface" | "TriangulatedSurface" | "Tin"
                if elem.name.is_gml() =>
            {
                self.surface(reader, &elem, scope)?
            }
            "OrientableSurface" if elem.name.is_gml() => {
                self.orientable_surface(reader, &elem, scope)?
            }
            // A GML 3.2 `Shell` has a `CompositeSurface`'s content.
            "CompositeSurface" | "Shell" if elem.name.is_gml() => {
                self.composite_surface(reader, &elem, scope)?
            }
            _ => return Err(self.wrong_kind(reader, &elem, "a surface")),
        };
        if elem.attrs.href.is_some() && surfaces.iter().all(|s| s.dim().is_none()) {
            return Err(Error::ByReference {
                location: reader.location(),
            });
        }
        Ok(surfaces)
    }
}

fn unexpected_eof(reader: &GmlReader<'_>) -> Error {
    Error::Core(xeibe_core::Error::Xml {
        location: reader.location(),
        message: "unexpected end of input inside a geometry".into(),
    })
}

/// Apply a swap decision to every position (only the first two ordinates).
pub(crate) fn swap_geometry(geometry: &mut Geometry) {
    use crate::model::{Curve, CurvePart, Point};
    fn point(point: &mut Point) {
        if let Some(coord) = point.coord.as_mut().filter(|c| c.len() >= 2) {
            coord.swap(0, 1);
        }
    }
    fn curve(curve: &mut Curve) {
        match curve {
            Curve::Linear(line) => swap_xy(&mut line.coords),
            Curve::Circular(arc) => swap_xy(&mut arc.coords),
            Curve::Compound(compound) => {
                for part in &mut compound.parts {
                    match part {
                        CurvePart::Linear(line) => swap_xy(&mut line.coords),
                        CurvePart::Circular(arc) => swap_xy(&mut arc.coords),
                    }
                }
            }
        }
    }
    fn polygon(polygon: &mut crate::model::Polygon) {
        for ring in polygon.exterior.iter_mut().chain(&mut polygon.interiors) {
            swap_xy(&mut ring.coords);
        }
    }
    fn surface(surface: &mut Surface) {
        match surface {
            Surface::Polygon(p) => polygon(p),
            Surface::CurvePolygon(p) => p
                .exterior
                .iter_mut()
                .chain(&mut p.interiors)
                .for_each(curve),
        }
    }
    match geometry {
        Geometry::Point(p) => point(p),
        Geometry::LineString(line) => swap_xy(&mut line.coords),
        Geometry::Polygon(p) => polygon(p),
        Geometry::MultiPoint(points) => points.0.iter_mut().for_each(point),
        Geometry::MultiLineString(lines) => lines.0.iter_mut().for_each(|l| swap_xy(&mut l.coords)),
        Geometry::MultiPolygon(polygons) => polygons.0.iter_mut().for_each(polygon),
        Geometry::GeometryCollection(members) => members.0.iter_mut().for_each(swap_geometry),
        Geometry::CircularString(arc) => swap_xy(&mut arc.coords),
        Geometry::CompoundCurve(compound) => {
            let mut whole = Curve::Compound(std::mem::take(compound));
            curve(&mut whole);
            if let Curve::Compound(swapped) = whole {
                *compound = swapped;
            }
        }
        Geometry::CurvePolygon(p) => p
            .exterior
            .iter_mut()
            .chain(&mut p.interiors)
            .for_each(curve),
        Geometry::MultiCurve(curves) => curves.0.iter_mut().for_each(curve),
        Geometry::MultiSurface(surfaces) => surfaces.0.iter_mut().for_each(surface),
    }
}
