//! Parses one feature element and puts its values into the layer builder.
//!
//! The feature is read into a row of [`Value`]s first and appended only when
//! it is complete: a feature error can then skip the feature, or null its
//! geometry, without leaving half a row in the builders.
//!
//! Only what the schema's paths lead to is read; any other element is skipped
//! unparsed. List columns follow their anchor: a counter per anchor goes up
//! when an anchor element starts, and a list is padded with nulls to one
//! entry per occurrence (`docs/schema-inference.md`, "Lists and alignment").

use std::rc::Rc;

use xeibe_core::reader::{Attributes, GmlReader, XmlEvent};
use xeibe_core::{Dialect, Location, QName, SourceId, ns};
use xeibe_geom::{
    AxisResolver, FeatureRefs, Geometry, GeometryParser, ParseContext, ParsedGeometry, SrsName,
};
use xeibe_schema::RouteValue;

use crate::OnFeatureError;
use crate::axis::AxisDecisions;
use crate::builders::{LayerBatchBuilder, Value};
use crate::implicit::{gml_id, parse_matrix, place, template_context};
use crate::pipeline::ReadPlan;
use crate::report::{ReadReport, Warning, WarningKind};
use crate::route::{Item, KeyFilter, RouteNode, Target};
use crate::value::parse_scalar;

pub struct FeatureReader<'a> {
    plan: &'a ReadPlan,
    geometry: GeometryParser<'a>,
    /// One resolver per geometry column, for the chunk's source.
    axis: Vec<AxisDecisions>,
    /// What the collection's `boundedBy` hands down to every feature.
    inherited: ParseContext,
    /// The chunk's source, for its implicit geometry templates.
    source: SourceId,
}

/// Where a row's element is, for a nested type's row (a wall in a
/// building, a room in an IndoorGML document): the object it is in and the
/// feature. Empty for a top-level feature.
#[derive(Debug, Clone, Default)]
pub struct RowContext {
    /// The `gml:id` and local name of the nearest parent object around it
    /// ([`xeibe_core::nested::is_parent_type`]).
    pub parent_id: Option<String>,
    pub parent_type: Option<String>,
    /// The `gml:id` of the feature (the top-level element) around it.
    pub feature_id: Option<String>,
    /// What the feature's `boundedBy` hands down, instead of the
    /// collection's.
    pub inherited: Option<ParseContext>,
    /// The ids of the feature around it: references are followed anywhere
    /// in the feature (an IndoorGML room's solid into its boundaries'
    /// polygons), and the index is built once for all its nested rows.
    pub refs: Option<Rc<FeatureRefs>>,
}

/// What became of one feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureOutcome {
    Row,
    /// Skipped by `OnFeatureError::Skip` (recorded in the report).
    Skipped,
}

/// The row being read.
struct RowState {
    row: Vec<Value>,
    /// Occurrences of each anchor so far.
    counts: Vec<u32>,
    /// The first value that doesn't fit its column; the rest of the feature
    /// is still read, so the next one starts in the right place.
    error: Option<String>,
    /// The first geometry error.
    geometry_error: Option<String>,
    /// srsName and srsDimension its geometries inherit: the feature's
    /// `boundedBy`'s, else the collection's.
    srs_name: Option<String>,
    srs_dimension: Option<u8>,
    /// The feature's `boundedBy` was read.
    bounded: bool,
    location: Location,
    warnings: Vec<Warning>,
    /// Scratch space for attribute targets.
    targets: Vec<Target>,
    /// The feature's ids, for geometry members given by reference.
    refs: Rc<FeatureRefs>,
}

/// An element whose start tag was read.
#[derive(Debug, Clone)]
struct Opened {
    /// The feature is 0.
    depth: usize,
    nil: bool,
    /// Where its content begins in the buffer, for raw XML.
    content_start: usize,
    /// A GML array property: its geometries are one Multi value.
    array: bool,
    /// An implicit geometry's template: local coordinates.
    template: bool,
    /// A geometry property's `xlink:href`: where its geometry is when it
    /// holds none (`docs/geometry.md`, "Geometry by reference").
    href: Option<String>,
}

impl RowState {
    fn fail(&mut self, message: String) {
        self.error.get_or_insert(message);
    }

    /// What the geometries of the feature inherit.
    fn inherited(&self) -> ParseContext {
        ParseContext {
            srs_name: self.srs_name.clone(),
            srs_dimension: self.srs_dimension,
            axis: None,
        }
    }

    /// The feature's (first) `boundedBy` hands `inherited` down.
    fn bounded_by(&mut self, inherited: ParseContext) {
        if !self.bounded {
            self.bounded = true;
            self.srs_name = inherited.srs_name;
            self.srs_dimension = inherited.srs_dimension;
        }
    }
}

impl<'a> FeatureReader<'a> {
    pub fn new(plan: &'a ReadPlan, geometry: GeometryParser<'a>, axis: Vec<AxisDecisions>) -> Self {
        FeatureReader {
            plan,
            geometry,
            axis,
            inherited: ParseContext::default(),
            source: SourceId(0),
        }
    }

