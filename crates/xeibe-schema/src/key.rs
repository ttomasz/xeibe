//! Keyed path steps: an element step with one condition on the element,
//! `stringAttribute[@name='buildingId']` or `genericAttribute[*/name='height']`
//! (`docs/architecture.md`, "Paths").
//!
//! A keyed step matches only the occurrences of its element whose attribute,
//! or whose descendant's text, has the key's value. The scan keys CityGML's
//! generic attributes by their names, so that each name is a column of its
//! own (`docs/schema-inference.md`, "CityGML generic attributes").
//!
//! In a path's [`QName`]s (the scan's tree, a [`crate::FieldRoute`]'s
//! `source_path`) a keyed step is its element's local name followed by the
//! key in its canonical form ([`Key::canonical`]): `stringAttribute[@name='x']`.

use std::borrow::Cow;

use xeibe_core::reader::{Attributes, GmlReader, XmlEvent};
use xeibe_core::{QName, ns};

/// The condition of a keyed step: `path` (elements below the keyed one, `*`
/// for any) and an optional last `@attribute`, whose text or value is
/// `value`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    /// Element steps below the keyed element; a name without a namespace
    /// matches that local name in any namespace, `*` any element.
    pub path: Vec<QName>,
    /// A last `@name` step; with an empty `path`, an attribute of the keyed
    /// element itself.
    pub attribute: Option<QName>,
    pub value: String,
}

/// CityGML 1.0 and 2.0's generic attributes: each one an element of its type
/// with the name in its `name` attribute.
const GENERIC_ATTRIBUTES: &[&str] = &[
    "stringAttribute",
    "intAttribute",
    "doubleAttribute",
    "dateAttribute",
    "uriAttribute",
    "measureAttribute",
    "genericAttributeSet",
];

impl Key {
    /// The key of a generic attribute (CityGML's `gen:stringAttribute
    /// name="…"`, …): `None` for any other element, or one without a name.
    /// `attrs` are the element's; CityGML 3.0's `genericAttribute`, whose
    /// name is an element below it, is [`Key::generic_attribute_below`].
    pub fn generic_attribute(name: &QName, attrs: &Attributes<'_>) -> Option<Key> {
        let generics = name
            .ns
            .as_deref()
            .is_some_and(|uri| ns::CITYGML_GENERICS[..2].contains(&uri));
        if !generics || !GENERIC_ATTRIBUTES.contains(&&*name.local) {
            return None;
        }
        let value = attrs
            .iter_raw()
            .find(|(namespace, local, _)| namespace.is_none() && *local == "name")
            .map(|(_, _, value)| value.trim().to_string())
            .filter(|value| !value.is_empty())?;
        Some(Key {
            path: Vec::new(),
            attribute: Some(QName::new(None, "name")),
            value,
        })
    }

    /// CityGML 3.0's `genericAttribute` property, whose key is
    /// [`Key::generic_attribute_below`].
    pub fn is_generic_attribute_property(name: &QName) -> bool {
        name.ns.as_deref() == Some(ns::CITYGML_CORE[2]) && &*name.local == "genericAttribute"
    }

    /// The key of CityGML 3.0's `genericAttribute` property, whose name is
    /// the text of the `name` element in the generic attribute it holds
    /// (`<genericAttribute><gen:StringAttribute><gen:name>…`). `reader` has
    /// just returned the property's start tag
    /// ([`Key::is_generic_attribute_property`]); `None` if no name is there.
    pub fn generic_attribute_below(reader: &GmlReader<'_>) -> Option<Key> {
        let mut key = Key {
            path: vec![QName::new(None, "*"), QName::new(None, "name")],
            attribute: None,
            value: String::new(),
        };
        key.value = key.value_below(reader).filter(|value| !value.is_empty())?;
        Some(key)
    }

    /// The key's condition is on the keyed element's own attribute.
    pub fn on_attribute(&self) -> bool {
        self.path.is_empty()
    }

    /// The keyed element's attributes meet the condition (a key
    /// [`on its attribute`](Self::on_attribute)).
    pub fn matches_attributes(&self, attrs: &Attributes<'_>) -> bool {
        let Some(attribute) = &self.attribute else {
            return false;
        };
        attrs.iter_raw().any(|(namespace, local, value)| {
            name_matches(attribute, namespace, local) && value.trim() == self.value
        })
    }

    /// The text (or attribute) the key's path leads to, below the element
    /// whose start tag `reader` has just returned: the first one, trimmed.
    /// The element is read ahead by a second reader; `reader` doesn't move.
    pub fn value_below(&self, reader: &GmlReader<'_>) -> Option<String> {
        let scope = reader.namespaces_in_scope();
        let context = scope.as_ref().unwrap_or(reader.context());
        let start = reader.origin_position(reader.last_start_position());
        let mut ahead = reader.reader_at(start, context);
        match ahead.next_event() {
            Ok(XmlEvent::Start { .. }) => self.find(&mut ahead, 0),
            _ => None,
        }
    }

