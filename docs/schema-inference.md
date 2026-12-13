# Schema inference

GML datasets rarely come with a usable application schema (XSD). The schema is
therefore **inferred from the data**, in two separate steps:

```mermaid
flowchart LR
    subgraph scan ["scan (observation)"]
        data(["data"]) --> tree["path tree per layer"] --> merge["merge"]
    end
    subgraph rules ["rules (policy)"]
        options["InferenceOptions"] --> schema(["Arrow Schema per layer"])
    end
    merge --> options
    schema --> settings[("settings file<br/>(like GDAL's .gfs, editable)")]
```

- The **path tree** records *what was seen*. It makes no decisions.
- **`InferenceOptions`** decides *how to represent it*: types, lists, column names.

Within one scan, changing the options needs no new pass: the same tree can produce
a typed schema and an all-strings one. The tree itself is not saved.
What is saved is the resulting schema, in the settings file (see
[section 2.7](#27-scan-results-and-the-settings-file)).

The same inference runs in two places:
- **`scan`**, over the whole input or its first N features, for every layer;
- **`read` without a schema**, over the first features of the requested layer
  ([section 6](#6-sampled-schemas)).

---

## 1. How other tools do it (for context)

| Tool | Approach | Limits |
|---|---|---|
| GDAL GML driver | XSD if one is present and simple enough → `.gfs` cache → otherwise a **full scan**. Flattens nested elements. Supports lists of scalars only. XML attributes become fields only with `GML_ATTRIBUTES_TO_OGR_FIELDS`. Widens types in a line: int → real → string | Nested and repeated complex properties are lost or flattened badly |
| GDAL GMLAS | Driven entirely by the XSD. Nested types become separate joined tables | Requires an XSD. Produces many tables |
| GDAL WFS | Schema from `DescribeFeatureType` | Server-dependent |
| DataFusion CSV/JSON | Samples the first N records (default 1000). arrow-json widening: int + float → float, anything + string → string | Sampling misses rare shapes. `Schema::try_merge` rejects conflicts between files |
| spark-xml | Samples. Attributes prefixed `_`, text stored in `_VALUE`. Nests as Struct/Array | Sampling. Lossy numeric inference |
| xmltodict | No schema. Attributes as `@attr`, text as `#text`. `force_list` option | Not a schema, only a mapping |

This design combines GDAL's full scan and flat columns with lists that stay aligned
(see [Lists and alignment](#lists-and-alignment)) and lossless type rules.

---

## 2. The path tree

### 2.1 Top level

```rust
/// Everything a scan observed. In memory only; the settings file stores schemas, not trees.
pub struct DatasetObservation {
    pub gml_versions: BTreeSet<GmlVersion>,     // V2 | V3_0 | V3_1 | V3_2 | V3_3 (see version detection)
    pub layers: IndexMap<QName, LayerObservation>,
    pub sampled: bool,                          // the scan stopped before the end of the input
    pub source_context: Vec<SourceContext>,     // producer, WFS request (axis-order evidence)
    pub prefixes: IndexMap<Arc<str>, String>,   // namespace URI → first prefix, for readable `gml:path`s
    pub extent: Option<[f64; 4]>,               // union of the collections' boundedBy, as written
    pub skipped_sources: Vec<String>,           // sources with no feature collection or member
    pub appearance_members: Vec<(String, u64)>, // sources with CityGML appearances, which aren't read
}

pub struct LayerObservation {
    pub feature_count: u64,
    pub root: ElementNode,                      // the feature element itself
    pub extent: Option<[f64; 4]>,               // union of geometry bboxes (as written), for listings
}

/// Namespace URI + local name. Never the prefix: prefixes differ between files/WFS pages.
pub struct QName { pub ns: Option<Arc<str>>, pub local: Arc<str> }
```

### 2.2 Element node

```rust
pub struct ElementNode {
    // occurrence → List detection; presence shown by --explain
    pub instances: u64,          // total occurrences of this element
    pub parents_with: u64,       // parent instances that contained it ≥ 1 time
    pub max_occurs: u32,         // max repetitions within ONE parent instance
    pub first_multi: Option<Location>,  // evidence: where max_occurs first exceeded 1

    // content shape
    pub text: Option<ValueStats>,       // non-whitespace text content
    pub mixed: bool,                    // text AND child elements in the same instance
    pub single_child: u64,              // content was exactly one child element (type-wrapper detection)
    pub empty: u64,                     // <a/> or <a></a>
    pub nil: NilStats,                  // xsi:nil count + nilReason values (bounded set)

    // structure
    pub attributes: IndexMap<QName, ValueStats>,
    pub children: IndexMap<QName, ElementNode>,  // first-seen order → stable column order
    pub first_seen: Option<(u32, u64)>,          // earliest (source, byte offset); orders children on merge

    // GML-specific
    pub geometry: Option<GeometryStats>, // set when this is a geometry property
    pub by_reference: u64,               // instances that only had xlink:href, no content
    pub href_and_content: u64,           // instances with both xlink:href and content
    pub has_gml_id: u64,                 // instances with their own gml:id (nested object)
    pub name_shape: NameShape,           // UpperCamel (object/type) vs lowerCamel (property)

    pub truncated: bool,                 // depth/width limit hit; subtree not tracked
}
```

**Counting rules**

- `max_occurs` is counted **per parent instance**. The parse stack keeps a small
  counter per child name. When the parent element closes, the counters are folded
  into `max_occurs`.
- `parents_with < parent.instances` means the element is sometimes missing.
  `--explain` shows it; it doesn't affect the schema, because every column is
  nullable (see [type-mapping.md](type-mapping.md#nullability)).
- `first_multi` records `(source, byte_offset, feature_seq, gml:id)`. This is what
  `--explain` shows as the reason a column became a list.

**Geometry nodes are leaves.** When a property contains a GML geometry element, the
**property** node receives `GeometryStats`, and the scan does not go deeper.
Otherwise `exterior/LinearRing/posList` would appear as columns. During the scan,
coordinates are mostly not parsed. Only these are collected: the geometry element
kinds, the presence of curve segments, `srsName`, `srsDimension`, `axisLabels`, the
GML dialect, and the **first position of each geometry**. The positions feed the
axis-order range check (see [geometry.md](geometry.md#auto-evidence-based-decision)).

### 2.3 Value statistics

Each text value reports **every type it can be parsed as**. The statistics keep the
**intersection** across all values. This replaces GDAL's single widening line, which
can't handle types with no natural order (date vs int) and can't express whether a
conversion loses information.

```rust
pub struct ValueStats {
    pub count: u64,
    pub exact_text: TypeSet,     // parses AND prints back identically
    pub exact_value: TypeSet,    // the value survives a round trip through the Arrow type
    pub lossy: TypeSet,          // parses at all
    pub int_range: Option<(i64, i64)>,
    pub float_shape: Option<FloatShape>,   // max significant digits, max fractional scale
    pub temporal: Option<TemporalShape>,   // tz: Absent | Fixed(offset) | Mixed; max fraction digits
    pub max_len: u32,
    pub distinct: BoundedSet,              // up to N (default 64) values; dropped on overflow
}

bitflags! { pub struct TypeSet: u16 {
    const BOOL; const INT; const FLOAT; const DATE; const DATETIME;
    const TIME; const STRING;                      // STRING is always set
}}
```

| Value | `exact_text` | `exact_value` | `lossy` |
|---|---|---|---|
| `0012` | STRING | STRING (leading zeros ⇒ identifier) | INT, FLOAT, STRING |
| `1523.40` | STRING | FLOAT, STRING | FLOAT, STRING |
| `1` | INT, FLOAT, STRING | INT, FLOAT, STRING | + BOOL |
| `true` | BOOL, STRING | BOOL, STRING | BOOL, STRING |
| `2021-03-04` | DATE, STRING | DATE, STRING | DATE, DATETIME, STRING |
| `2021-03-04Z` | STRING | DATE, STRING (time zone recorded in `temporal`) | DATE, DATETIME, STRING |
| `2017-04-05T14:53:55+02:00` | DATETIME, STRING | DATETIME, STRING | DATETIME, STRING |
| `12345678901234567.89` | STRING | STRING (too many digits for f64) | FLOAT, STRING |

Rules for `exact_value`:
- **Leading zeros** in the integer part, as in `0012` or `-012` (but not `0` or `0.5`),
  rule out numeric types. Such values are almost always identifiers (codes,
  postcodes, TERYT).
- **Trailing zeros** after the decimal point are allowed (`1523.40` → `1523.4`). The
  maximum scale is kept in field metadata (`gml:max_scale`), so a writer can
  reproduce the original formatting.
- FLOAT requires the value's normalized decimal form to equal the shortest
  round-trip form of the parsed `f64`.
- `1`/`0` are BOOL only in `lossy`. In `exact_*`, only `true`/`false` are BOOL.

Only one of `exact_text` / `exact_value` / `lossy` is used, as set by
`TypeOptions.lossless`. The default is `Value`.

**Speed:** once a `TypeSet` contains only `STRING`, later values are not parsed.
Only `distinct`, `max_len` and `count` are updated.

### 2.4 Geometry statistics

```rust
pub struct GeometryStats {
    pub count: u64,
    pub kinds: BTreeSet<GeomKind>,      // Point, LineString, Curve, Polygon, Surface, MultiSurface, …
    pub has_curves: bool,               // any arc/circle segment seen
    pub has_unsupported: bool,          // e.g. Solid, spline — see support-matrix
    pub dims: BTreeSet<u8>,             // effective srsDimension: 2, 3
    pub srs: BTreeMap<String, u64>,     // srsName (as written) → count
    pub axis_evidence: BTreeMap<ColumnAxisKey, AxisEvidence>, // per (source, srsName, dialect):
                                        //   as-written bbox of sampled positions,
                                        //   axisLabels seen, envelope bboxes
    pub by_reference: u64,              // geometry given only as xlink:href
    pub empty: u64,
}
```

### 2.5 Merging

Every structure has a `merge(&mut self, other: Self)` operation that is
**associative and commutative**:

| Field | Merge |
|---|---|
| counts | add |
| `max_occurs`, `max_len` | max |
| `TypeSet`s | intersect |
| `int_range` | min/max |
| `distinct` | union until overflow, then dropped |
| `children`, `attributes` | merge by `QName`, recursively |
| `first_multi` | the earliest location |

This one property allows:
- a **parallel scan**: one tree per chunk, then merged;
- **multi-file inputs and WFS pages**: one tree per file or page, then merged.

Column order is the only non-commutative part. Children are ordered by their
earliest `(source_index, byte_offset)` of first appearance, which is deterministic
whatever the merge order.

### 2.6 Size

The tree grows with the **number of distinct element paths**, not with the file
size.

| Part | Approximate size |
|---|---|
| Node (counters, flags, evidence) | ~100 B |
| `ValueStats` without distinct values | ~80 B |
| `BoundedSet` (N = 64) | 0 – ~2.5 KB (dropped for high-cardinality fields) |

| Dataset shape | Nodes | Tree |
|---|---|---|
| Flat national layer (addresses, parcels) | 50–150 | 20–150 KB |
| Multi-layer package (~80 feature types) | 2k–8k | 0.5–5 MB |
| Dynamic element names | capped by `Limits.max_children` | bounded |

Memory during the scan is one tree per worker plus the parse stack, which is
negligible.

### 2.7 Scan results and the settings file

- A scan returns a `ScanResult`: the observation, the options used, and one
  `LayerSchema` per layer. In the same process it can produce schemas for other
  options (`scan.schema_with(layer, &options)`) without another pass.
- `ScanResult::to_settings()` gives the [settings file](architecture.md#settings-file):
  the options, the axis-order decision (one mode, plus per-srsName overrides only
  where keys were decided differently), and one
  `column → type` map per layer. This is what users keep and pass to later reads.
  The path tree is not saved.
- The settings file has no link to the data it came from: no fingerprints and no
  invalidation. It can be applied to any input with the same feature types (for
  example, one voivodeship's PRG scan for all 16). Content the schema doesn't
  describe is not read (see [6.3](#63-data-that-doesnt-fit)).
- `xeibe gml convert` embeds the settings a read used in its output (`gml:settings`
  in the Parquet key-value metadata or the IPC footer), to record where it came
  from ([architecture.md](architecture.md#settings-file)).

### 2.8 GML version detection

GML 2 and GML 3.1 share the namespace `http://www.opengis.net/gml`. GML 3.2 uses
`http://www.opengis.net/gml/3.2`. For the shared namespace, the version is
determined from:

1. `xsi:schemaLocation` pointing to `…/gml/2.x` or `…/gml/3.x`;
2. the WFS version and `outputFormat` for WFS responses;
3. the elements seen: `coordinates`, `outerBoundaryIs`, `coord` → 2;
   `pos`, `posList`, `exterior`, `Curve`, `Surface` → 3.1.

GML 3.3 (OGC 10-129r1) keeps the 3.2 namespace and adds its own
(`http://www.opengis.net/gml/3.3/ce`, `…/tin`, `…/xbt`, `…/lr`, `…/exr`, …). A
document in the 3.2 namespace is GML 3.3 when:

1. a GML 3.3 namespace is declared in scope or used by an element. A declaration is
   enough: an application schema built with GML 3.3's encoding rule declares
   `gmlexr` on the root even if no element uses it, as the Wallonia LPIS files do;
2. or `xsi:schemaLocation` names a `…/gml/3.3/…` schema, or the output format says
   `version=3.3`.

The versions found go into the schema metadata as `gml:versions` (`2`, `3.0`,
`3.1`, `3.2`, `3.3`).

Geometry parsing accepts elements from all versions, so detection affects only
reporting and some defaults (for example, `boundedBy` handling).

---

## 3. `InferenceOptions`

```rust
pub struct InferenceOptions {
    pub structure: StructureOptions,
    pub types: TypeOptions,
    pub gml: GmlOptions,
    pub geometry_encoding: GeomEncoding, // Auto (default) | Wkb, see geometry.md
    pub geometry: GeometryOptions,       // copied from ReadOptions.geometry; not in the settings file's inference section
    pub overrides: Vec<(PathPattern, FieldOverride)>,
    pub layers: Vec<(String, InferenceOptionsPatch)>,   // per-layer adjustments, by layer name in any notation; later entries win
    pub limits: Limits,
    pub hint: Option<Arc<SchemaHint>>,  // declared properties (a WFS DescribeFeatureType), set per read; not in the settings file. See wfs.md
}
```

### 3.1 Column names

A schema is flat: **one column per leaf path**. A leaf is an element's text, an
attribute, or a geometry property. XML structure never becomes a `Struct`.

Every column has a path (see [architecture.md](architecture.md#settings-file) for
the syntax) and a name. The read only uses the path. The name is a suggestion
written into the settings file, where users can change it. The scan suggests the
**shortest unique name**:

1. Take the path's steps. Drop type wrappers (`*`, see [3.2](#32-structure)) and
   namespace prefixes. For a property given only by `xlink:href`, drop the `@href`
   step too, since the column holds the href. A keyed step is its key's value,
   and a `value` step right below it is dropped.
2. Start with the last step. While two columns of the layer share a name, each of
   them that has steps left takes one more step from the front. Steps are joined
   with `.`.
3. Two paths that differ only by namespace keep the prefix on the step that differs
   (`gml:name`, `app:name`), and their paths use it as well.

| Path | Name |
|---|---|
| `@id` (the feature's `gml:id`) | `@id` |
| `nazwa` | `nazwa` |
| `idIIP/*/lokalnyId` | `lokalnyId` |
| `idIIP/*/@id` (the wrapper's `gml:id`) | `idIIP.@id` (`@id` is taken by the feature) |
| `inspireId/*/namespace`, `hydroId/*/namespace` | `inspireId.namespace`, `hydroId.namespace` |
| `area`, `area/@uom` | `area`, `@uom` (`area.@uom` if another `@uom` exists) |
| `miejscowosc/@href` (by reference only) | `miejscowosc` |
| `externeReferenz[]/*/datum` | `datum` |
| `boundedBy[]/*/local-name()` | `boundedBy.local-name()` (always with the step before it) |
| `stringAttribute[@name='buildingId']/value` | `buildingId` (a [generic attribute](#citygml-generic-attributes): its key, without `value`) |

- XML attributes **always** keep the `@` prefix, so an attribute never collides
  with an element of the same name. Likewise `local-name()` keeps its
  parentheses, and always comes with the step before it.
- A name depends on the other columns of the layer, so scans of different data can
  suggest different names for the same path. Once written to a settings file, a
  name stays as it is.

### 3.2 Structure

```rust
pub struct StructureOptions {
    pub lists: ListRule,                   // Infer (max_occurs > 1) (default) | Never
    pub force_list: Vec<PathPattern>,      // xmltodict-style
    pub force_scalar: Vec<PathPattern>,
    pub constant_attrs: ConstantAttrs,     // ToFieldMetadata (default) | Keep
    pub collapse_type_wrappers: bool,      // default true
    pub mixed_content: MixedContent,       // RawXml (default) | TextOnly | Drop
    pub xml_attributes: AttrSelect,        // All (default) | None | Only(..) | Except(..)
}
```

**Text and attributes** are separate columns. `<area uom="m2">1523.40</area>`
gives `area: double` (path `area`) and `@uom: text` (path `area/@uom`).

**`constant_attrs = ToFieldMetadata`**: if an attribute has exactly one distinct
value across the dataset (`uom="m2"` everywhere), it is moved into field metadata
(`gml:attr:uom = "m2"`) instead of becoming a column. No information is lost.

**`collapse_type_wrappers`**: INSPIRE-style schemas wrap data types inside
properties:

```xml
<prgad:idIIP>
  <prgad:AD_IdentyfikatorIIP>          ← wrapper: object/type element
    <prgad:lokalnyId>…</prgad:lokalnyId>
```

An element is a type wrapper when **all** of these hold:
- each instance of the property contains exactly one child element;
- every child name seen there has `name_shape == UpperCamel` and `max_occurs == 1`,
  and no child holds a geometry: a child that does is a geometry property,
  whatever its case (IndoorGML's `cellSpaceGeometry` holds a `Geometry3D` or
  a `Geometry2D`, of `gml:SolidPropertyType` and `gml:SurfacePropertyType`),
  and becomes a geometry column (`cellSpaceGeometry/Geometry3D`);
- the property has no text and no attributes other than `xlink`/`nil` attributes;
- the wrapper has no attributes other than `@gml:id`.

The wrapper step is written as `*` in paths (`idIIP/*/lokalnyId`) and left out of
names. When several wrapper types occur, as with XPlanung's `XP_ExterneReferenz`
and `XP_SpezExterneReferenz` inside `externeReferenz`, their subtrees are merged:
`externeReferenz[]/*/referenzName` gets the value from either. A text column with
the wrapper element's local name then says which type each occurrence is
(`externeReferenz[]/*/local-name()`, named `externeReferenz.local-name()`). In
CityGML that is what tells a building's `WallSurface`, `RoofSurface` and
`GroundSurface` apart in `boundedBy[]/*`, aligned with their geometries. A single
wrapper type gets no such column, since every value would be the same; a
settings file can still ask for one. The wrapper's `@gml:id`, if present, is
kept as a column (`idIIP/*/@id`).

#### Lists and alignment

A column is a **list** (`T[]`) when some element on its path repeats within its
parent (`max_occurs > 1`), or when `force_list` matches. Its **anchor** is the
element whose occurrences the list follows: the innermost repeating element on the
path, marked with `[]` in the path.

Every column under one anchor has **one entry per occurrence of the anchor**, with
null where an occurrence lacks the value. Entry *i* of each of these columns comes
from the anchor's *i*-th occurrence, so the lists can be zipped back into records
(`list_zip`, `arrays_zip`, pandas/Polars `explode` on several columns):

```xml
<adres><ulica>Polna</ulica><numer>1</numer></adres>
<adres><numer>2</numer></adres>
```
```
ulica  (path adres[]/ulica) = ["Polna", null]
numer  (path adres[]/numer) = ["1", "2"]
```

The reader keeps a counter per anchor while it reads a feature:

1. When an anchor element starts, its counter goes up by one (before its attributes
   are read, so `name[]/@codeSpace` sees the new count).
2. Before a value is added, the column is padded with nulls to `count - 1` entries,
   then the value is appended. This gives leading nulls when the first occurrences
   lack the value.
3. If the column already has `count` entries, the value is a second one within the
   same occurrence: the schema doesn't match the data, and the feature fails (see
   [6.3](#63-data-that-doesnt-fit)).
4. When the feature ends, each column is padded with nulls to its anchor's count.
   A feature in which the anchor never occurs gets `null`, not an empty list.

This was checked against the corpus: on 32,333 features with repeated elements (the
first 300 features of 264 files), the streaming padding matched a reference that
groups each anchor occurrence from the whole feature.

- A path has at most one anchor, so there are no lists of lists. When elements
  repeat at two levels (a repeated `spelling` inside a repeated `name`), the scan
  anchors columns below the inner one on the inner one (`name/spelling[]/text`).
  They keep all their values and stay aligned with each other, but not with the
  columns anchored on `name`. The sample of the corpus has no such case.
- A geometry property below a repeating element becomes a list of WKB blobs,
  `geometry[]` (`List(geoarrow.wkb)`), aligned like any other list. It is always
  WKB, because no native GeoArrow type holds several geometries per row in one
  column. GeoParquet metadata covers only top-level geometry columns, so such a
  column is written as a plain list of WKB. The only case in the corpus is GDAL's
  test file `gmlsubfeature.gml`, where GDAL makes one geometry column and keeps
  only the last polygon.
- In the corpus, 44 of 719 feature types have a repeated element. Half are
  repeated references (a single `text[]` of hrefs). In all but one of the rest,
  every occurrence has the same children. Only `OM_Observation` (SWE `field` holds
  `Time`, `Category` or `Quantity`) needs the null padding to stay aligned.

#### CityGML generic attributes

CityGML holds attributes that its schema doesn't define as generic attributes,
each with its name in the data. GUGiK's buildings have their BDOT10k id, source
and dates there, Poznań's and NRW's most of their attributes:

```xml
<gen:stringAttribute name="buildingId">
  <gen:value>1CF3CDE5-938C-9FFA-E053-CC2BA8C02971</gen:value>
</gen:stringAttribute>
<gen:stringAttribute name="wersjaId">
  <gen:value>2015-02-18T00:00:00</gen:value>
</gen:stringAttribute>
```

By the rules above they would be two lists, every name in one and every value
in the other, all as text. The scan instead makes each name a column of its
own, typed from its values as any element's text is (§3.3), as GDAL does:
`buildingId: text` (path `stringAttribute[@name='buildingId']/value`),
`wersjaId: timestamp`. The element's type (`stringAttribute`,
`intAttribute`, …) doesn't set the column's type. In the tree
(§2.2) each name is a node of its own, keyed by its name
([architecture.md](architecture.md#settings-file), keyed steps):

| CityGML | Elements | Key | Path |
|---|---|---|---|
| 1.0, 2.0 | `gen:stringAttribute`, `intAttribute`, `doubleAttribute`, `dateAttribute`, `uriAttribute`, `measureAttribute`, `genericAttributeSet` | the `name` attribute | `stringAttribute[@name='x']/value` |
| 3.0 | `genericAttribute` holding `gen:StringAttribute`, … | the text of its `gen:name` | `genericAttribute[*/name='x']/*/value` |

- The name is the column's name, not a column of its own: the `name` attribute
  (1.0, 2.0) or element (3.0) is left out.
- A `measureAttribute`'s unit is its value's `@uom`, in the field metadata when
  it is the same throughout. A `genericAttributeSet` is keyed by its name too,
  and its members below it; a member's column is named by the usual rule
  (`method`, or `survey.method` where two sets have a `method`).
- A name that occurs more than once in one feature is a list, like any
  repeated element. Generic attributes of thematic surfaces and building parts
  are lists aligned with them (`boundedBy[]/*/stringAttribute[@name='x']/value`).
- Names are case-sensitive: `GOOGLE_URL` and `google_url` are two columns (GDAL
  renames the second `google_url_`). The same name in two element types (a
  `stringAttribute` and an `intAttribute` both named `x`) is two columns, `x`
  and `x#2`.
- A layer with more distinct names than `Limits::max_children` (512) becomes a
  `map` column there, as any element with too many children does.
- CityGML 3.0's name is below the property, so the scan and the read read each
  `genericAttribute` ahead to find it, from the chunk already in memory.

The difference from GDAL (3.13), checked on the CityGML samples: GDAL reads a
`dateAttribute` as a field `value`; leaves out an attribute that is always
empty, where the scan makes a column of nulls; gives a building its building
part's attribute where the building has none; types a field by most of its
values, turning a `-` among integers into 0; and outside a `CityModel` (a WFS
response) makes every value one `value` list. It reads CityGML 3.0's generic
attributes as `name` and `value` fields.

#### CityGML nested city objects

A CityGML feature holds other city objects: a building its wall, roof and
ground surfaces (`boundedBy`), its building parts, installations and rooms; a
wall its windows and doors (`opening` in 1.0 and 2.0, `fillingSurface` in 3.0);
a road its traffic areas; a relief feature its TIN. By the rules above they are
columns of the feature's layer, lists aligned on them. That holds one level:
a window's wall, or a building part's walls, can't be told from the lists
(there are no lists of lists), and a geometry in a list is plain WKB, which
GeoParquet doesn't describe and QGIS doesn't draw.

So each **nested type** is also a layer of its own, one row per element,
wherever it is. The types are CityGML's city object types, from the
schemas of CityGML 1.0, 2.0 and 3.0 (`xeibe_core::citygml`, generated by
`scripts/gen_citygml_types.py`; 177 of them), less those that are a city
model's features (`Building`, `Bridge`, `Tunnel`, `Road`, `CityFurniture`,
`SolitaryVegetationObject`, …). An element of another type with the same name
(an ADE's) is not one, and stays only in its feature's columns.

- **Scan.** After the scan, every node of a nested type in a layer's tree
  (§2.2) makes the type's layer: the nodes merged, wherever they are (a
  building's walls and its parts' walls), with the counts of their elements. A
  layer's `nested_in` holds the types of the city objects its elements are in,
  the nearest one, with counts; the scan lists it (`bldg:WallSurface: 192361
  features in Building, BuildingPart`). A nested type that is also a feature
  of the city model has one layer of both.
- **Columns.** A nested type's layer has the columns its element's tree makes
  by the rules above, and three that say where each element is:

  | Column | Path | Value |
  |---|---|---|
  | `parent.@id` | `parent()/@id` | the `gml:id` of the nearest city object it is in (a wall's building or building part, a window's wall) |
  | `parent.local-name()` | `parent()/local-name()` | that city object's local name |
  | `feature.@id` | `feature()/@id` | the `gml:id` of the feature it is in (the building) |

  They join with the other layers' `@id`. Null for an element that is a
  feature itself.
- **Read.** A read of a nested type takes every feature of the input, of any
  type, and walks it for the type's elements; each is read as a feature is,
  with the `boundedBy` of its feature handing its srsName down. An element of
  the type inside another (a building part's part) is a row too. A chunk
  without the type's name in it is passed over whole.
- The feature's layer is unchanged: its rows still hold their nested city
  objects as lists.

On Opole's 19,336 LoD2 buildings (36 files, 262 MB), the 192,361 walls read in
5.9 s on one thread and 1.0 s on 12 (the buildings, walls included, in 8.8 s
and 1.6 s); the scan and the read of the buildings take as long as before.
GDAL's GML driver makes no layer of nested features.

#### IndoorGML

IndoorGML (1.0 and 1.1) is read with the same machinery. A document has no
collection: its root, `IndoorFeatures`, is a feature, and the rooms
(`CellSpace`), their boundaries (`CellSpaceBoundary`), the graph's nodes
(`State`) and edges (`Transition`) are nested in it, several levels down, in
`cellSpaceMember`, `stateMember` and so on. So:

- **The root is the one feature.** An `IndoorFeatures` root in one of
  IndoorGML's core namespaces (`…/indoorgml/core/1.0` of 1.0.0,
  `…/indoorgml/1.0/core`, `…/indoorgml/1.1/core`) is read as the document's
  single feature without `allow_single_feature_root`. The whole document is
  then one chunk: held in memory and parsed on one thread, and a read of any
  layer parses all of it. Its layer holds everything as lists. An
  `IndoorFeatures` in a WFS `wfs:member` is an ordinary feature.
- **Nested types** (`xeibe_core::indoorgml`): the feature types of the core
  and navigation schemas, which are the same in 1.0 and 1.1:
  `CellSpace`, `CellSpaceBoundary`, `State`, `Transition`, `SpaceLayer`,
  `InterLayerConnection`, the navigation module's `GeneralSpace`,
  `TransferSpace`, `ConnectionSpace`, `AnchorSpace`, `TransitionSpace`,
  `NavigableSpace`, their boundaries, and `Route`, `RouteNode`,
  `RouteSegment`. `PrimalSpaceFeatures` and `MultiLayeredGraph`, which only
  hold the others, are no layers and no parents. Each type is its own layer,
  as CityGML's `WallSurface` and `RoofSurface` are: the navigation module's
  `GeneralSpace` is not in the `CellSpace` layer.
- **Parents.** `parent.@id` is the nearest nested type around the element,
  else the document: a node's or an edge's `SpaceLayer`, a room's or a
  boundary's `IndoorFeatures`. The graph's links (`duality`, `connects`,
  `partialboundedBy`, `interConnects`) are `@href` columns, which join with
  the layers' `@id`.
- **References.** A room's or a boundary's geometry may be a reference to a
  polygon elsewhere in the document (Lotte World Mall's doors: the far side
  is an `OrientableSurface` with `orientation="-"` over the near side's
  polygon). It is followed, as the whole document is one feature
  ([geometry.md](geometry.md#geometry-by-reference)).
- `cellSpaceGeometry` holds a `Geometry3D` (a solid: a MultiPolygon Z of its
  faces) or a `Geometry2D` (a surface), properties despite their capitalised
  names (see `collapse_type_wrappers` above): two geometry columns.

Not read as layers: types of other namespaces that stand for a core type,
such as KU Central Plaza's `nonnavi:NonNavigableSpace` (a `CellSpace`),
`PSExt:PublicSafetyDoor` (a `CellSpaceBoundary`) and
`PSExt:PublicSafetyFirePump` (a `State`). Like a CityGML ADE's types, they
stay in the columns of the feature they are in. A `SpaceLayer` written
`core:spaceLayer`, against the schema (two of the seven files in the corpus),
is no parent either: its nodes' parent is the document.

Lotte World Mall (47 MB, 3,496 rooms, 4,388 boundaries, 4,893 nodes, 5,360
edges, 2,194 faces by reference): each layer reads in 0.6–0.7 s with about
100 MB of memory. GDAL (3.13) makes layers of the rooms and boundaries too,
with the same geometries, but none of the nodes and edges (its `SpaceLayer`
layer holds them), and leaves a geometry given by reference empty.

### 3.3 Types

```rust
pub struct TypeOptions {
    pub lossless: Lossless,            // Text | Value (default) | Lossy
    pub enabled: TypeSet,              // STRING only ⇒ GDAL's ALWAYS_STRING
    pub integers: IntWidth,            // Int64 (default) | Smallest
    pub timestamps: TimestampOptions,  // unit (µs default)
    pub empty_as_null: bool,           // default true
    pub all_null: AllNull,             // Utf8View (default) | Null type
    pub string_view: bool,             // Utf8View (default) vs Utf8
}
```

Type choice: take the chosen `TypeSet` ∩ `enabled`, then pick the first match in
this order: **BOOL → INT → FLOAT → DATE → DATETIME → TIME → STRING**.
[type-mapping.md](type-mapping.md) lists the resulting Arrow types.

`Int64` is the default width, not the smallest possible type. This keeps schemas
stable across files and WFS pages. Otherwise a column that is Int8 in one file and
Int16 in another has to be widened.

### 3.4 GML-specific

```rust
pub struct GmlOptions {
    pub gml_id: IdMode,                // Column (default; "@id") | Drop
    pub xlink: XlinkMode,              // Href (default) | Full{href,title,role,arcrole} | Drop
    pub strip_local_href_hash: bool,   // "#PL.X.1" → "PL.X.1" (default true)
    pub nil_reason: bool,              // keep nilReason as a `<path>/@nilReason` column (default true when seen)
    pub bounded_by: BoundedBy,         // Drop (default) | BoxStruct | Geometry
    pub geometry_id: IdMode,           // Drop (default) | Column: a geometry's gml:id (GML 2: gid) at `<property>/*/@id`
    pub drop_control_attributes: bool, // drop owns, remoteSchema, aggregationType, xlink:type/show/actuate (default true)
}
```

- Properties given only by reference, such as
  `<prgad:miejsce xlink:href="#…"/>`, become a column `miejsce` with the path
  `miejsce/@href`. Repeated ones (`adres2`) become `text[]` (path
  `adres2[]/@href`). These act as foreign keys to another layer's `@id`. A property
  that sometimes has inline content gets both the `@href` column and the columns of
  its content.
- `xsi:nil="true"` means null. `nilReason` is kept if configured.
- A property that holds a CityGML `ImplicitGeometry` (`lod2ImplicitRepresentation`)
  is a geometry column of its own, at the property's path: the template placed
  ([geometry.md](geometry.md#implicit-geometry)). Its kind and dimension are the
  template's (the `relativeGMLGeometry` node's statistics), its srsNames and axis
  evidence the `referencePoint`'s. The implicit geometry's parts follow as columns
  of their own.

### 3.5 Overrides and limits

```rust
pub enum FieldOverride {
    Type(DataType), Drop, AsRawXml, AsMap, List, Scalar,
}

pub struct Limits {
    pub max_depth: u16,       // default 16 → deeper subtrees become one `map` column
    pub max_children: u16,    // default 512 → element with more distinct child names becomes Map
    pub distinct_values: u16, // BoundedSet capacity (default 64)
}
```

Names are not overridden here: they are edited in the settings file.

`PathPattern` matches local names with globs, optionally namespace-qualified:
`AD_PunktAdresowy/idIIP`, `*/area`, `**/@uom`, `{https://geoportal.gov.pl/schemas/prgad/1.0}*/**`.

### 3.6 Presets

| Preset | Summary |
|---|---|
| `default()` | Lossless by value, `@` attributes, rich types, geometry encoding `Auto` |
| `strings()` | Every scalar as `text` |

---

## 4. The rule engine

The engine walks each layer's tree and emits one column per leaf, then names them:

```
fn columns_for(node, path, anchor, opts, out):
    if override matches                → apply override
    if node.geometry.is_some()         → geometry column at path (geometry.md);
                                         under an anchor: geometry[] (list of WKB, see 3.2)
    if node.truncated                  → one `map` column at path
    if is_list(node)                   → anchor = path[]   (innermost wins)

    match shape(node):
        TextOnly                       → scalar(node.text, opts.types)
        ByReferenceOnly                → text column at path/@href
        Mixed                          → mixed_content rule (raw XML text at path)
        Empty (never had content)      → all_null type
        ElementsOnly                   → (no column of its own)
    for each attribute (xml_attributes, constant_attrs) → column at path/@attr
    for each child                     → columns_for(child, path/step(child), anchor, …)
                                         step(child) = `*` for a type wrapper (collapse_type_wrappers);
                                         several wrapper types under one property are merged first

    a column under an anchor gets T[]; nullable = true (always)
    attach metadata: gml:path, gml:max_scale, gml:attr:*, gml:srs_name, …

then: suggest names (3.1)
```

`is_list(node)` is `(max_occurs > 1 || force_list) && !force_scalar`.

Every field records its source path in metadata (`gml:path`). The reader builds a
lookup tree from the schema's paths and sends each value straight to its builder.
Subtrees that no path leads into are skipped without being parsed.

---

## 5. Worked example: PRG `AD_PunktAdresowy`

The observed tree below is based on a sample of about 410k address points from the
Lubelskie file:

```
prgad:AD_PunktAdresowy           features ~410k        @gml:id exact_value{STRING}
├─ idIIP                         present always, max 1  (elements only)
│  └─ AD_IdentyfikatorIIP        [UpperCamel, only child] → type wrapper
│     ├─ lokalnyId               text {STRING}                       ← UUID
│     ├─ przestrzenNazw          text {STRING} distinct{"PL.PZGIK.200"}
│     └─ wersjaId                text {DATETIME tz=Fixed(+02:00)…, STRING}
├─ poczatekWersjiObiektu         text {DATETIME tz=Absent, STRING}
├─ numerPorzadkowy               text {STRING}                       ← "27a", "33"
├─ georeferencja  [GEOMETRY]     kinds{Point} dims{2} srs{"EPSG:2180"}
├─ kodPocztowy                   text {STRING}                       ← "22-120"
├─ dataNadania                   present ~52%; text {DATE, STRING}
├─ miejscowosc                   by_reference = instances            ← xlink only
└─ ulica2                        present ~13%; by_reference
```

Default schema (`InferenceOptions::default()`; every column nullable), as the
scan writes it into the settings file:

```
"@id":                   "text"
"lokalnyId":             { "type": "text",        "path": "idIIP/*/lokalnyId" }
"przestrzenNazw":        { "type": "text",        "path": "idIIP/*/przestrzenNazw" }
"wersjaId":              { "type": "timestamptz", "path": "idIIP/*/wersjaId" }
"poczatekWersjiObiektu": "timestamp"
"numerPorzadkowy":       "text"                  ("33" alone would be INT; "27a" rules it out)
"georeferencja":         "geometry(Point)"       native point, crs = EPSG:2180
"kodPocztowy":           "text"
"dataNadania":           "date"
"miejscowosc":           { "type": "text", "path": "miejscowosc/@href" }   ('#' stripped) → FK to AD_Miejscowosc.@id
"ulica2":                { "type": "text", "path": "ulica2/@href" }        → FK to AD_UlicaPlac.@id
```

The layer `AD_UlicaPlac` in the same file shows repeated references:
`<prgad:adres2 xlink:href="#…"/>` appears several times per street, so it becomes
`"adres2": { "type": "text[]", "path": "adres2[]/@href" }`.

`przestrzenNazw` has a single constant value but stays a column. Only XML
*attributes* with a constant value are moved to metadata. A text element with a
constant value is still data.

---

## 6. Sampled schemas

A schema inferred from part of the data is a **sampled schema**. There are two
ways to get one:

- `read` without a schema samples the requested layer;
- `xeibe gml scan --sample N` (`ScanExtent::Sample`) scans only the first N features of
  the input; `ScanExtent::SamplePerSource` (the web page's sample) scans the first N
  of each source, so every file of a multi-file input is seen.

### 6.1 Sampling in a read

```rust
pub struct SampleOptions {
    pub features_per_layer: u64,     // default 10_000
    pub max_buffer_bytes: u64,       // default 256 MiB
    pub min_typed_values: u64,       // default 100, see 6.2
    pub conservative: bool,          // default true, see 6.2
}
```

- **The sample is taken from the requested layer, not from the start of the file.**
  PRG stores its layers one after another: tens of thousands of `AD_Miejscowosc`
  come first, then `AD_UlicaPlac`, then millions of `AD_PunktAdresowy`. The
  splitter skips the other layers, so the sample is the first `features_per_layer`
  address points, wherever they start.
- The sampled features are buffered. When the sample is full, or the buffer reaches
  `max_buffer_bytes`, or the input ends, the schema is inferred from the sample's
  path tree and **frozen**. The reader's schema becomes known at that moment. The
  buffered features are then emitted first, followed by the rest of the stream.
- Axis-order evidence ([geometry.md](geometry.md#auto-evidence-based-decision)) and
  the CRS for the column metadata come from the same sample.
- The frozen schema is in the read report, in settings-file form. Saving it makes
  the next read of the same kind of data one-pass with a known schema.

A sampled **scan** is simpler: it stops after the first N features of the input,
whatever their layers. Layers that start later are missing from the result, and
layers with few sampled features get weak type evidence. It is a quick look, not
a substitute for a full scan.

### 6.2 Conservative types

A schema can't change after the first batch is written (a Parquet file has a single
schema), so type choices in a sampled schema must be safe for data that hasn't been
seen yet. With `conservative = true`, these adjustments are applied on top of any
preset:

| Rule | Full scan | Sampled, conservative |
|---|---|---|
| Typed columns (anything but string) | any evidence | at least `min_typed_values` non-null values in the sample; otherwise `Utf8View` |
| Integer width | `integers` option | always `Int64` |
| Date-only values | `Date32` | `Date32` (a later timestamp is a feature error) |
| Geometry encoding `Auto` | native type if the scan saw one simple kind | `geoarrow.wkb` (a `Polygon` sample says nothing about later `MultiPolygon`s) |
| Lists | from `max_occurs` | same (a later repetition of a scalar is a feature error) |

### 6.3 Data that doesn't fit

Any schema used by a read can meet data it doesn't describe: a sampled schema, a
settings file from an older release of the data, or a schema written by hand. The
rule is simple: **what the schema describes is read, everything else is not.**

| Situation | Result |
|---|---|
| Element or attribute whose path isn't in the schema | not read, not reported |
| A second value where the schema has one (a scalar column, or one entry per anchor occurrence) | feature error: the column has the wrong type for the data |
| Value doesn't parse as the column's type | feature error (`OnFeatureError`, see [architecture.md](architecture.md#error-handling)) |
| Geometry kind the native column can't hold | geometry error (`OnFeatureError`, `NullGeometry` applies) |

Content the schema leaves out is a choice; a value that doesn't fit the type of a
column the schema does have is a mismatch, and the read doesn't guess. A new scan
brings new elements into the schema and fixes the types. This may be revisited if silent
skipping turns out to hide too much, for example with an opt-in column that
collects unread content.

---

## 7. `--explain`

`xeibe gml scan <src> --explain` prints every field with its reasons, in plain
words, and the evidence (from the PRG sample in `tests/data`):

```
adres2            List(Utf8View)        a list, one item per adres2: it occurs up to 34 times in one feature; the first repeat: source #0, byte 3717, feature 2 (gml:id PL.ZIPIN…)
                                        always a link to another object (xlink:href), never a value itself: the column holds the link, without the leading '#' of links within the file
                                        40 values of text
georeferencja     geoarrow.point        2 geometries (Point), 2D
                                        every geometry fits GeoArrow's native point type
                                        axis order of EPSG:2180: nothing in the file settles the order, so GDAL's rule applies: …
identyfikatorULIC Utf8View              2 values of text
                                        they look like whole numbers, but some would change if stored as such: "08173" would lose its leading zero
lokalnyId         Utf8View              the value sits inside the element AD_IdentyfikatorIIP, which the column skips
wersjaId          Timestamp(µs, "UTC")  2 values, all dates with a time
                                        all in the time zone +02:00: stored as UTC, and the column's metadata keeps the offset (gml:tz_offset)
```

The web page's Schema tab shows the same text.