    /// The features come from `source`.
    pub fn with_source(mut self, source: SourceId) -> Self {
        self.source = source;
        self
    }

    /// The features are in a collection whose `boundedBy` hands `inherited`
    /// down to them ([`xeibe_geom::parse::collection_bounded_by`]).
    pub fn with_inherited(mut self, inherited: ParseContext) -> Self {
        self.inherited = inherited;
        self
    }

    /// Reader positioned on the feature start element; consumes it and appends
    /// one row (unless the feature is skipped). `context` says where a
    /// nested type's element is.
    pub fn read_feature(
        &self,
        reader: &mut GmlReader<'_>,
        location: Location,
        context: &RowContext,
        out: &mut LayerBatchBuilder,
        report: &mut ReadReport,
    ) -> crate::Result<FeatureOutcome> {
        let routes = &self.plan.routes;
        let inherited = context.inherited.as_ref().unwrap_or(&self.inherited);
        let mut state = RowState {
            row: vec![Value::Null; routes.columns.len()],
            counts: vec![0; routes.anchors],
            error: None,
            geometry_error: None,
            srs_name: inherited.srs_name.clone(),
            srs_dimension: inherited.srs_dimension,
            bounded: false,
            location,
            warnings: Vec::new(),
            targets: Vec::new(),
            refs: context
                .refs
                .clone()
                .unwrap_or_else(|| Rc::new(FeatureRefs::new(reader))),
        };
        let nodes = [&routes.root];
        let nil = {
            let (name, attrs) = reader
                .current_start()
                .ok_or_else(|| xeibe_core::Error::Xml {
                    location: reader.location(),
                    message: "no feature start".into(),
                })?;
            self.start(&nodes, &name.local, &attrs, &mut state)
        };
        let opened = Opened {
            depth: 0,
            nil,
            content_start: reader.position(),
            array: false,
            template: false,
            href: None,
        };
        self.content(reader, &nodes, opened, &mut state)?;
        for target in &routes.context {
            let value = match target.value {
                RouteValue::ParentId => &context.parent_id,
                RouteValue::ParentType => &context.parent_type,
                _ => &context.feature_id,
            };
            if let Some(value) = value {
                self.put_text(*target, value, &mut state);
            }
        }
        self.commit(state, out, report)
    }

    /// What a feature's `boundedBy`, whose start the reader has just
    /// returned, hands down to the elements in the feature; read up to its
    /// end.
    pub fn bounded_by_context(&self, reader: &mut GmlReader<'_>) -> crate::Result<ParseContext> {
        match self
            .geometry
            .parse_bounded_by_inherited(reader, &self.inherited)
        {
            Ok((_, inherited)) => Ok(inherited),
            Err(xeibe_geom::Error::Core(error)) => Err(error.into()),
            Err(_) => Ok(self.inherited.clone()),
        }
    }

    fn commit(
        &self,
        mut state: RowState,
        out: &mut LayerBatchBuilder,
        report: &mut ReadReport,
    ) -> crate::Result<FeatureOutcome> {
        let plan = self.plan;
        for warning in state.warnings.drain(..) {
            report.warn(warning);
        }
        let location = state.location.clone();
        let skip = |report: &mut ReadReport, error: crate::Error| {
            report.skipped.push((location.clone(), error.to_string()));
            Ok(FeatureOutcome::Skipped)
        };
        if let Some(message) = state.error.take() {
            let error = crate::Error::Feature {
                location: location.clone(),
                message,
            };
            // `NullGeometry` only helps with geometry errors.
            return match plan.on_feature_error {
                OnFeatureError::Skip => skip(report, error),
                OnFeatureError::Error | OnFeatureError::NullGeometry => Err(error),
            };
        }
        if let Some(message) = state.geometry_error.take() {
            let error = crate::Error::Feature {
                location: location.clone(),
                message,
            };
            match plan.on_feature_error {
                OnFeatureError::Error => return Err(error),
                OnFeatureError::Skip => return skip(report, error),
                // The geometry was never put, so it is null.
                OnFeatureError::NullGeometry => {}
            }
        }
        for (column, value) in plan.routes.columns.iter().zip(state.row.iter_mut()) {
            if !column.list {
                continue;
            }
            // One entry per occurrence of the anchor; null if it never occurred.
            let count = state.counts[column.anchor] as usize;
            match value {
                Value::List(items) => items.resize(count.max(items.len()), Value::Null),
                Value::Null if count > 0 => *value = Value::List(vec![Value::Null; count]),
                _ => {}
            }
        }
        for (column, value) in plan.routes.columns.iter().zip(&state.row) {
            let missing = match value {
                Value::Null => !column.nullable,
                Value::List(items) => {
                    !column.item_nullable && items.iter().any(|item| matches!(item, Value::Null))
                }
                _ => false,
            };
            if missing {
                let error = crate::Error::MissingValue {
                    location: location.clone(),
                    column: column.name.clone(),
                };
                return match plan.on_feature_error {
                    OnFeatureError::Skip => skip(report, error),
                    OnFeatureError::Error | OnFeatureError::NullGeometry => Err(error),
                };
            }
        }
        out.append_row(state.row)?;
        Ok(FeatureOutcome::Row)
    }