    /// Inside an element whose start tag was just read: the value at
    /// `self.path[step..]`, reading up to the element's end at most.
    fn find(&self, reader: &mut GmlReader<'_>, step: usize) -> Option<String> {
        loop {
            match reader.next_event().ok()? {
                XmlEvent::Start { name, attrs } => {
                    if !step_matches(&self.path[step], &name) {
                        drop(attrs);
                        reader.skip_element().ok()?;
                        continue;
                    }
                    if step + 1 < self.path.len() {
                        drop(attrs);
                        if let Some(value) = self.find(reader, step + 1) {
                            return Some(value);
                        }
                        continue;
                    }
                    if let Some(attribute) = &self.attribute {
                        let value = attrs
                            .iter_raw()
                            .find(|(namespace, local, _)| {
                                name_matches(attribute, *namespace, local)
                            })
                            .map(|(_, _, value)| value.trim().to_string());
                        return value;
                    }
                    drop(attrs);
                    return text(reader).map(|text| text.trim().to_string());
                }
                XmlEvent::Text(_) => {}
                XmlEvent::End { .. } | XmlEvent::Eof => return None,
            }
        }
    }

    /// The key as written after its step: `[@name='x']`, `[*/name='x']`.
    /// Names in a namespace are in Clark notation (`{uri}name`); the value
    /// is quoted with `'`, a `'` in it doubled.
    pub fn canonical(&self) -> String {
        let clark = |name: &QName| match &name.ns {
            Some(uri) => format!("{{{uri}}}{}", name.local),
            None => name.local.to_string(),
        };
        let mut steps: Vec<String> = self.path.iter().map(clark).collect();
        if let Some(attribute) = &self.attribute {
            steps.push(format!("@{}", clark(attribute)));
        }
        format!("[{}='{}']", steps.join("/"), self.value.replace('\'', "''"))
    }

    /// Parse a key: the text between a step's `[` and `]`, as `path='value'`
    /// or `path="value"`. `name` resolves each name in the path (a prefix,
    /// Clark notation, or a bare local name).
    pub fn parse(text: &str, name: &dyn Fn(&str) -> Result<QName, String>) -> Result<Key, String> {
        let invalid = || format!("[{text}] is not a key: write [@name='value'] or [path='value']");
        let (lhs, rhs) = split_outside_braces(text, '=').ok_or_else(invalid)?;
        let value = unquote(rhs.trim()).ok_or_else(invalid)?;
        let lhs = lhs.trim();
        if lhs.is_empty() {
            return Err(invalid());
        }
        let mut key = Key {
            path: Vec::new(),
            attribute: None,
            value,
        };
        let steps = split_path(lhs)?;
        let last = steps.len() - 1;
        for (index, step) in steps.into_iter().enumerate() {
            if let Some(attribute) = step.strip_prefix('@') {
                if index != last {
                    return Err(format!("in [{text}], an attribute must be the last step"));
                }
                key.attribute = Some(name(attribute)?);
            } else if step == "*" {
                key.path.push(QName::new(None, "*"));
            } else {
                key.path.push(name(step)?);
            }
        }
        Ok(key)
    }

    /// The key of a step's [`QName`] in the canonical form
    /// (`stringAttribute[@name='x']`): the element's name without it, and
    /// the key. A name without a key is returned as it is.
    pub fn split(name: &QName) -> (QName, Option<Key>) {
        let Some((base, key)) = split_step(&name.local) else {
            return (name.clone(), None);
        };
        let key = Key::parse(key, &|step| Ok(clark_name(step)));
        match key {
            Ok(key) => (QName::new(name.ns.as_deref(), base), Some(key)),
            Err(_) => (name.clone(), None),
        }
    }

    /// The step `name` with this key, in the canonical form.
    pub fn keyed(&self, name: &QName) -> QName {
        QName::new(
            name.ns.as_deref(),
            &format!("{}{}", name.local, self.canonical()),
        )
    }
}

/// Whether a step's local name has a key: `stringAttribute[@name='x']`.
pub fn is_keyed(local: &str) -> bool {
    split_step(local).is_some()
}

/// `base[key]` → `(base, key)`: the key is the bracketed text at the end of
/// the step. `None` without one (or with `[]`, a list's anchor).
pub fn split_step(step: &str) -> Option<(&str, &str)> {
    if !step.ends_with(']') || step.ends_with("[]") {
        return None;
    }
    let open = bracket_start(step)?;
    Some((&step[..open], &step[open + 1..step.len() - 1]))
}

