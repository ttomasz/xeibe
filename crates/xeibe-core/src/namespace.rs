//! Namespace handling. Elements are matched by namespace URI, never by prefix.

use std::sync::Arc;

use crate::QName;

/// Well-known namespace URIs.
pub mod ns {
    /// GML 2.x and 3.0/3.1 share this namespace.
    pub const GML: &str = "http://www.opengis.net/gml";
    pub const GML_32: &str = "http://www.opengis.net/gml/3.2";
    /// GML 3.3 compact encodings (`gmlce:SimplePolygon`, …).
    pub const GML_33_CE: &str = "http://www.opengis.net/gml/3.3/ce";
    /// GML 3.3 triangulated irregular networks (`gmltin:TIN`, …).
    pub const GML_33_TIN: &str = "http://www.opengis.net/gml/3.3/tin";
    /// GML 3.3 referenceable grids (`gmlrgrid:ReferenceableGridByArray`, …).
    pub const GML_33_RGRID: &str = "http://www.opengis.net/gml/3.3/rgrid";
    /// Every GML 3.3 namespace (OGC 10-129r1 Table 1, with the `exr` spelling
    /// of its schema). GML 3.3 extends GML 3.2: the core stays in
    /// [`GML_32`], these hold the additions.
    pub const GML_33: &[&str] = &[
        GML_33_CE,
        GML_33_TIN,
        GML_33_RGRID,
        "http://www.opengis.net/gml/3.3/xbt",
        "http://www.opengis.net/gml/3.3/lr",
        "http://www.opengis.net/gml/3.3/lrtr",
        "http://www.opengis.net/gml/3.3/lro",
        "http://www.opengis.net/gml/3.3/lrov",
        "http://www.opengis.net/gml/3.3/exr",
    ];
    pub const XLINK: &str = "http://www.w3.org/1999/xlink";
    pub const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
    pub const WFS: &str = "http://www.opengis.net/wfs";
    pub const WFS_20: &str = "http://www.opengis.net/wfs/2.0";
    pub const OWS: &str = "http://www.opengis.net/ows";
    pub const OWS_11: &str = "http://www.opengis.net/ows/1.1";
    pub const OGC: &str = "http://www.opengis.net/ogc";
    pub const FES_20: &str = "http://www.opengis.net/fes/2.0";
    /// CityGML's core modules, whose `CityModel` holds its features in
    /// `cityObjectMember`.
    pub const CITYGML_CORE: [&str; 3] = [
        "http://www.opengis.net/citygml/1.0",
        "http://www.opengis.net/citygml/2.0",
        "http://www.opengis.net/citygml/3.0",
    ];
    /// CityGML 1.0 and 2.0's appearance modules (3.0's `appearanceMember`
    /// is in the core).
    pub const CITYGML_APPEARANCE: [&str; 2] = [
        "http://www.opengis.net/citygml/appearance/1.0",
        "http://www.opengis.net/citygml/appearance/2.0",
    ];
    /// CityGML's generics modules (generic attributes), 1.0, 2.0 and 3.0.
    pub const CITYGML_GENERICS: [&str; 3] = [
        "http://www.opengis.net/citygml/generics/1.0",
        "http://www.opengis.net/citygml/generics/2.0",
        "http://www.opengis.net/citygml/generics/3.0",
    ];
    /// IndoorGML's core module: 1.0.0, 1.0.1–1.0.3, 1.1 (the 1.0.0 schemas
    /// had another URI pattern, which 1.0.1 changed).
    pub const INDOORGML_CORE: [&str; 3] = [
        "http://www.opengis.net/indoorgml/core/1.0",
        "http://www.opengis.net/indoorgml/1.0/core",
        "http://www.opengis.net/indoorgml/1.1/core",
    ];
    /// IndoorGML's navigation module, the same versions.
    pub const INDOORGML_NAVIGATION: [&str; 3] = [
        "http://www.opengis.net/indoorgml/navigation/1.0",
        "http://www.opengis.net/indoorgml/1.0/navigation",
        "http://www.opengis.net/indoorgml/1.1/navigation",
    ];
    /// Presence on the root element marks FME-produced GML (axis-order quirk).
    pub const FME: &str = "http://www.safe.com/gml/fme";
}

/// Namespace declarations in scope at some point of the document.
///
/// The splitter records the declarations of the root element and of the
/// ancestors of the feature container once; every chunk carries an `Arc` to
/// it so it can be parsed on its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamespaceContext {
    /// `(prefix, uri)`; `None` prefix is the default namespace. Each prefix
    /// appears once.
    bindings: Vec<(Option<Arc<str>>, Arc<str>)>,
}

impl NamespaceContext {
    pub fn new() -> Self {
        Self::default()
    }

    /// Bind `prefix` (`None`: the default namespace) to `uri`, replacing an
    /// earlier binding of the same prefix.
    pub fn declare(&mut self, prefix: Option<&str>, uri: &str) {
        match self
            .bindings
            .iter_mut()
            .find(|(p, _)| p.as_deref() == prefix)
        {
            Some(binding) => binding.1 = Arc::from(uri),
            None => self.bindings.push((prefix.map(Arc::from), Arc::from(uri))),
        }
    }

    pub fn resolve_prefix(&self, prefix: Option<&str>) -> Option<&str> {
        self.bindings
            .iter()
            .find(|(p, _)| p.as_deref() == prefix)
            .map(|(_, uri)| &**uri)
            // `xmlns=""` undeclares the default namespace.
            .filter(|uri| !uri.is_empty() || prefix.is_some())
    }

    /// Resolve a prefixed name such as `gml:Point` into a [`QName`].
    ///
    /// An unprefixed name takes the default namespace, or none if there is no
    /// default. An undeclared prefix gives `None`.
    pub fn resolve(&self, prefixed: &str) -> Option<QName> {
        match prefixed.split_once(':') {
            Some((prefix, local)) => {
                let uri = self.resolve_prefix(Some(prefix))?;
                Some(QName::new(Some(uri), local))
            }
            None => Some(QName::new(self.resolve_prefix(None), prefixed)),
        }
    }

    /// The bindings as `(prefix, uri)`, in declaration order.
    pub fn iter(&self) -> impl Iterator<Item = (Option<&str>, &str)> + '_ {
        self.bindings.iter().map(|(p, uri)| (p.as_deref(), &**uri))
    }

    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    /// `true` if some prefix (or the default namespace) is bound to `uri`.
    pub fn declares_uri(&self, uri: &str) -> bool {
        self.bindings.iter().any(|(_, u)| &**u == uri)
    }

    /// Serialize as `xmlns` attributes, to prepend to a standalone chunk.
    ///
    /// Each attribute is preceded by a space (`' xmlns:gml="…"'`), so the
    /// result can be inserted right after an element name. Empty if nothing is
    /// declared.
    pub fn to_xmlns_attributes(&self) -> String {
        let mut out = String::new();
        for (prefix, uri) in &self.bindings {
            match prefix {
                Some(prefix) => {
                    out.push_str(" xmlns:");
                    out.push_str(prefix);
                }
                None => out.push_str(" xmlns"),
            }
            out.push_str("=\"");
            for c in uri.chars() {
                match c {
                    '&' => out.push_str("&amp;"),
                    '<' => out.push_str("&lt;"),
                    '"' => out.push_str("&quot;"),
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        out
    }
}