    // ---- elements -----------------------------------------------------------

    /// The start tag of an element `name` that `nodes` match: count the
    /// anchors among them, then put the element's name (`local-name()`) and
    /// attributes. Returns whether it is `xsi:nil`.
    fn start(
        &self,
        nodes: &[&RouteNode],
        name: &str,
        attrs: &Attributes<'_>,
        state: &mut RowState,
    ) -> bool {
        for node in nodes {
            if let Some(anchor) = node.anchor {
                state.counts[anchor] += 1;
            }
        }
        for node in nodes {
            for target in &node.targets {
                if target.value == RouteValue::LocalName {
                    self.put_text(*target, name, state);
                }
            }
        }
        let mut nil = false;
        let mut targets = std::mem::take(&mut state.targets);
        for (namespace, local, value) in attrs.iter_raw() {
            if namespace == Some(ns::XSI) {
                if local == "nil" {
                    nil = matches!(value.trim(), "true" | "1");
                }
                continue;
            }
            targets.clear();
            for node in nodes {
                node.attribute_targets(namespace, local, &mut targets);
            }
            if targets.is_empty() {
                continue;
            }
            let mut value = value.trim();
            if namespace == Some(ns::XLINK) && local == "href" && self.plan.strip_local_href_hash {
                value = value.strip_prefix('#').unwrap_or(value);
            }
            for target in &targets {
                self.put_text(*target, value, state);
            }
        }
        state.targets = targets;
        nil
    }