/// The position of the `[` that opens the key a step ends with: the first
/// `[` outside `{…}` and quotes.
fn bracket_start(step: &str) -> Option<usize> {
    let mut braces = 0usize;
    for (index, c) in step.char_indices() {
        match c {
            '{' => braces += 1,
            '}' => braces = braces.saturating_sub(1),
            '[' if braces == 0 => return Some(index),
            _ => {}
        }
    }
    None
}

/// Split a path at the `/`s outside `{…}` (namespace URIs), `[…]` (keys)
/// and quotes.
pub fn split_path(path: &str) -> Result<Vec<&str>, String> {
    let mut steps = Vec::new();
    let mut braces = 0usize;
    let mut brackets = 0usize;
    let mut quote: Option<char> = None;
    let mut start = 0;
    for (index, c) in path.char_indices() {
        if let Some(open) = quote {
            if c == open {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' if brackets > 0 => quote = Some(c),
            '{' => braces += 1,
            '}' => {
                braces = braces
                    .checked_sub(1)
                    .ok_or_else(|| format!("unbalanced braces in {path:?}"))?;
            }
            '[' => brackets += 1,
            ']' => {
                brackets = brackets
                    .checked_sub(1)
                    .ok_or_else(|| format!("unbalanced brackets in {path:?}"))?;
            }
            '/' if braces == 0 && brackets == 0 => {
                steps.push(&path[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    if quote.is_some() {
        return Err(format!("an unclosed quote in {path:?}"));
    }
    if braces != 0 || brackets != 0 {
        return Err(format!("unbalanced brackets or braces in {path:?}"));
    }
    steps.push(&path[start..]);
    Ok(steps)
}

/// `lhs = rhs` at the first `separator` outside braces and quotes.
fn split_outside_braces(text: &str, separator: char) -> Option<(&str, &str)> {
    let mut braces = 0usize;
    for (index, c) in text.char_indices() {
        match c {
            '{' => braces += 1,
            '}' => braces = braces.saturating_sub(1),
            '\'' | '"' => return None,
            c if c == separator && braces == 0 => {
                return Some((&text[..index], &text[index + c.len_utf8()..]));
            }
            _ => {}
        }
    }
    None
}

/// `'value'` (a `''` in it is one `'`) or `"value"` (likewise `""`).
fn unquote(text: &str) -> Option<String> {
    let quote = text.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let inner = text.strip_prefix(quote)?.strip_suffix(quote)?;
    let doubled: String = [quote, quote].iter().collect();
    let single = inner.replace(&doubled, "");
    if single.contains(quote) {
        return None;
    }
    Some(inner.replace(&doubled, &quote.to_string()))
}

/// A name in the canonical form: `{uri}local`, or a local name in any
/// namespace.
fn clark_name(step: &str) -> QName {
    match step.strip_prefix('{').and_then(|rest| rest.split_once('}')) {
        Some((uri, local)) => QName::new(Some(uri), local),
        None => QName::new(None, step),
    }
}

/// An element step of a key's path matches `name`.
fn step_matches(step: &QName, name: &QName) -> bool {
    (step.ns.is_none() && &*step.local == "*")
        || (step.local == name.local && (step.ns.is_none() || step.ns == name.ns))
}

/// An attribute step matches the attribute `(namespace, local)`.
fn name_matches(step: &QName, namespace: Option<&str>, local: &str) -> bool {
    &*step.local == local && (step.ns.is_none() || step.ns.as_deref() == namespace)
}

/// The text of the element whose start tag was just read, up to its end;
/// the text of child elements too.
fn text(reader: &mut GmlReader<'_>) -> Option<String> {
    let mut text = String::new();
    let mut depth = 0usize;
    loop {
        match reader.next_event().ok()? {
            XmlEvent::Start { .. } => depth += 1,
            XmlEvent::Text(t) => text.push_str(&t),
            XmlEvent::End { .. } => {
                if depth == 0 {
                    return Some(text);
                }
                depth -= 1;
            }
            XmlEvent::Eof => return None,
        }
    }
}

/// Values of keys below one element, each read ahead once: the keys of the
/// steps that match one element mostly share their path.
#[derive(Default)]
pub struct KeyValues {
    found: Vec<(Vec<QName>, Option<QName>, Option<String>)>,
}

impl KeyValues {
    /// Whether the element whose start tag `reader` has just returned meets
    /// `key` (one whose condition is below the element).
    pub fn matches(&mut self, key: &Key, reader: &GmlReader<'_>) -> bool {
        let known = self
            .found
            .iter()
            .find(|(path, attribute, _)| *path == key.path && *attribute == key.attribute);
        let value: Cow<'_, Option<String>> = match known {
            Some((_, _, value)) => Cow::Borrowed(value),
            None => {
                let value = key.value_below(reader);
                self.found
                    .push((key.path.clone(), key.attribute.clone(), value.clone()));
                Cow::Owned(value)
            }
        };
        value.as_deref() == Some(key.value.as_str())
    }
}
