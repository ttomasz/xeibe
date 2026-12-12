//! Thin layer over `quick-xml` with namespace resolution and DTD rejection.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use quick_xml::events::{BytesRef, Event};
use quick_xml::name::{Namespace, NamespaceResolver, PrefixDeclaration, ResolveResult};

use crate::{Location, NamespaceContext, QName, SourceId};

/// Events delivered to GML consumers (scan, geometry parser, feature builder).
///
/// Empty elements (`<a/>`) produce a `Start` and an `End`. Comments,
/// processing instructions and the XML declaration are skipped.
#[derive(Debug)]
pub enum XmlEvent<'a> {
    Start {
        name: QName,
        attrs: Attributes<'a>,
    },
    End {
        name: QName,
    },
    /// Unescaped text, including CDATA content. Adjacent text, CDATA sections
    /// and entity references are merged into one event.
    Text(Cow<'a, str>),
    Eof,
}

/// Attributes of a start tag, resolved to [`QName`]s lazily.
///
/// Namespace declarations (`xmlns`, `xmlns:*`) are not attributes. An
/// unprefixed attribute is in no namespace.
#[derive(Debug)]
pub struct Attributes<'a> {
    raw: quick_xml::events::attributes::Attributes<'a>,
    resolver: &'a NamespaceResolver,
}

impl<'a> Attributes<'a> {
    pub fn get(&self, name: &QName) -> Option<Cow<'a, str>> {
        self.iter_raw()
            .find(|(ns, local, _)| *local == &*name.local && *ns == name.ns.as_deref())
            .map(|(_, _, value)| value)
    }

    pub fn iter(&self) -> impl Iterator<Item = (QName, Cow<'a, str>)> + '_ {
        self.iter_raw()
            .map(|(ns, local, value)| (QName::new(ns, local), value))
    }

    /// The namespace declarations of the tag: `(prefix, uri)`, `None` for the
    /// default namespace.
    pub fn namespace_declarations(&self) -> impl Iterator<Item = (Option<&'a str>, &'a str)> + '_ {
        let mut raw = self.raw.clone();
        raw.with_checks(false);
        raw.filter_map(|attr| {
            let attr = attr.ok()?;
            let prefix = match attr.key.as_namespace_binding()? {
                PrefixDeclaration::Default => None,
                PrefixDeclaration::Named(prefix) => Some(prefix),
            };
            let Cow::Borrowed(uri) = attr.value else {
                return None;
            };
            Some((prefix, uri))
        })
    }

    /// `(namespace, local name, unescaped value)` without allocating names.
    /// Malformed attributes and attributes with an undeclared prefix are
    /// skipped; values that fail to unescape are returned raw.
    pub fn iter_raw(&self) -> impl Iterator<Item = (Option<&'a str>, &'a str, Cow<'a, str>)> + '_ {
        let mut raw = self.raw.clone();
        raw.with_checks(false);
        raw.filter_map(move |attr| {
            let attr = attr.ok()?;
            if attr.key.as_namespace_binding().is_some() {
                return None;
            }
            let (resolved, local) = self.resolver.resolve_attribute(attr.key);
            let ns = match resolved {
                ResolveResult::Unbound => None,
                ResolveResult::Bound(Namespace(ns)) => Some(ns),
                ResolveResult::Unknown(_) => return None,
            };
            let value = match quick_xml::escape::unescape(&attr.value) {
                Ok(Cow::Borrowed(_)) | Err(_) => attr.value,
                Ok(Cow::Owned(unescaped)) => Cow::Owned(unescaped),
            };
            Some((ns, local.into_inner(), value))
        })
    }
}

/// One step of [`GmlReader::skim`]: a start or an end tag, with what an
/// index of a feature's ids needs and nothing more.
#[derive(Debug)]
pub enum Skim<'a> {
    Start {
        /// Where the start tag begins in the buffer the reader was made for
        /// ([`GmlReader::origin_position`]).
        position: usize,
        /// Its `gml:id` (GML 3.1 or 3.2), trimmed.
        id: Option<Cow<'a, str>>,
        /// Its namespace declarations: `(prefix, uri)`, `None` for the
        /// default namespace.
        declarations: Vec<(Option<&'a str>, &'a str)>,
    },
    End,
    Eof,
}