    /// The content of an element that `nodes` match, up to and including its
    /// end tag.
    fn content(
        &self,
        reader: &mut GmlReader<'_>,
        nodes: &[&RouteNode],
        opened: Opened,
        state: &mut RowState,
    ) -> crate::Result<()> {
        let Opened {
            depth,
            nil,
            content_start,
            array,
            template,
            href,
        } = opened;
        let targets = || nodes.iter().flat_map(|node| node.targets.iter().copied());
        if nil {
            // Null: whatever it holds is not read.
            return reader.skip_element().map_err(Into::into);
        }
        let whole = targets().find(|target| {
            matches!(
                target.value,
                RouteValue::Map | RouteValue::InnerText | RouteValue::BoundingBox
            )
        });
        if let Some(target) = whole {
            return self.whole(reader, target, depth, state);
        }
        let wants_text = targets().any(|target| target.value == RouteValue::Text);
        let wants_geometry = targets().any(|target| target.value == RouteValue::Geometry);
        let has_children = nodes.iter().any(|node| !node.is_leaf());
        if !wants_text && !wants_geometry && !has_children {
            return reader.skip_element().map_err(Into::into);
        }

        let mut text = String::new();
        let mut had_children = false;
        // The geometries of a geometry property: one, or several in an array
        // property (`gml:pointArrayProperty`, …); `None` once one failed.
        let mut parts: Option<Vec<Geometry>> = Some(Vec::new());
        let mut geometries = 0usize;
        loop {
            match reader.next_event()? {
                XmlEvent::Start { name, attrs } => {
                    had_children = true;
                    if wants_geometry && (name.is_gml() || name.is_gml_33()) {
                        geometries += 1;
                        if geometries > 1 && !array {
                            drop(attrs);
                            // A second value where the column holds one.
                            let column = geometry_targets(nodes).next().map(|target| target.column);
                            let name = column.map_or("", |column| {
                                self.plan.routes.columns[column].name.as_str()
                            });
                            state.fail(format!(
                                "column {name}: a second geometry in one property; only GML's array properties \
                                 (pointArrayProperty, …) hold several"
                            ));
                            reader.skip_element()?;
                            continue;
                        }
                        // The geometry element's own attributes (its
                        // `gml:id`), for the columns whose paths lead into it.
                        let mut matched = Vec::new();
                        for node in nodes {
                            node.matching_children(&name, &mut matched);
                        }
                        KeyFilter::attributes(&mut matched, &attrs);
                        if !matched.is_empty() {
                            self.start(&matched, &name.local, &attrs, state);
                        }
                        drop(attrs);
                        let part = self.geometry(reader, nodes, state, template)?;
                        parts = parts.zip(part).map(|(mut parts, part)| {
                            parts.push(part);
                            parts
                        });
                        continue;
                    }
                    let attrs = if wants_geometry
                        && name.ns.is_some()
                        && xeibe_geom::parse::is_implicit_geometry(&name)
                    {
                        // A CityGML implicit geometry: placed, read ahead;
                        // its parts may have columns of their own.
                        drop(attrs);
                        geometries += 1;
                        let part = self.implicit(reader, nodes, state)?;
                        parts = parts.zip(part).map(|(mut parts, part)| {
                            parts.push(part);
                            parts
                        });
                        reader.current_start().expect("the start tag just read").1
                    } else {
                        attrs
                    };
                    let mut matched = Vec::new();
                    for node in nodes {
                        node.matching_children(&name, &mut matched);
                    }
                    let attrs = if KeyFilter::attributes(&mut matched, &attrs) {
                        // A key below the element (CityGML 3.0's generic
                        // attribute names): read ahead.
                        drop(attrs);
                        KeyFilter::below(&mut matched, reader);
                        reader.current_start().expect("the start tag just read").1
                    } else {
                        attrs
                    };
                    if matched.is_empty() {
                        drop(attrs);
                        if depth == 0 && name.is_gml_named("boundedBy") && self.plan.has_geometry {
                            // The feature's envelope gives its geometries their srsName.
                            self.bounded_by_srs(reader, state)?;
                        } else {
                            reader.skip_element()?;
                        }
                        continue;
                    }
                    let nil = self.start(&matched, &name.local, &attrs, state);
                    let href = if geometry_targets(&matched).next().is_some() {
                        attrs
                            .iter_raw()
                            .find(|(namespace, local, _)| {
                                *namespace == Some(ns::XLINK) && *local == "href"
                            })
                            .map(|(_, _, value)| value.to_string())
                    } else {
                        None
                    };
                    drop(attrs);
                    let opened = Opened {
                        depth: depth + 1,
                        nil,
                        content_start: reader.position(),
                        array: xeibe_geom::parse::is_array_property(&name),
                        template: xeibe_geom::parse::is_implicit_template(&name),
                        href,
                    };
                    self.content(reader, &matched, opened, state)?;
                }
                XmlEvent::Text(t) => {
                    if wants_text {
                        text.push_str(&t);
                    }
                }
                XmlEvent::End { .. } => break,
                XmlEvent::Eof => return Err(unexpected_eof(reader).into()),
            }
        }
        if geometries == 0
            && let Some(href) = href.as_deref()
        {
            // A geometry property given only by reference: the geometry it
            // names in the feature, else (a link out of it) the link column.
            match state.refs.open_geometry(reader, href)? {
                Some(mut target) => {
                    let part = self.geometry(&mut target, nodes, state, template)?;
                    parts = parts.zip(part).map(|(mut parts, part)| {
                        parts.push(part);
                        parts
                    });
                }
                None if !has_href_column(nodes) => {
                    let column = geometry_targets(nodes).next().map(|target| target.column);
                    let name =
                        column.map_or("", |column| self.plan.routes.columns[column].name.as_str());
                    state.geometry_error.get_or_insert(format!(
                        "column {name}: geometry given by reference to {href:?}, which names no \
                         geometry of the feature, and the schema has no column for the link \
                         (path …/@href)"
                    ));
                }
                None => {}
            }
        }
        if let Some(mut parts) = parts.filter(|parts| !parts.is_empty()) {
            let geometry = if array {
                Geometry::from_parts(parts)
            } else {
                parts.remove(0)
            };
            self.put_geometry(nodes, geometry, state);
        }
        if wants_text {
            let raw = if had_children {
                Some(inner_raw(&reader.raw_since(content_start)))
            } else {
                None
            };
            for target in targets().filter(|target| target.value == RouteValue::Text) {
                self.text(target, &text, raw.as_deref(), state);
            }
        }
        Ok(())
    }

    /// An element's text into a `Text` target. A string column at an element
    /// with child elements takes its raw XML (`raw`).
    fn text(&self, target: Target, text: &str, raw: Option<&str>, state: &mut RowState) {
        let Item::Scalar(data_type) = &self.plan.routes.columns[target.column].item else {
            return;
        };
        let string = is_string(data_type);
        let value = match raw {
            Some(raw) if string => raw.trim(),
            _ => text.trim(),
        };
        if value.is_empty() && (self.plan.empty_as_null || !string) {
            return;
        }
        self.put_text(target, value, state);
    }

    /// A target that takes the element whole: a map, the text without its
    /// markup, or a box.
    fn whole(
        &self,
        reader: &mut GmlReader<'_>,
        target: Target,
        depth: usize,
        state: &mut RowState,
    ) -> crate::Result<()> {
        match target.value {
            RouteValue::Map => {
                let pairs = subtree_map(reader)?;
                if !pairs.is_empty() {
                    self.put(target.column, Value::Map(pairs), state);
                }
                Ok(())
            }
            RouteValue::BoundingBox => self.bounding_box(reader, target, depth, state),
            _ => {
                let text = inner_text(reader)?;
                self.text(target, &text, None, state);
                Ok(())
            }
        }
    }

    // ---- geometry -----------------------------------------------------------

    /// Parse the geometry element whose start the reader has just returned,
    /// inside a property that `nodes` match. `None` if it is a geometry error
    /// (recorded in `state`), or a CRS one of the columns can't take.
    ///
    /// An implicit geometry's template (`template`) is in local coordinates:
    /// it inherits no srsName, is never swapped and is not reprojected.
    fn geometry(
        &self,
        reader: &mut GmlReader<'_>,
        nodes: &[&RouteNode],
        state: &mut RowState,
        template: bool,
    ) -> crate::Result<Option<Geometry>> {
        let Some(axis) = self.geometry_axis(nodes) else {
            reader.skip_element()?;
            return Ok(None);
        };
        let context = if template {
            template_context(state.srs_dimension)
        } else {
            state.inherited()
        };
        let Some(parsed) = self.parse(reader, &context, axis, state)? else {
            return Ok(None);
        };
        match parsed.geometry {
            Some(geometry) if !template => {
                self.finish(nodes, geometry, parsed.srs_name.as_deref(), state)
            }
            geometry => Ok(geometry),
        }
    }

    /// The axis decisions of the first geometry column of `nodes`.
    fn geometry_axis(&self, nodes: &[&RouteNode]) -> Option<&AxisDecisions> {
        let columns = &self.plan.routes.columns;
        match geometry_targets(nodes)
            .next()
            .map(|target| &columns[target.column].item)
        {
            Some(Item::Geometry(_, axis)) => Some(&self.axis[*axis]),
            _ => None,
        }
    }

    /// Parse the geometry element whose start the reader has just returned,
    /// as written (swapped by the axis decision, not reprojected). `None`
    /// if it is a geometry error, which is recorded in `state`.
    fn parse(
        &self,
        reader: &mut GmlReader<'_>,
        context: &ParseContext,
        axis: &AxisDecisions,
        state: &mut RowState,
    ) -> crate::Result<Option<ParsedGeometry>> {
        match self
            .geometry
            .parse_in_feature(reader, context, axis, Some(&state.refs))
        {
            Ok(parsed) => {
                for warning in &parsed.warnings {
                    state.warnings.push(Warning::from_geometry(
                        warning.clone(),
                        Some(state.location.clone()),
                    ));
                }
                Ok(Some(parsed))
            }
            Err(xeibe_geom::Error::Core(error)) => Err(error.into()),
            Err(error) => {
                state.geometry_error.get_or_insert(error.to_string());
                Ok(None)
            }
        }
    }

    /// A geometry of srsName `srs_name` for the columns of `nodes`: a CRS
    /// one of them can't take is a geometry error; with `target_crs`, it is
    /// converted.
    fn finish(
        &self,
        nodes: &[&RouteNode],
        mut geometry: Geometry,
        srs_name: Option<&str>,
        state: &mut RowState,
    ) -> crate::Result<Option<Geometry>> {
        let columns = &self.plan.routes.columns;
        for target in geometry_targets(nodes) {
            if let Some(message) = self.other_crs(&columns[target.column], srs_name) {
                state.geometry_error.get_or_insert(message);
                return Ok(None);
            }
        }
        if let Some(conversions) = &self.plan.conversions
            && let Err(message) = conversions.convert(&mut geometry, srs_name)?
        {
            state.geometry_error.get_or_insert(message);
            return Ok(None);
        }
        Ok(Some(geometry))
    }

    /// The first geometry inside a property whose start the reader has just
    /// returned, read up to the property's end.
    fn first_geometry(
        &self,
        reader: &mut GmlReader<'_>,
        context: &ParseContext,
        axis: &AxisDecisions,
        state: &mut RowState,
    ) -> crate::Result<Option<ParsedGeometry>> {
        let mut parsed = None;
        let mut seen = false;
        loop {
            match reader.next_event()? {
                XmlEvent::Start { name, attrs } => {
                    drop(attrs);
                    if !seen && (name.is_gml() || name.is_gml_33()) {
                        seen = true;
                        parsed = self.parse(reader, context, axis, state)?;
                    } else {
                        reader.skip_element()?;
                    }
                }
                XmlEvent::Text(_) => {}
                XmlEvent::End { .. } => return Ok(parsed),
                XmlEvent::Eof => return Err(unexpected_eof(reader).into()),
            }
        }
    }