/// Namespace-aware pull reader over a UTF-8 buffer (one chunk or one document).
///
/// DTDs are rejected ([`crate::Error::DtdNotSupported`]) and only the
/// predefined entities and character references are expanded.
pub struct GmlReader<'a> {
    inner: quick_xml::NsReader<&'a [u8]>,
    base_offset: u64,
    /// A chunk's features, for stream offsets ([`Self::with_chunk`]).
    feature_offsets: &'a [crate::FeatureOffset],
    buf: &'a [u8],
    /// The buffer `buf` is a tail of ([`Self::reader_at`]), and where `buf`
    /// begins in it. Offsets in the stream are counted in `origin`.
    origin: &'a [u8],
    origin_offset: usize,
    /// The namespace bindings from outside the buffer.
    context: NamespaceContext,
    source: SourceId,
    /// An event read ahead while merging text, with its start position.
    pending: Option<(Event<'a>, u64)>,
    /// Buffer position of the last `Start` returned, for [`Self::capture_element`].
    last_start: u64,
    /// Name, tag text and raw name length of the last `Start` returned, for
    /// [`Self::current_start`].
    last_start_tag: Option<(QName, &'a str, usize)>,
    /// Interned names: `"{ns}\0local"` → name, so repeated elements share
    /// `Arc`s. Shared with the readers [`Self::reader_at`] makes, which read
    /// the same elements again (a geometry given by reference, a feature's id
    /// index): their names are found instead of allocated anew.
    names: Rc<RefCell<HashMap<String, QName>>>,
    /// Names of the open elements, so an end tag needs no lookup.
    open: Vec<QName>,
    scratch: String,
}

/// Bound on the name cache, against documents with unbounded distinct names.
const NAME_CACHE_LIMIT: usize = 4096;

impl<'a> GmlReader<'a> {
    /// `context` holds namespace declarations inherited from outside the buffer.
    pub fn new(buf: &'a [u8], context: &NamespaceContext, base_offset: u64) -> Self {
        let mut inner = quick_xml::NsReader::from_reader(buf);
        let config = inner.config_mut();
        config.expand_empty_elements = true;
        config.check_end_names = true;
        config.trim_text_start = false;
        config.trim_text_end = false;
        let resolver = inner.resolver_mut();
        resolver.set_max_namespace_bindings(usize::MAX);
        for (prefix, uri) in context.iter() {
            let prefix = match prefix {
                Some(prefix) => PrefixDeclaration::Named(prefix),
                None => PrefixDeclaration::Default,
            };
            // Only `xml`/`xmlns` misuse fails here; such a binding is ignored.
            let _ = resolver.add(prefix, Namespace(uri));
        }
        Self {
            inner,
            base_offset,
            feature_offsets: &[],
            buf,
            origin: buf,
            origin_offset: 0,
            context: context.clone(),
            source: SourceId(0),
            pending: None,
            last_start: 0,
            last_start_tag: None,
            names: Rc::default(),
            open: Vec::new(),
            scratch: String::new(),
        }
    }

    /// Set the source reported in [`Self::location`] (default `SourceId(0)`).
    pub fn with_source(mut self, source: SourceId) -> Self {
        self.source = source;
        self
    }

    /// A reader of a chunk's features: its locations are in the source's
    /// decoded stream, though the chunk leaves out what was between its
    /// features.
    pub fn for_chunk(chunk: &'a crate::FeatureChunk) -> Self {
        let mut reader =
            Self::new(&chunk.bytes, &chunk.namespaces, chunk.byte_offset).with_source(chunk.source);
        reader.feature_offsets = &chunk.feature_offsets;
        reader
    }

    /// The namespace bindings from outside the buffer, as given to [`Self::new`].
    pub fn context(&self) -> &NamespaceContext {
        &self.context
    }

    /// The namespace bindings in scope after the last event: right after a
    /// `Start`, the ones of the element's content. `None` if they are
    /// [`Self::context`]'s (no declaration inside the buffer is in scope),
    /// which is the usual case at a feature's start and costs nothing.
    pub fn namespaces_in_scope(&self) -> Option<NamespaceContext> {
        let resolver = self.inner.resolver();
        // Every binding of `context` is declared once, at construction; any
        // further one was declared inside the buffer and is still in scope.
        // (The upper bound is the number of raw bindings, overridden or not.)
        let (_, declared) = resolver.bindings().size_hint();
        if declared == Some(self.context.iter().count()) {
            return None;
        }
        let mut context = NamespaceContext::new();
        for (prefix, Namespace(uri)) in resolver.bindings() {
            let prefix = match prefix {
                PrefixDeclaration::Named(prefix) => Some(prefix),
                PrefixDeclaration::Default => None,
            };
            context.declare(prefix, uri);
        }
        Some(context)
    }

    /// A buffer position as a position in the buffer the reader was made
    /// for: they differ in a reader made by [`Self::reader_at`].
    pub fn origin_position(&self, position: usize) -> usize {
        self.origin_offset + position
    }

    /// A second reader of the same buffer, from `origin_position` (where a
    /// start tag begins, see [`Self::origin_position`]) to the buffer's end,
    /// with `context`'s namespace bindings in scope. Its locations are in
    /// the same stream as this reader's.
    pub fn reader_at(&self, origin_position: usize, context: &NamespaceContext) -> GmlReader<'a> {
        let position = origin_position.min(self.origin.len());
        let mut reader = GmlReader::new(&self.origin[position..], context, self.base_offset)
            .with_source(self.source);
        reader.feature_offsets = self.feature_offsets;
        reader.origin = self.origin;
        reader.origin_offset = position;
        reader.names = Rc::clone(&self.names);
        reader
    }

    /// The decoded stream's offset of a buffer position (see
    /// [`Self::last_start_position`] and [`Self::position`]).
    pub fn stream_offset(&self, position: usize) -> u64 {
        crate::chunk::stream_offset(
            self.feature_offsets,
            self.base_offset,
            self.origin_offset + position,
        )
    }

    pub fn next_event(&mut self) -> crate::Result<XmlEvent<'_>> {
        loop {
            let (event, start) = self.read_raw()?;
            match event {
                Event::Start(start_tag) => {
                    self.last_start = start;
                    let name = self.resolve_element(start_tag.name())?;
                    // `raw` must borrow the input, not the event, so the
                    // attributes are read from the buffer.
                    let tag = self.tag_text(start);
                    let name_len = start_tag.name().as_ref().len();
                    self.last_start_tag = Some((name.clone(), tag, name_len));
                    self.open.push(name.clone());
                    return Ok(XmlEvent::Start {
                        name,
                        attrs: Attributes {
                            raw: quick_xml::events::attributes::Attributes::new(tag, name_len),
                            resolver: self.inner.resolver(),
                        },
                    });
                }
                Event::End(end) => {
                    // quick-xml checks that the end tag matches its start tag.
                    let name = match self.open.pop() {
                        Some(name) => name,
                        None => self.resolve_element(end.name())?,
                    };
                    return Ok(XmlEvent::End { name });
                }
                Event::Text(text) => {
                    let first = text.xml10_content();
                    return self.merge_text(first).map(XmlEvent::Text);
                }
                Event::CData(cdata) => {
                    let first = cdata.xml10_content();
                    return self.merge_text(first).map(XmlEvent::Text);
                }
                Event::GeneralRef(reference) => {
                    let first = Cow::Owned(self.expand_reference(&reference, start)?);
                    return self.merge_text(first).map(XmlEvent::Text);
                }
                Event::DocType(_) => {
                    return Err(crate::Error::DtdNotSupported(self.location_at(start)));
                }
                Event::Empty(_) => unreachable!("empty elements are expanded"),
                Event::Comment(_) | Event::PI(_) | Event::Decl(_) => continue,
                Event::Eof => return Ok(XmlEvent::Eof),
            }
        }
    }

    /// Skip the current element and its subtree without resolving names.
    ///
    /// Call it right after the element's `Start`, or anywhere in its content;
    /// the next event is whatever follows the element's end tag.
    pub fn skip_element(&mut self) -> crate::Result<()> {
        let mut depth = 0usize;
        loop {
            let (event, start) = self.read_raw()?;
            match event {
                Event::Start(_) => depth += 1,
                Event::End(_) => {
                    if depth == 0 {
                        self.open.pop();
                        return Ok(());
                    }
                    depth -= 1;
                }
                Event::DocType(_) => {
                    return Err(crate::Error::DtdNotSupported(self.location_at(start)));
                }
                Event::Eof => {
                    return Err(self.xml_error(start, "unexpected end of input inside an element"));
                }
                _ => {}
            }
        }
    }

    /// The next start or end tag. Text, comments and the like are passed
    /// over without being collected or unescaped, element names are not
    /// resolved, and of the attributes only a `gml:id` and namespace
    /// declarations are looked at: what indexing the ids of a feature
    /// (`xeibe_geom::refs`) needs, which reads every tag of it. Don't mix it
    /// with [`Self::next_event`] on one reader.
    pub fn skim(&mut self) -> crate::Result<Skim<'a>> {
        loop {
            let (event, start) = self.read_raw()?;
            match event {
                Event::Start(tag) => {
                    let mut id = None;
                    let mut declarations = Vec::new();
                    // From the buffer, not the event, so that values outlive it.
                    let name_len = tag.name().as_ref().len();
                    let mut attributes = quick_xml::events::attributes::Attributes::new(
                        self.tag_text(start),
                        name_len,
                    );
                    attributes.with_checks(false);
                    for attribute in attributes.flatten() {
                        if let Some(binding) = attribute.key.as_namespace_binding() {
                            let prefix = match binding {
                                PrefixDeclaration::Default => None,
                                PrefixDeclaration::Named(prefix) => Some(prefix),
                            };
                            if let Cow::Borrowed(uri) = attribute.value {
                                declarations.push((prefix, uri));
                            }
                            continue;
                        }
                        if attribute.key.local_name().as_ref() != "id" {
                            continue;
                        }
                        let (resolved, _) = self.inner.resolver().resolve_attribute(attribute.key);
                        let gml = matches!(
                            resolved,
                            ResolveResult::Bound(Namespace(uri))
                                if uri == crate::ns::GML || uri == crate::ns::GML_32
                        );
                        if gml {
                            let value = match attribute.value {
                                Cow::Borrowed(value) => Cow::Borrowed(value.trim()),
                                Cow::Owned(value) => Cow::Owned(value.trim().to_string()),
                            };
                            id = Some(if value.contains('&') {
                                match quick_xml::escape::unescape(&value) {
                                    Ok(unescaped) => Cow::Owned(unescaped.into_owned()),
                                    Err(_) => value,
                                }
                            } else {
                                value
                            });
                        }
                    }
                    return Ok(Skim::Start {
                        position: self.origin_offset + start as usize,
                        id,
                        declarations,
                    });
                }
                Event::End(_) => return Ok(Skim::End),
                Event::Eof => return Ok(Skim::Eof),
                Event::DocType(_) => {
                    return Err(crate::Error::DtdNotSupported(self.location_at(start)));
                }
                _ => {}
            }
        }
    }

    /// Return the raw XML of the current element's subtree (for `RawXml` columns).
    ///
    /// Call it right after the element's `Start`. The result runs from the
    /// start tag to the end tag, as written; namespace declarations inherited
    /// from ancestors are not added.
    pub fn capture_element(&mut self) -> crate::Result<String> {
        let start = self.last_start_position();
        self.skip_element()?;
        Ok(self.raw_since(start))
    }

    /// Name and attributes of the last `Start` returned by [`Self::next_event`].
    ///
    /// For consumers handed the reader right after a start tag whose event
    /// the caller has already taken (the geometry parser, for example). Only
    /// meaningful until the next event is read: the namespace scope is the
    /// element's own only until then.
    pub fn current_start(&self) -> Option<(QName, Attributes<'_>)> {
        let (name, tag, name_len) = self.last_start_tag.as_ref()?;
        let attrs = Attributes {
            raw: quick_xml::events::attributes::Attributes::new(tag, *name_len),
            resolver: self.inner.resolver(),
        };
        Some((name.clone(), attrs))
    }

    /// Buffer position where the last `Start` returned begins; pass it to
    /// [`Self::raw_since`] later to get the element's raw XML.
    pub fn last_start_position(&self) -> usize {
        self.last_start as usize
    }

    /// The current buffer position: after the last event returned. Right
    /// after a `Start`, where the element's content begins.
    pub fn position(&self) -> usize {
        self.inner.buffer_position() as usize
    }

    /// The raw XML from `position` (see [`Self::last_start_position`] and
    /// [`Self::position`]) to the current position, as written.
    pub fn raw_since(&self, position: usize) -> String {
        let end = self.inner.buffer_position() as usize;
        let raw = &self.buf[position.min(end)..end];
        String::from_utf8_lossy(raw).into_owned()
    }

    pub fn location(&self) -> Location {
        self.location_at(self.inner.buffer_position())
    }

    fn location_at(&self, position: u64) -> Location {
        Location {
            source: self.source,
            byte_offset: self.stream_offset(position as usize),
            feature_seq: None,
            gml_id: None,
        }
    }

    fn xml_error(&self, position: u64, message: impl Into<String>) -> crate::Error {
        crate::Error::Xml {
            location: self.location_at(position),
            message: message.into(),
        }
    }

    /// The next raw event (the read-ahead one first) and its start position.
    fn read_raw(&mut self) -> crate::Result<(Event<'a>, u64)> {
        if let Some(pending) = self.pending.take() {
            return Ok(pending);
        }
        let start = self.inner.buffer_position();
        match self.inner.read_event() {
            Ok(event) => Ok((event, start)),
            Err(error) => Err(self.xml_error(self.inner.error_position(), error.to_string())),
        }
    }

    /// Append the text, CDATA and references that follow `first`.
    fn merge_text(&mut self, first: Cow<'a, str>) -> crate::Result<Cow<'a, str>> {
        let mut text = first;
        loop {
            let (event, start) = self.read_raw()?;
            match event {
                Event::Text(more) => text.to_mut().push_str(&more.xml10_content()),
                Event::CData(more) => text.to_mut().push_str(&more.xml10_content()),
                Event::GeneralRef(reference) => {
                    let expanded = self.expand_reference(&reference, start)?;
                    text.to_mut().push_str(&expanded);
                }
                Event::Comment(_) | Event::PI(_) => {}
                other => {
                    self.pending = Some((other, start));
                    return Ok(text);
                }
            }
        }
    }

    /// Character references and the five predefined entities; anything else
    /// is an error (no DTD, so no other entity can be defined).
    fn expand_reference(&self, reference: &BytesRef<'_>, start: u64) -> crate::Result<String> {
        match reference.resolve_char_ref() {
            Ok(Some(c)) => return Ok(c.to_string()),
            Ok(None) => {}
            Err(error) => return Err(self.xml_error(start, error.to_string())),
        }
        let name: &str = reference;
        let expanded = match name {
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\"",
            "apos" => "'",
            _ => return Err(self.xml_error(start, format!("undefined entity &{name};"))),
        };
        Ok(expanded.to_string())
    }

    /// The text between `<` and `>` of the tag starting at `start`.
    fn tag_text(&self, start: u64) -> &'a str {
        let buf: &'a [u8] = self.buf;
        let end = self.inner.buffer_position() as usize;
        let start = start as usize + 1;
        let mut tag = &buf[start.min(end)..end];
        tag = tag.strip_suffix(b">").unwrap_or(tag);
        tag = tag.strip_suffix(b"/").unwrap_or(tag);
        // quick-xml already checked that the tag is UTF-8.
        std::str::from_utf8(tag).unwrap_or_default()
    }

    fn resolve_element(&mut self, name: quick_xml::name::QName<'_>) -> crate::Result<QName> {
        let (resolved, local) = self.inner.resolver().resolve_element(name);
        let ns = match resolved {
            ResolveResult::Unbound => None,
            ResolveResult::Bound(Namespace(ns)) => Some(ns),
            ResolveResult::Unknown(prefix) => {
                let message = format!(
                    "undeclared namespace prefix `{prefix}` in <{}>",
                    name.as_ref()
                );
                return Err(self.xml_error(self.inner.buffer_position(), message));
            }
        };
        let local = local.into_inner();
        self.scratch.clear();
        if let Some(ns) = ns {
            self.scratch.push_str(ns);
        }
        self.scratch.push('\0');
        self.scratch.push_str(local);
        let mut names = self.names.borrow_mut();
        if let Some(name) = names.get(self.scratch.as_str()) {
            return Ok(name.clone());
        }
        let qname = QName::new(ns, local);
        if names.len() >= NAME_CACHE_LIMIT {
            names.clear();
        }
        names.insert(self.scratch.clone(), qname.clone());
        Ok(qname)
    }
}