    /// A CityGML `ImplicitGeometry` whose start tag the reader has just
    /// returned, inside a property that `nodes` match: its template placed by
    /// its matrix at its reference point ([`crate::implicit`]). It is read
    /// with a second reader, so that the reader still reads its parts for
    /// their own columns. `None` if there is nothing to place: a geometry
    /// error (recorded in `state`), or a template that isn't found (a
    /// warning).
    fn implicit(
        &self,
        reader: &GmlReader<'_>,
        nodes: &[&RouteNode],
        state: &mut RowState,
    ) -> crate::Result<Option<Geometry>> {
        let Some(axis) = self.geometry_axis(nodes) else {
            return Ok(None);
        };
        let scope = reader.namespaces_in_scope();
        let context = scope.as_ref().unwrap_or(reader.context());
        let mut ahead = reader.reader_at(
            reader.origin_position(reader.last_start_position()),
            context,
        );
        ahead.next_event()?;
        let mut matrix = None;
        let mut template = None;
        let mut reference = None;
        loop {
            match ahead.next_event()? {
                XmlEvent::Start { name, attrs } => {
                    let href = attrs
                        .iter_raw()
                        .find(|(namespace, local, _)| {
                            *namespace == Some(ns::XLINK) && *local == "href"
                        })
                        .map(|(_, _, value)| value.to_string());
                    drop(attrs);
                    if xeibe_geom::parse::is_implicit_part(&name, "transformationMatrix") {
                        match parse_matrix(&inner_text(&mut ahead)?) {
                            Ok(parsed) => matrix = Some(parsed),
                            Err(message) => {
                                state.geometry_error.get_or_insert(message);
                                return Ok(None);
                            }
                        }
                    } else if name.ns.is_some() && xeibe_geom::parse::is_implicit_template(&name) {
                        template = match href {
                            Some(href) => {
                                ahead.skip_element()?;
                                self.referenced_template(&ahead, &href, axis, state)?
                            }
                            None => self.inline_template(&mut ahead, axis, state)?,
                        };
                    } else if xeibe_geom::parse::is_implicit_part(&name, "referencePoint") {
                        reference =
                            self.first_geometry(&mut ahead, &state.inherited(), axis, state)?;
                    } else {
                        ahead.skip_element()?;
                    }
                }
                XmlEvent::Text(_) => {}
                XmlEvent::End { .. } => break,
                XmlEvent::Eof => return Err(unexpected_eof(&ahead).into()),
            }
        }
        let Some(mut geometry) = template else {
            return Ok(None);
        };
        let (origin, swapped, srs_name) = match reference {
            Some(ParsedGeometry {
                geometry: Some(Geometry::Point(point)),
                swapped,
                srs_name,
                ..
            }) => (point.coord, swapped, srs_name),
            _ => (None, false, state.srs_name.clone()),
        };
        place(
            &mut geometry,
            &matrix.unwrap_or(IDENTITY),
            swapped,
            origin.as_deref(),
        );
        self.finish(nodes, geometry, srs_name.as_deref(), state)
    }

    /// The template an implicit geometry names by `href`: in the feature,
    /// else in the source's template table. A template not found is a
    /// warning.
    fn referenced_template(
        &self,
        reader: &GmlReader<'_>,
        href: &str,
        axis: &AxisDecisions,
        state: &mut RowState,
    ) -> crate::Result<Option<Geometry>> {
        let context = template_context(state.srs_dimension);
        if let Some(mut target) = state.refs.open_geometry(reader, href)? {
            return Ok(self
                .parse(&mut target, &context, axis, state)?
                .and_then(|parsed| parsed.geometry));
        }
        let href = href.trim();
        let id = href.strip_prefix('#').unwrap_or(href);
        let found = match &self.plan.templates {
            Some(templates) => templates.find(self.source, id),
            None => Err("the read keeps no template table".into()),
        };
        let template = match found {
            Ok(Some(template)) => template,
            Ok(None) => {
                self.template_warning(
                    state,
                    format!("implicit geometry template {href:?} not found in the source: no placed geometry"),
                );
                return Ok(None);
            }
            Err(message) => {
                self.template_warning(
                    state,
                    format!("implicit geometry template {href:?}: {message}"),
                );
                return Ok(None);
            }
        };
        match template.geometry(&|reader, context| self.parse_template(reader, context, axis)) {
            Ok(geometry) => Ok(Some(geometry.clone())),
            Err(message) => {
                state
                    .geometry_error
                    .get_or_insert(format!("implicit geometry template {href:?}: {message}"));
                Ok(None)
            }
        }
    }

    /// The template written inside an implicit geometry, whose property's
    /// start the reader has just returned, read up to the property's end.
    /// Taken from the source's template table when that has been made, so
    /// it isn't parsed twice.
    fn inline_template(
        &self,
        reader: &mut GmlReader<'_>,
        axis: &AxisDecisions,
        state: &mut RowState,
    ) -> crate::Result<Option<Geometry>> {
        let mut template = None;
        let mut seen = false;
        loop {
            match reader.next_event()? {
                XmlEvent::Start { name, attrs } => {
                    let id = gml_id(&attrs);
                    drop(attrs);
                    if seen || !(name.is_gml() || name.is_gml_33()) {
                        reader.skip_element()?;
                        continue;
                    }
                    seen = true;
                    let made = self
                        .plan
                        .templates
                        .as_ref()
                        .and_then(|templates| templates.made(self.source, id.as_deref()?));
                    let made = made.as_ref().map(|template| {
                        template
                            .geometry(&|reader, context| self.parse_template(reader, context, axis))
                    });
                    template = match made {
                        Some(Ok(geometry)) => {
                            reader.skip_element()?;
                            Some(geometry.clone())
                        }
                        _ => self
                            .parse(reader, &template_context(state.srs_dimension), axis, state)?
                            .and_then(|parsed| parsed.geometry),
                    };
                }
                XmlEvent::Text(_) => {}
                XmlEvent::End { .. } => return Ok(template),
                XmlEvent::Eof => return Err(unexpected_eof(reader).into()),
            }
        }
    }

    /// A template of the source's template table, from a reader that has
    /// just returned its start tag. References inside it are followed.
    fn parse_template(
        &self,
        reader: &mut GmlReader<'_>,
        context: &ParseContext,
        axis: &AxisDecisions,
    ) -> Result<Geometry, String> {
        let refs = FeatureRefs::new(reader);
        match self
            .geometry
            .parse_in_feature(reader, context, axis, Some(&refs))
        {
            Ok(parsed) => parsed.geometry.ok_or_else(|| "no geometry".to_string()),
            Err(error) => Err(error.to_string()),
        }
    }

    fn template_warning(&self, state: &mut RowState, message: String) {
        state.warnings.push(Warning {
            kind: WarningKind::ImplicitTemplate,
            location: Some(state.location.clone()),
            message,
        });
    }

    /// A property's geometry into each of its geometry columns, in the
    /// column's form; a kind or a Z value the column can't hold is a geometry
    /// error.
    fn put_geometry(&self, nodes: &[&RouteNode], geometry: Geometry, state: &mut RowState) {
        let columns = &self.plan.routes.columns;
        for target in geometry_targets(nodes) {
            let column = &columns[target.column];
            let Item::Geometry(spec, _) = &column.item else {
                continue;
            };
            match spec.prepare(geometry.clone()) {
                Ok(geometry) => self.put(target.column, Value::Geometry(geometry), state),
                Err(geometry) => {
                    state.geometry_error.get_or_insert(format!(
                        "column {}: a {:?}{} doesn't fit {}",
                        column.name,
                        geometry.kind(),
                        if geometry.dim() == Some(xeibe_geom::Dim::Xyz) {
                            " with Z"
                        } else {
                            ""
                        },
                        spec.describe()
                    ));
                }
            }
        }
    }

    /// A column has one CRS: a geometry whose srsName resolves to another one
    /// is a geometry error (`docs/geometry.md`, "CRS metadata"). Spellings of
    /// one CRS are the same; unknown srsNames are compared trimmed and
    /// ignoring case. With
    /// `crs_override`, the CRS doesn't come from the data; with
    /// `target_crs`, every geometry is converted to the column's CRS.
    fn other_crs(
        &self,
        column: &crate::route::ColumnPlan,
        srs_name: Option<&str>,
    ) -> Option<String> {
        if self.plan.geometry.crs_override.is_some() || self.plan.conversions.is_some() {
            return None;
        }
        let (Some(column_srs), Some(srs_name)) = (column.srs_name.as_deref(), srs_name) else {
            return None;
        };
        if column_srs == srs_name {
            return None;
        }
        let crs = |srs: &str| match SrsName::parse(srs).crs {
            Some(crs) => crs.authority_code(),
            None => srs.trim().to_lowercase(),
        };
        (crs(column_srs) != crs(srs_name)).then(|| {
            format!(
                "column {}: srsName {srs_name:?} is another CRS than the column's ({column_srs:?})",
                column.name
            )
        })
    }

    /// A `boundedBy` routed to a box column.
    fn bounding_box(
        &self,
        reader: &mut GmlReader<'_>,
        target: Target,
        depth: usize,
        state: &mut RowState,
    ) -> crate::Result<()> {
        let context = state.inherited();
        match self.geometry.parse_bounded_by_inherited(reader, &context) {
            Ok((Some(mut envelope), inherited)) => {
                if depth == 0 {
                    state.bounded_by(inherited);
                }
                if let Item::Box(axis) = &self.plan.routes.columns[target.column].item
                    && self.axis[*axis]
                        .resolve(envelope.srs_name.as_deref(), Dialect::Gml3)
                        .swap
                {
                    for corner in [&mut envelope.lower, &mut envelope.upper] {
                        if corner.len() >= 2 {
                            corner.swap(0, 1);
                        }
                    }
                }
                if let Some(conversions) = &self.plan.conversions
                    && let Err(message) = conversions.convert_envelope(&mut envelope)?
                {
                    state.geometry_error.get_or_insert(message);
                    return Ok(());
                }
                self.put(target.column, Value::Box(envelope), state);
                Ok(())
            }
            Ok((None, _)) => Ok(()),
            Err(xeibe_geom::Error::Core(error)) => Err(error.into()),
            Err(error) => {
                state.geometry_error.get_or_insert(error.to_string());
                Ok(())
            }
        }
    }

    /// Read a feature's `boundedBy` only for what it hands down.
    fn bounded_by_srs(
        &self,
        reader: &mut GmlReader<'_>,
        state: &mut RowState,
    ) -> crate::Result<()> {
        match self
            .geometry
            .parse_bounded_by_inherited(reader, &state.inherited())
        {
            Ok((_, inherited)) => {
                state.bounded_by(inherited);
                Ok(())
            }
            Err(xeibe_geom::Error::Core(error)) => Err(error.into()),
            // An envelope that can't be read gives no srsName; the geometries
            // may have their own.
            Err(_) => Ok(()),
        }
    }

    // ---- values -------------------------------------------------------------

    /// Parse `text` as the column's type and put it.
    fn put_text(&self, target: Target, text: &str, state: &mut RowState) {
        let column = &self.plan.routes.columns[target.column];
        let Item::Scalar(data_type) = &column.item else {
            return;
        };
        if text.is_empty() && (self.plan.empty_as_null || !is_string(data_type)) {
            return;
        }
        match parse_scalar(data_type, text) {
            Some(scalar) => self.put(target.column, Value::Scalar(scalar), state),
            None => state.fail(format!(
                "column {}: {text:?} is not a valid {data_type}",
                column.name
            )),
        }
    }

    /// Put a value into its column: a scalar column takes one value per
    /// feature, a list column one per occurrence of its anchor.
    fn put(&self, column: usize, value: Value, state: &mut RowState) {
        let plan = &self.plan.routes.columns[column];
        let slot = &mut state.row[column];
        if !plan.list {
            if matches!(slot, Value::Null) {
                *slot = value;
            } else {
                state.fail(format!(
                    "column {}: a second value, but the column holds one per feature",
                    plan.name
                ));
            }
            return;
        }
        // The anchor is on the value's path, so it has occurred at least once.
        let count = (state.counts[plan.anchor] as usize).max(1);
        if !matches!(slot, Value::List(_)) {
            *slot = Value::List(Vec::new());
        }
        let Value::List(items) = slot else {
            unreachable!("just made a list")
        };
        if items.len() >= count {
            state.fail(format!(
                "column {}: a second value within one occurrence of the list's anchor",
                plan.name
            ));
            return;
        }
        items.resize(count - 1, Value::Null);
        items.push(value);
    }
}

/// A `transformationMatrix` that changes nothing, for an implicit geometry
/// without one.
const IDENTITY: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Some node takes the element's `xlink:href`.
fn has_href_column(nodes: &[&RouteNode]) -> bool {
    let mut targets = Vec::new();
    for node in nodes {
        node.attribute_targets(Some(ns::XLINK), "href", &mut targets);
    }
    !targets.is_empty()
}

fn geometry_targets<'n>(nodes: &'n [&RouteNode]) -> impl Iterator<Item = Target> + 'n {
    nodes
        .iter()
        .flat_map(|node| node.targets.iter().copied())
        .filter(|target| target.value == RouteValue::Geometry)
}

fn is_string(data_type: &arrow_schema::DataType) -> bool {
    use arrow_schema::DataType;
    matches!(
        data_type,
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View
    )
}

/// An element's raw XML (from its content to its end tag) without the end tag.
fn inner_raw(raw: &str) -> String {
    match raw.rfind("</") {
        Some(end) => raw[..end].to_string(),
        None => raw.to_string(),
    }
}

/// All text of a subtree, markup removed.
fn inner_text(reader: &mut GmlReader<'_>) -> crate::Result<String> {
    let mut text = String::new();
    let mut depth = 0usize;
    loop {
        match reader.next_event()? {
            XmlEvent::Start { .. } => depth += 1,
            XmlEvent::Text(t) => text.push_str(&t),
            XmlEvent::End { .. } => {
                if depth == 0 {
                    return Ok(text);
                }
                depth -= 1;
            }
            XmlEvent::Eof => return Err(unexpected_eof(reader).into()),
        }
    }
}

/// A subtree as `path → text` (attributes as `path/@name`), paths relative
/// to the element.
fn subtree_map(reader: &mut GmlReader<'_>) -> crate::Result<Vec<(String, String)>> {
    let mut pairs = Vec::new();
    let mut stack: Vec<(String, String)> = vec![(String::new(), String::new())];
    loop {
        match reader.next_event()? {
            XmlEvent::Start { name, attrs } => {
                let path = join_path(&stack.last().expect("inside the element").0, &name);
                for (_, local, value) in attrs.iter_raw() {
                    pairs.push((format!("{path}/@{local}"), value.into_owned()));
                }
                stack.push((path, String::new()));
            }
            XmlEvent::Text(t) => stack.last_mut().expect("inside the element").1.push_str(&t),
            XmlEvent::End { .. } => {
                let (path, text) = stack.pop().expect("inside the element");
                let text = text.trim();
                if !text.is_empty() {
                    let path = if path.is_empty() {
                        "#text".to_string()
                    } else {
                        path
                    };
                    pairs.push((path, text.to_string()));
                }
                if stack.is_empty() {
                    return Ok(pairs);
                }
            }
            XmlEvent::Eof => return Err(unexpected_eof(reader).into()),
        }
    }
}

/// `parent/child`, or `child` at the top.
fn join_path(parent: &str, child: &QName) -> String {
    if parent.is_empty() {
        child.local.to_string()
    } else {
        format!("{parent}/{}", child.local)
    }
}

fn unexpected_eof(reader: &GmlReader<'_>) -> xeibe_core::Error {
    xeibe_core::Error::Xml {
        location: reader.location(),
        message: "unexpected end of chunk inside a feature".into(),
    }
}
