# Geometry

How GML geometry elements become GeoArrow columns. The exact list of supported and
planned elements is in [support-matrix.md](support-matrix.md#5-geometry).

References (PDFs in `ogc_schemas/`):
- GML 3.2.1 (OGC 07-036) §10–11;
- GML 3.3 (OGC 10-129r1) §7–8, the compact encodings and TINs;
- GML 3.1.1 (OGC 03-105r1);
- GML 2.1.2 (OGC 02-069);
- GML Simple Features Profile 2.0 (OGC 10-100r3);
- URN definitions (OGC 07-092r3), Name Type Specification (OGC 09-048r7),
  CRS Name Type Specification (OGC 11-135r2).

Where the specs are silent or ambiguous, we follow **GDAL's behaviour**
(`ogr/gml2ogrgeometry.cpp`), because most existing data has been checked against it.
Those places are marked **[GDAL]**.

## Pipeline

```mermaid
flowchart LR
    xml(["GML geometry XML"]) --> parser["<b>xeibe-geom</b> parser"]
    parser --> model["Geometry (xeibe_geom::model)<br/>(implements geo-traits)"]
    model -->|"with target_crs"| convert["<b>xeibe-reproject</b><br/>to the target CRS"]
    convert --> native
    convert --> wkb
    model --> native["geoarrow native builders<br/>(point, linestring, …)"]
    model --> wkb["ISO WKB writer<br/>(geoarrow.wkb)"]
    model --> other["geo / other consumers"]
```

- The internal model follows ISO 19107 closely enough to preserve curves, and its
  simple-feature parts implement `geo-traits`. Curve types are written only by the
  WKB writer.
- The parser works on one geometry at a time, inside the feature currently being
  read, so memory is bounded by the largest single geometry.

## Options

Geometry has few options. All of them are read parameters, kept in the settings
file under `options.geometry`, not in the schema:

```rust
pub struct GeometryOptions {
    pub axis: AxisOrderOptions,       // mode + { srsName → mode } overrides, see CRS and axis order
    pub crs_override: Option<String>, // replaces the CRS from the data
    pub target_crs: Option<String>,   // converts the geometries to this CRS, see Reprojection
    pub no_grids: bool,               // with target_crs: no operation that needs a grid
    pub curves: CurveMode,            // Preserve (default) | Linearize { max_angle_step_deg, max_gap }
    pub primary: Option<String>,      // column name → GeoParquet primary_column
}
```

The scan has one more, `InferenceOptions.geometry_encoding` (below), because the
encoding ends up as the column's type. Everything else is fixed behaviour:

| Behaviour | Rule |
|---|---|
| Dimensions | From the column's type (`geometry(Point)` = XY, `geometry(Point, XYZ)`). A Z value in an XY column is a feature error. WKB columns keep what is written |
| Coordinates of native columns | Always separated (struct), as GeoParquet's native encoding requires |
| One column's srsNames resolve to more than one CRS | Feature error ([CRS metadata](#crs-metadata)); with `target_crs` they all convert ([Reprojection](#reprojection)) |
| Unsupported geometry (splines, grids, …) | Geometry error, handled by `OnFeatureError` ([Unsupported geometry](#unsupported-geometry)) |
| Unclosed ring | Closed, with a warning |
| Too few positions (LineString < 2, LinearRing < 4) | Feature error |
| Gap between segments | Fixed tolerance of 1e-9 × the geometry's extent ([Joining](#joining-segments-and-members)) |

To keep the source GML of a geometry (for example, the parameters of an
`ArcByCenterPoint`), add a `text` column whose path is the geometry property. A
`text` column at an element with children receives its raw XML.

## Column encoding

`InferenceOptions.geometry_encoding` (scan and read sample only; a given schema
already names each column's type):

| Mode | Behaviour |
|---|---|
| `Auto` (default) | Chosen per column from the scan's (or the read sample's) `GeometryStats`. With `curves = Linearize`, curves count as their linear types (`CircularString` → `LineString`, `CurvePolygon` → `Polygon`, …): <br>• one simple kind → its native GeoArrow type (`point`, `linestring`, `polygon`, `multipoint`, `multilinestring`, `multipolygon`) <br>• a kind and its Multi form (Polygon + MultiPolygon) → the Multi type, as GDAL's `PROMOTE_TO_MULTI` does. A single Polygon then reads as a one-part MultiPolygon <br>• anything else (unrelated kinds, curves, unusual kinds) → `geoarrow.wkb` |
| `Wkb` | Always `geoarrow.wkb` (ISO WKB) |

There is no `geoarrow.geometry` (union) output: downstream support is poor, and the
Parquet writer turns it into WKB anyway. Dimensions come from `GeometryStats.dims`:
`xy` or `xyz`. Mixed 2D/3D becomes `xyz`, with Z set to NaN for 2D values.
Measures (`m`) are not part of GML simple geometry.

## Mapping table

| GML | Output (lossless) | Notes |
|---|---|---|
| `Point` | Point | |
| `LineString` | LineString | At least 2 positions (07-036 §10.4.4) |
| `LinearRing` | ring | At least 4 positions; first = last (§10.5.8). See [validation](#empty-invalid-and-degenerate-geometry) |
| `Polygon` (`exterior`/`interior`; GML 2 and deprecated 3.x `outerBoundaryIs`/`innerBoundaryIs`) | Polygon / CurvePolygon | |
| `Curve` with only `LineStringSegment`s | LineString | Segments joined. The shared start point of each following segment is dropped |
| `Curve` with a single arc-type segment | CircularString | |
| `Curve` with mixed segments | CompoundCurve | Consecutive linear segments merge into one LineString part, consecutive arcs into one CircularString part |
| `Arc`, `ArcString` | CircularString | Stored control points copied exactly. See [arcs](#arcs-given-by-points) |
| `Circle` | CircularString, 5 points, closed | See [arcs](#arcs-given-by-points) |
| `ArcByCenterPoint`, `CircleByCenterPoint` | CircularString | Computed. See [arcs](#arcs-given-by-parameters) |
| `ArcByBulge`, `ArcStringByBulge` | CircularString | Computed. See [arcs](#arcs-given-by-parameters) |
| `Ring` (made of `curveMember`s) | ring: LineString / CompoundCurve | The members "shall be contiguous and connected in a cycle" (§10.5.11.1). Members may be nested `CompositeCurve`s |
| `Surface` with one `PolygonPatch` | Polygon / CurvePolygon | |
| `Surface` with several patches | MultiPolygon / MultiSurface | The patches of one surface are "connected" (§10.5.10). They are kept as separate parts, not dissolved |
| `Triangle`, `Rectangle` patches | Polygon | Ring of 4 and 5 positions respectively (§10.5.12.5–6) |
| `PolyhedralSurface`, `TriangulatedSurface`, `Tin` | MultiPolygon / MultiSurface | Every patch a polygon, even one. **[GDAL]** PolyhedralSurface, TIN. See [polyhedral and triangulated surfaces](#polyhedral-and-triangulated-surfaces) |
| A patch (`PolygonPatch`, `Triangle`, `Rectangle`) outside a `Surface` | Polygon | Not schema-valid: a patch is not a geometry. **[GDAL]** Read as a polygon (GDAL makes a `Triangle` a `TRIANGLE`, which we don't have) |
| `OrientableCurve` (`baseCurve`, `orientation`) | curve, reversed if `orientation="-"` | May nest (§10.4.6). A `baseCurve` given by `xlink:href` is read from the feature when it points into it ([references](#geometry-by-reference)) |
| `OrientableSurface` (`baseSurface`, `orientation`) | surface with reversed rings if `"-"` | May nest (§10.5.11) |
| `CompositeCurve` | LineString (if linear) / CompoundCurve | Members form a sequence, each ending where the next begins (§11.2.2.2) |
| `CompositeSurface` | MultiPolygon / MultiSurface | The members are kept, not dissolved |
| `MultiPoint` (`pointMember(s)`) | MultiPoint | |
| `MultiLineString` (GML 2/3.1) / `MultiCurve` | MultiLineString / MultiCurve | |
| `MultiPolygon` (GML 2/3.1) / `MultiSurface` | MultiPolygon / MultiSurface | |
| `MultiGeometry` | GeometryCollection | |
| `Solid` (`exterior`, `interior`) | MultiPolygon / MultiSurface | The faces of its shells: the exterior's, then the interior shells' (cavities), in document order. A shell is GML 3.2's `Shell` or, in GML 3.1, any surface (usually a `CompositeSurface`). See [solids](#solids) |
| `Shell` (GML 3.2) | MultiPolygon / MultiSurface | A surface (`AbstractSurface` substitution group) with a `CompositeSurface`'s content |
| `CompositeSolid`, `MultiSolid` (`solidMember(s)`) | MultiPolygon / MultiSurface | The faces of every member solid. `CompositeSolid` may nest |
| `Envelope` / `Box` as a *property value* | Polygon (5 points) | As `boundedBy`: see type-mapping |
| GML 3.3 `SimplePolygon`, `SimpleRectangle`, `SimpleTriangle` | Polygon | The corners of the one ring. The ring is closed by repeating the first corner unless the last one already repeats it (10-129r1 §7.3), which is not a repair and gives no warning. The number of corners is not checked beyond 3, as for the `Rectangle` and `Triangle` patches. **[GDAL]** (GDAL makes a `SimpleTriangle` a `TRIANGLE`) |
| GML 3.3 `SimpleTrianglePatch` (`gmltin`) among a `Surface`'s patches | Polygon | A `Triangle` patch given by its corners (§8.4) |
| GML 3.3 `SimpleArc`, `SimpleArcString`, `SimpleCircle`, `SimpleArcByCenterPoint`, `SimpleCircleByCenterPoint`, `SimpleArcByBulge`, `SimpleArcStringByBulge` | CircularString | Each is "logically equivalent" to a `Curve` of one `Arc`, `ArcString`, `Circle`, `ArcByCenterPoint`, … segment (§7.6–7.12), and is read as that curve, with that segment's rules. `radius`, `bulge` and the other parameters are in the `gmlce` namespace. GDAL doesn't read these |
| GML 3.3 `SimpleMultiPoint` | MultiPoint | One point per position of its `posList` (§7.13). **[GDAL]** |

Legacy elements are accepted in every version (lenient reading), for example
GML 2's `MultiPolygon` inside a GML 3.2 document. Real data mixes versions.

GML 3.3 keeps GML 3.2's namespace and elements and adds namespaces of its own
(`…/gml/3.3/ce` for the compact encodings, `…/gml/3.3/tin`, …; 10-129r1 Table 1).
A GML 3.3 document is therefore read like a GML 3.2 one. A compact encoding
stands wherever the geometry it abbreviates can: a `SimplePolygon` as a
`surfaceMember` or a property value, a `SimpleArc` as a `curveMember` of a
`Ring`.

### Solids

A solid (`Solid`, `CompositeSolid`, `MultiSolid`, the content of a
`solidArrayProperty`) is the MultiPolygon of the faces that bound it, or a
MultiSurface if a face has arcs. This is how CityGML's `lod1Solid` …
`lod4Solid` are read. ISO WKB's PolyhedralSurface, which GDAL makes of a
solid, would hold the same polygons, but GeoParquet's geometry types, GEOS and
shapely have no such type; a MultiPolygon Z is read by all of them, and QGIS
draws it in 3D. The faces keep their orientation (`OrientableSurface` with
`orientation="-"` is reversed, as everywhere).

What is lost: that the faces close a volume, and which faces bound a cavity
(an `interior` shell's faces follow the exterior's in the same MultiPolygon).
Faces without `srsDimension` follow the [dimension rule](#dimension) like any
other geometry, so they are 2D unless the CRS says otherwise; GDAL reads a
solid's coordinates as 3D. An empty `Solid` is an empty MultiPolygon.

### Polyhedral and triangulated surfaces

`PolyhedralSurface`, `TriangulatedSurface` and `Tin` are surfaces whose
patches are polygons and triangles (§10.5.11–12; `polygonPatches` and
`trianglePatches` in GML 3.1, `patches` in 3.2). They are read like a
solid's faces, for the same reasons: always a MultiPolygon (a MultiSurface if
a polygon patch has arcs), even with one patch, where GDAL makes a
PolyhedralSurface or a TIN. This is how CityGML's relief (`dem:TINRelief`'s
`tin`) and PLATEAU's DEM tiles are read. Empty patches are left out, and a
surface without patches is empty, as a `Surface` without them is (GDAL
rejects it). A `Tin`'s `stopLines`, `breakLines` and `maxLength` say how its
triangles were made and are left out; a `Tin` given only by its
`controlPoint`s would need a triangulation, and is a geometry error. GML 3.3's
`gmltin:TIN` is a different encoding (`tinElement`s), and unsupported.

### Geometry by reference

A member property inside a geometry (`surfaceMember`, `curveMember`,
`pointProperty`, `exterior`, `baseSurface`, `solidMember`, …) may give its
geometry by `xlink:href` instead of inline. CityGML does this in most solids:
the shell's `surfaceMember`s point at the polygons written under the
building's `boundedBy` wall and roof surfaces. Such a member is **read from the
feature** when its href names an element of the same top-level feature:

- The href is `#id`, or a bare `id` (some producers leave out the `#`) that is
  a `gml:id` in the feature. The feature is everything in its member element,
  so building parts and boundary surfaces are in it. A row of a
  [nested type](schema-inference.md#citygml-nested-city-objects) (a wall, an
  IndoorGML room) follows references anywhere in its top-level feature, not
  only inside its own element: an IndoorGML document is one feature, in which
  a door's far side is an `OrientableSurface` over the near side's polygon,
  in another boundary.
- The element is read in place of the member, by a second reader over the same
  bytes. Orientation, the axis decision, linearization and reprojection apply
  to it as to inline geometry. It inherits the srsName and srsDimension of the
  reference, and its own srsName follows the usual rule.
- The feature's ids are indexed on the first reference followed in it, by one
  pass over its bytes. Features without references don't pay for it. The rows
  of a nested type share their feature's index, built once.
- References are followed inside followed geometries, up to 8 deep
  (`xeibe_geom::refs::MAX_REFERENCE_DEPTH`). A cycle, or a deeper chain, is an
  invalid geometry.
- An href that names nothing in the feature (another document, a URN, an id
  in another feature, such as a wall shared with the neighbouring building) is
  a geometry error ("geometry given by reference"), handled by
  `OnFeatureError`. One such member makes the whole geometry an error: a solid
  is never written with some of its faces missing.
- A polygon that is referenced and also written inline elsewhere is output in
  both places: Arrow values can't share geometry.

The scan follows references the same way, so a solid made only of references
counts with its faces' kind and dimension, not as a geometry by reference.

A geometry **property** given only by `xlink:href` is followed the same way.
CityGML 3.0 does this for geometry it reuses: a building's footprint
`<lod0MultiSurface xlink:href="#…ground…multisurface"/>` is its ground
surface's MultiSurface, and a surface's `lod3MultiSurface` may be its LoD2
one. The href may name the geometry element, or a property with a `gml:id`,
whose geometry (or its own href, in turn) is taken. The scan follows it too,
so a property that is never inline but always a link to a geometry of the
feature is a geometry column, not text.

Where such a link leads out of the feature, a property can't be read whole
without it, unlike a solid's face:

- The geometry is null there, and the property's links are kept in a text
  column (`<property>/@href`, without the `#`): it holds every link of the
  property, followed or not, so nothing is lost. The scan adds that column
  when it saw a link it couldn't follow; an implicit geometry's template,
  given by reference in every tree but the one that holds it, is the common
  case ([implicit geometry](#implicit-geometry)).
- With a schema that has no such column (the scan saw no link out of the
  feature), one is a feature error, as any value the schema can't hold.
- A property that never holds geometry, such as PRG's `adres2` links to
  other features, stays a text column. After 16 links of a property that
  lead out of the feature, the scan stops following that property's links,
  unless it has seen geometry there: following builds the feature's id
  index, which a file of a million such links shouldn't pay for.

Nothing outside the feature is followed: there is no document-wide index and
nothing is fetched. The one exception is an implicit geometry's template,
which a placed implicit geometry looks up in the whole source
([implicit geometry](#implicit-geometry)); its template column still follows
the rules above.

### Implicit geometry

CityGML places repeated objects (trees, street furniture, wind turbines) with
an `ImplicitGeometry`: a **template** geometry in local coordinates
(`relativeGMLGeometry` in CityGML 1.0 and 2.0, `relativeGeometry` in 3.0),
a 4×4 `transformationMatrix` (16 numbers, row by row) and a
`referencePoint` in the dataset's CRS. The real position of a template
coordinate is M·(x, y, z, 1) + referencePoint (12-019 §8.3). One template is
usually written inline in one feature and given by `xlink:href` in every
other feature that uses it, sometimes a feature further on in the file.

The property that holds the implicit geometry (`lod2ImplicitRepresentation`,
…) is a geometry column: the template **placed**. Its parts are columns too,
as they are written.

#### The placed geometry

The column is named after the property and has the reference point's CRS,
axis decision and kind of geometry the template has, so it is an ordinary
geometry column: it is converted with `target_crs`, is part of the layer's
extent and is GeoParquet's primary column when it comes first. For each
position of the template:

- The matrix multiplies (x, y, z, 1); a template without heights has z = 0,
  and keeps its dimension. Without a `transformationMatrix` (it is
  optional), the template is only moved.
- The reference point is added **as it is written**, before its axis
  decision: the matrix's x and y are the reference point's first and second
  axes. The standard says the reference point "defines the CRS to which the
  world coordinates belong after the application of the transformation",
  and its coordinates are written in that CRS's axis order. So with a CRS
  written northing first, x is northing, and the placed geometry is swapped
  with the reference point when that is swapped. The data at hand can't
  tell this from x being easting: Poznań's trees (EPSG:2177, written
  easting first anyway) are scaled alike in x and y, and Hamburg's wind
  turbines, which are rotated, are in a CRS that is easting first.
- A circular arc stays an arc through its three points placed, which is
  exact only for a matrix that rotates and scales every direction alike;
  for any other, linearize (`--linearize`).

The template comes from the implicit geometry itself, from elsewhere in the
feature ([geometry by reference](#geometry-by-reference)), or else from the
source's **template table**: the first time a feature needs a template
outside itself, the source is read once more from the start, and the XML of
every inline template (a `relativeGMLGeometry` without a link) is kept by
its `gml:id`. Every feature, of any layer, counts, and whether the template
comes before the tree that uses it or after, or in a chunk another worker
reads, the result is the same. A template is parsed once per read, the
first time a feature needs it, and its XML is then let go.

- A link to a template the source doesn't have gives no placed geometry
  and a warning (`ImplicitTemplate`; in Python a `TemplateWarning`, once
  per template), not a feature error: the template's own columns are
  still read.
- A source that can't be read twice (stdin) has no table: only templates
  inside each feature are placed, and the others are warned about the same
  way.
- A template that can't be parsed is a geometry error of the features that
  use it.
- The table is made only when a column places implicit geometry: a
  geometry column whose path ends at a CityGML `…ImplicitRepresentation`
  property. A settings file without that column reads as before, without
  the second pass.

The cost is that pass and the size of the output: every tree holds a copy
of its template. With Hamburg's 67 wind turbines (45 MB, 23 templates of
about 2 MB of XML each, 309,000 template positions placed as 885,000), a
conversion to Parquet took 0.91 s and 111 MB on one thread, 0.35 s and up
to 206 MB on 12, against 0.45 s and 61 MB, and 0.12 s and 84 MB, unplaced;
the pass itself took 0.1 s. Layers without implicit geometry read as before.

#### The template and its parts

The template is read as it is written, unplaced:

- Its geometry inherits **no srsName** (only the srsDimension) from the
  collection or the feature, is **never swapped** by an axis decision and is
  **not reprojected** with `target_crs`: local coordinates have none of
  these. Its column has no CRS in its GeoArrow metadata, and is never
  GeoParquet's primary column while another geometry column has a CRS
  ([several geometry columns](#several-geometry-columns)).
- Its positions are no axis-order evidence for the dataset's CRS and no part
  of the layer's extent.
- Its `gml:id` is a column (`<property>/*/@id`, e.g.
  `relativeGMLGeometry.@id`), whatever `geometry_id` says, and the
  `xlink:href` of the features that refer to it in another feature is one
  too (e.g. `@href`, without its `#`), as for any
  [geometry property by reference](#geometry-by-reference) that leads out of
  the feature. The two join in SQL. In this column, a template in another
  feature is null.
- `referencePoint` is an ordinary Point column, and `transformationMatrix`
  is text: in DuckDB, `string_split(trim(transformationMatrix), ' ')::DOUBLE[]`.

### Joining segments and members

The standard requires each segment (or composite/ring member) to start exactly where
the previous one ended (07-036 §10.4.5, §11.2.2.2). When joining:

- If the start point equals the previous end point exactly, it is dropped.
- If they differ by no more than a fixed tolerance of 1e-9 × the geometry's
  extent, the start point is dropped and a warning is counted. Otherwise both points
  are kept and a warning is logged.
- **Stored coordinates always win over computed ones.** When a computed arc endpoint
  (see below) meets a stored coordinate, the stored value is used. Rounding errors
  from computed arcs therefore never move points that were in the source data.

## Arcs given by points

These are **lossless**: every coordinate from the source is kept exactly.

| Element | Rule | Output |
|---|---|---|
| `ArcString` | Uses "circularArc3Points". Number of positions = `2 × numArc + 1` (§10.4.7.5) | CircularString with the same points |
| `Arc` | An ArcString with `numArc = 1`, i.e. 3 positions (§10.4.7.6). **[GDAL]** Any odd count ≥ 3 is accepted, because `Arc` with 5 or more positions occurs in real data | CircularString |
| `Circle` | 3 distinct, non-collinear points. The arc continues past the third point until it reaches the first (§10.4.7.7) | **[GDAL]** Closed CircularString `p1 p2 p3 m p1`, where `m` is the midpoint of the arc from `p3` back to `p1`. The three source points are kept, the direction of travel is preserved, and only `m` is computed |

A wrong number of positions (even, or fewer than 3) is an error for that feature,
handled by `OnFeatureError`. A `numArc` that doesn't match the number of positions
gives a warning, and the positions are used.

## Arcs given by parameters

The source stores parameters (center, radius, angles, bulge), not points on the arc.
The CircularString control points have to be **computed**, so the output is exact
only up to floating-point rounding. The original parameters are **not** kept. To
keep the source XML alongside the geometry, add a `text` column whose path is the
geometry property.

### `ArcByCenterPoint` and `CircleByCenterPoint`

Spec (§10.4.7.10–11): a center point (`pos`), `radius` (with `uom`), and `startAngle` /
`endAngle`, described as the "bearing" at the start and end. **Only allowed in 2D.**
`CircleByCenterPoint` has identical start and end angles. The standard does not say
which direction angle 0 points or which way the angles turn. The Simple Features
profile (10-100r3 §8.4.4.11.2, Table 6) explicitly allows `CircleByCenterPoint`.

**[GDAL]** interpretation, which we adopt:

| CRS kind | Angles | Arc | Output |
|---|---|---|---|
| Projected or unknown | Degrees, counter-clockwise from the +x (east) axis (mathematical convention). `uom` of angles: `deg` (default) or `rad` | From `startAngle` to `endAngle` through their mean angle, so the arc turns counter-clockwise if `end > start` and clockwise otherwise | CircularString: `start, mid, end` |
| Projected, radius `uom` is a length unit | — | Radius converted: `uom` → metres → the CRS's linear unit | — |
| `CircleByCenterPoint`, projected | — | Full circle | CircularString with 5 points: west, north, east, south, west (clockwise, as in GDAL) |
| **Geographic** CRS with the radius in a length unit (aviation/AIXM data) | Bearings: clockwise from north (the Eurocontrol interpretation used by GDAL) | A circle on the ellipsoid (geodesic distance), which can't be represented as a CircularString in lon/lat | **Lossy.** Linearized along the geodesic with the `Linearize` step `max_angle_step_deg` (default 4°, as GDAL). Status 🤔 Considering |

### `ArcByBulge` and `ArcStringByBulge`

Spec (§10.4.7.8–9): the start and end points of each arc, plus `bulge` and `normal`
per arc. The number of positions is `numArc + 1`, and the mid-arc points are computed.
GML 3.2.1 refers to ISO 19107:2003 §6.4.17 for the definition. GML 3.1.1's schema
quotes it in its annotations (`gml/3.1.1/base/geometryPrimitives.xsd`, in
`ogc_schemas/`):

> The midpoint of the resulting arc is given by: midPoint = ((startPoint +
> endPoint)/2.0) + bulge*normal

> In a 2D coordinate system, there are only two possible directions for the normal,
> and it is often given as a signed real, indicating its length, with a positive sign
> indicating a left turn angle from the chord line, and a negative sign indicating a
> right turn from the chord. […] The normal is usually a unit vector, but this is not
> absolutely necessary. If the normal is a zero vector, the geometric object becomes
> equivalent to the straight line between the two end points.

So, for each arc with chord `p0 → p1`:

- `mid = (p0 + p1) / 2`;
- a `normal` of one number `n` is the vector of length `n` perpendicular to the
  chord, rotated 90° counter-clockwise from `p1 − p0` (a left turn) when `n` is
  positive. A `normal` of two or more numbers is the vector itself (its first two
  components; a third, for an arc in 3D, is not used). **[GDAL]** 3.13 reads only
  the first number, which turns a vector normal such as `0 1` into a straight line;
- the arc's middle control point is `mid + bulge × normal`. A zero normal or bulge
  puts it on the chord: a degenerate arc, which linearizes to the chord;
- it is computed in the coordinates **as written**, before the axes are swapped: the
  formula is in the CRS's own coordinates, so for a CRS written y/x, "left" turns
  from the first axis written toward the second. **[GDAL]** does the same (checked
  with 3.13 on an arc in `urn:ogc:def:crs:EPSG::4326`). Center-point arcs differ:
  their angles are measured from +x after the swap, as GDAL's arcs meet their
  neighbours (`parse_curves.rs`, `arc_angles_are_measured_in_output_order`).

The tests work out each expected arc from this definition alone
(`crates/xeibe-geom/tests/it/parse_curves.rs`, `arcs.rs`, `gml33.rs`).

## Coordinates

| Encoding | Versions | Rules |
|---|---|---|
| `<gml:pos>` | 3.x | One position |
| `<gml:posList>` | 3.x | `srsDimension`, `count`. If `count` is present, `srsDimension` must be too (§10.1.4.2). Number of values = dimension × count |
| `<gml:posList dimension="…">` | **3.0 only** | Legacy attribute. 3.1.1 already uses `srsDimension`. Accepted as a synonym |
| `<gml:coordinates>` | 2, 3.x (deprecated) | Attributes `decimal` (default `.`), `cs` (default `,`), `ts` (default space) (02-069 §4.3.1). When `ts` is whitespace, any run of whitespace separates tuples (lenient) |
| `<gml:coord><X/><Y/><Z/></gml:coord>` | 2, 3.1 (deprecated) | |
| `<gml:pointProperty>` / `<gml:pointRep>` in a LineString or ring | 3.x | Inline points only. Mixing with `pos` is allowed (§10.1.4.3–4). A point given by `xlink:href` is read from the feature when it points into it ([references](#geometry-by-reference)) |

The Simple Features profile only allows `pos` (for Point and CircleByCenterPoint) and
`posList` (for everything else) (10-100r3). The reader accepts all of the forms
above anyway.

Numbers are parsed with a fast float parser straight from the byte buffer, without
creating intermediate strings.

### Dimension

The standard says `srsDimension` "is derived from the coordinate reference system"
and must be omitted when `srsName` is omitted (07-036 §10.1.3.2). The effective
dimension is determined in this order:

1. `srsDimension` on the `pos`/`posList`;
2. `srsDimension` on the nearest ancestor geometry;
3. the dimension of the CRS, from the built-in EPSG table (e.g. EPSG:4979, compound CRSs → 3;
   a compound's part after the first counts 1 even when it names no known CRS, as
   those parts are vertical, temporal or parametric);
4. for `pos`: the number of values; for `posList` with `count`: values ÷ count;
5. otherwise 2.

Rule 4 means a `posList` without `srsDimension` or `count` in an unknown 3D CRS is
read as 2D. This happens in real data and can't be detected reliably. The reader
warns when the number of values isn't divisible by 2 but is divisible by 3.

### srsName inheritance

The CRS of a geometry comes from the nearest declaration (07-036 §10.1.3.2, §10.1.4.1;
10-100r3 §8.4.4.11.3):

```
wfs:/gml:FeatureCollection boundedBy/Envelope/@srsName     (collection level)
  → feature boundedBy/Envelope/@srsName                    (feature level)
    → geometry root @srsName
      → member / patch / segment geometries @srsName
        → pos / posList @srsName                            (rare)
```

In GML 2, `srsName` may appear only on the outermost geometry (02-069 §4.3.4).

`srsDimension` follows the same chain. The collection's `boundedBy` is
`gml:boundedBy` or, in WFS 2.0, `wfs:boundedBy`. In a WFS 2.0 response with
several queries, each inner collection's `boundedBy` applies to its own
features and the outer one to the rest. `gml:Null` (`gml:null` in GML 2)
declares nothing. An envelope whose corners can't be read still passes on its
srsName and srsDimension. The collection's envelope, as written, is also the
dataset extent that a scan reports (`ScanResult::extent`, `xeibe gml scan`).

## CRS and axis order

**Terminology.** *srsName* (in code `srs_name`, `SrsName`) is the attribute string
as written in the file, with surrounding whitespace trimmed, e.g. `EPSG:2180` or
`urn:ogc:def:crs:EPSG::2180`.
*CRS* is the coordinate reference system it resolves to (`CrsRef`, e.g. EPSG 2180).
Different srsNames can resolve to the same CRS. Two cases are kept apart:

- **Unknown srsName**: missing, or in no recognised form (see
  [srsName forms](#srsname-forms-crsheuristic)). Read as written (x/y), with an
  `UnknownSrs` warning in the read report.
- **Unknown CRS**: the srsName is recognised and names a code, but the code is
  not in the [CRS table](#crs-axis-order-table), so its axis order isn't known.
  Wherever a mode needs it (`Crs`, `CrsHeuristic` for URN/URI forms, `Auto`'s
  range check and fallback), x/y is assumed, with an `UnknownCrs` warning in the
  read report. Other `Auto` evidence (`axisLabels`, WFS context, producer quirks)
  still applies. The column metadata still names the CRS (e.g. `EPSG:98765`).
  Adding the code to a user-supplied CRS table removes the guess.

Axis order is the least reliable part of real-world GML. The standards say
coordinates follow the CRS's axis order (e.g. EPSG:4326 = latitude, longitude). Many
producers ignore that, some follow it only for certain srsName forms, and a few swap
inconsistently. So axis handling is configurable. Output is always normalized to
**x/y (easting/longitude first)**, as GeoArrow and GeoParquet expect. The mode only
decides how the *source* order is interpreted.

### Modes

```rust
pub enum AxisOrderMode {
    /// Coordinates are x/y (easting/longitude first) as written. Never swap.
    XY,
    /// Coordinates are y/x: swap the first two ordinates of every position.
    YX,
    /// Follow the CRS's axis order (EPSG table) for every srsName form, including "EPSG:XXXX".
    Crs,
    /// Decide by srsName form: short form and legacy URL → x/y; URN/HTTP URI → CRS order.
    /// This is GDAL's default behaviour (see table below).
    CrsHeuristic,
    /// Decide by the GML version *each geometry element is encoded in* (not the document
    /// header): GML 2-style geometry → `gml2` mode, GML 3-style geometry → `gml3` mode.
    GmlVersion { gml2: Box<AxisOrderMode>, gml3: Box<AxisOrderMode> },
    /// Collect evidence (scan, or the first features of a read) and decide per key.
    Auto,                                                    // default
}
```

| Mode | CLI (`--axis-order`) | Settings file (`"axis": …`) |
|---|---|---|
| `XY` | `xy` | `"XY"` |
| `YX` | `yx` | `"YX"` |
| `Crs` | `crs` | `"Crs"` |
| `CrsHeuristic` | `crs-heuristic` | `"CrsHeuristic"` |
| `GmlVersion` | `gml-version` (= `gml2: XY, gml3: Crs`) | `{ "GmlVersion": { "gml2": "XY", "gml3": "Crs" } }` |
| `Auto` | `auto` | `"Auto"` |

The rule "GML 2 always x/y, GML 3 → CRS decides" is
`GmlVersion { gml2: XY, gml3: Crs }`. It can also be combined with the srsName
heuristic, as `gml3: CrsHeuristic`.

**The mode alone is enough.** `--axis-order yx` or `"axis": "YX"` applies to every
geometry in the input, whatever its srsName. Inputs almost always use one CRS: in the
corpus, only 4 of 1,575 documents with an srsName have more than one, and only 2 of
those mix different CRSs. Overrides (below) exist for those cases.

**The GML version (dialect) is detected per geometry element**, because GML 2 and GML 3.1 share
one namespace and real files mix encodings:

| GML 2 dialect | GML 3 dialect |
|---|---|
| `coordinates` or `coord` as the coordinate carrier, `outerBoundaryIs`/`innerBoundaryIs`, `Box`, GML 2 geometry properties | `pos`, `posList`, `pointProperty`, `exterior`/`interior`, `Curve`, `Surface`, `Envelope`, anything in the `…/gml/3.2` namespace or a GML 3.3 one |

`gml:coordinates` inside a GML 3 structure (e.g. a `Polygon` with `exterior`)
counts as **GML 3**. A deprecated coordinate encoding doesn't make the geometry
GML 2. The dialect of the outermost geometry element decides for the whole
geometry. Envelopes (`boundedBy`) are classified the same way.

### Decision key and scope

Decisions are made **per decision key**, never per feature. Flipping the order
feature by feature would silently scramble data.

```
decision key = (source, srsName string as written (trimmed), dialect)
```

- *source* = one file, or one WFS endpoint + type name. All pages of one WFS
  request sequence share a decision.
- Evidence (below) is collected per key by a scan, or, in a read, from the features
  buffered before the first batch: the sample when the schema is inferred, or the
  first `sample.features_per_layer` features when it is given. The read then applies
  one decision per key, and `--explain` shows it.
- `xeibe gml scan` writes its decision into the settings file as a plain mode
  (`"axis": "YX"`), so later reads with the file don't gather evidence at all. Only
  if keys were decided differently does it add overrides, one per srsName that differs
  from the most common decision.

**Overrides**, for inputs that mix srsNames needing different treatment, are keyed
by the srsName as written: case and spelling matter, only surrounding whitespace
is ignored (on the override's key as well). Matching by the resolved CRS instead
would make it impossible to treat two spellings of one CRS differently, which is
the case overrides exist for. That is all the scan ever writes:

```rust
pub struct AxisOrderOptions {
    pub mode: AxisOrderMode,                           // applies to everything
    pub overrides: IndexMap<String, AxisOrderMode>,    // srsName → mode; usually empty
    pub crs_table: Option<CrsTable>,                   // extra CRS facts; from code only, not in the settings file
}
```

Example: `--axis-order auto --axis-override 'EPSG:4326=yx'`. In the settings file,
`"axis"` is then an object: `{ "mode": "Auto", "overrides": { "EPSG:4326": "YX" } }`.
Layers are read one at a time, and a dialect-dependent rule is the `GmlVersion`
mode, so neither needs a selector.

### srsName forms (`CrsHeuristic`)

| Form | Example | Source | Order under `CrsHeuristic` |
|---|---|---|---|
| Short / CURIE | `EPSG:2180` | common; WFS 1.1 required format | **as written (x/y)** — see below |
| Legacy URL | `http://www.opengis.net/gml/srs/epsg.xml#2180`; GeoServer's `…/crs.xml#84`, `…/ogc.xml#84` for CRS84 | GML 2, WFS 1.0/1.1; GeoServer in every version, exactly when it writes x/y | as written (x/y) |
| OGC URN | `urn:ogc:def:crs:EPSG::2180` | 07-092r3 | **authority order** |
| Versioned URN | `urn:ogc:def:crs:EPSG:6.6:4326` | 07-092r3 | authority order (version ignored) |
| Experimental URN | `urn:x-ogc:def:crs:EPSG::4326`, `urn:x-ogc:def:crs:EPSG:4326` | GML 3.1/early 3.2, GeoServer WFS 1.1 | authority order |
| WFS 1.1 URN | `urn:EPSG:geographicCRS:4326` | 04-094 §9.2 | authority order |
| OGC HTTP URI | `http://www.opengis.net/def/crs/EPSG/0/2180` | 09-048r7, 11-135r2 | authority order |
| HTTP URI, KVP form | `http://www.opengis.net/def/crs?authority=EPSG&version=0&code=4326` | 11-135r2 | authority order (P2) |
| CRS84 / CRS83 / CRS27 | `urn:ogc:def:crs:OGC:1.3:CRS84`, `http://www.opengis.net/def/crs/OGC/1.3/CRS84` | 07-092r3 Table | lon/lat (x/y) in every mode except `YX` |
| Compound URN | `urn:ogc:def:crs,crs:EPSG::4269,crs:EPSG::5713`; parts may be [names](#crs-names) (`crs:PL-KRON86-NH`) | 07-092r3 §7.5 | horizontal part's order; the height stays third |
| Compound URI | `http://www.opengis.net/def/crs-compound?1=…&2=…` | 11-135r2 | as compound URN |
| PROJ compound | `EPSG:25832+7837`, `EPSG:25832+EPSG:7837` | PROJ/GDAL; what `crs_override` users write, and the `authority_code` fallback | short form (x/y) |
| AdV (German surveying) URN | `urn:adv:crs:ETRS89_UTM32` (→ EPSG:25832), `urn:adv:crs:ETRS89_UTM32*DE_DHHN2016_NH` (compound, `*` joins horizontal and vertical) | ALKIS/NAS, XPlanung (250 docs in corpus) | via a built-in AdV → EPSG mapping; authority order (all AdV UTM CRSs are easting-first) |
| Bare EPSG code | `25833` | seen in corpus | treated as short form |
| CRS names | `PL-1992` (→ EPSG:2180), `osgb:BNG` (→ EPSG:27700), `AUT-GK31-5` | seen in corpus and in GUGiK's 3D building models | as the code they name ([CRS names](#crs-names)); `AUT-GK31-5` names none, so unknown |
| Unknown / missing | — | — | as written. Warning in the read report |

#### CRS names

A name can stand wherever a CRS can: as the whole srsName, or as a part of a
compound (`crs:PL-KRON86-NH` in a compound URN, either side of the AdV `*` or
PROJ's `+`). Names are looked up ignoring case, in two tables:

1. our own list in `xeibe-geom`, for names real data uses that EPSG lacks or
   spells otherwise: the AdV register (`ETRS89_UTM32`, `DE_DHHN2016_NH`, …),
   `PL-KRON86-NH` (EPSG says `PL-KRON86`), `osgb:BNG`, `CRS:84`;
2. EPSG's own aliases (table `epsg_alias`: its abbreviations and former names,
   INSPIRE, EuroGeographics and national identifiers such as Poland's `PL-1992`,
   `PL-2000/15`, `PL-EVRF2007-NH`), generated into `xeibe-crs` with the CRS
   table. Only aliases that name one CRS are kept: 6,590 of 7,476. An alias
   shared by several codes keeps the one that isn't deprecated, if there is
   one; `PL-ETRF2000`, which EPSG gives to three live CRSs, is left out. So are
   numbers (ISO Geodetic Register codes, which would read as EPSG codes) and
   aliases that are another CRS's current EPSG name. EPSG's names themselves
   are never matched: they change between releases.

A compound part that names no known CRS is kept as written
(`CrsRef::Unresolved`) and the compound keeps its known parts:
`urn:ogc:def:crs,crs:EPSG::2180,crs:PL-XYZ` reads as EPSG:2180, whose axis
order and PROJJSON apply, with an `UnknownCrs` warning naming `PL-XYZ`. An
srsName with no known part at all has no CRS. An empty part is malformed.

The name tables can't be extended by users. For a name they don't know
(`AUT-GK31-5`), give the CRS and the axis order yourself:
`--crs EPSG:31255 --axis-order xy` (`crs_override` and `axis` in the settings
file), or `--axis-override 'AUT-GK31-5=xy'` when the input mixes it with other
srsNames. A name seen in real data belongs in the built-in list in
`xeibe-geom` (`crs.rs`, `NAMES`).

#### The short-form problem

OGC's current naming policy defines the CURIE `EPSG:4326` as
*equivalent* to `http://www.opengis.net/def/crs/EPSG/0/4326`, which would mean
authority axis order (09-048r7 §5.3.3). That policy is much newer than most GML
producers. In practice, `EPSG:XXXX` in GML has meant x/y (traditional GIS order) for
two decades. Examples: GeoServer WFS 1.0 output, and our PRG data
(`EPSG:2180`, coordinates easting-first). `CrsHeuristic` follows the practice.
`Crs` follows the policy.

### `Auto`: evidence-based decision

For each decision key, the scan or read sample collects evidence. The strongest *decisive*
evidence wins:

| # | Evidence | Strength | Notes |
|---|---|---|---|
| 1 | User override matching the key | final | |
| 2 | `axisLabels` on the geometry, e.g. `axisLabels="Lat Long"` or `"x y"` (07-036 §10.1.3.3) | decisive | Declares the order explicitly. Label table: `Lat`/`φ`/`N`/`Northing`/`y` first → y/x |
| 3 | **Coordinate range check** against the CRS's valid area (from the EPSG area of use, projected into the CRS) | decisive only if *exactly one* of {as written, swapped} fits the sampled extent | Clear-cut where the easting and northing ranges are far apart, as in the PL-2000 zones (EPSG:2177: eastings 6.39–6.61 million, northings 5.47–6.20 million) and UTM zones in Europe. **Inconclusive** for projected CRSs whose easting and northing ranges overlap (EPSG:2180), and for EPSG:4326, whose area of use is the whole world: it then only rejects an ordinate above 90. A projected CRS's area is EPSG's box in degrees put through the CRS's projection when the check first asks for it (`CrsTable::area_of_use`, by `xeibe-reproject`, on the CRS's own ellipsoid); the check abstains where that can't be done: a box across the antimeridian, and axes other than easting and northing (south-orientated Transverse Mercator, Krovak's southing and westing) |
| 4 | Known producer quirks (fingerprint of the root element's namespaces) | strong | Three so far: FME (the root declares the FME namespace) → authority order for the short form (**[GDAL]**); MapServer WFS 1.1 (`mapserver.gis.umn.edu` namespace) → authority order for the short form (see [below](#observed-in-real-services)); and GUGiK's 3D models (a CityGML root with the compound URN `urn:ogc:def:crs,crs:EPSG::2180,crs:…`) → x/y. Other producers (ArcGIS, specific GeoServer versions) are not fingerprinted yet |
| 5 | **GML 2 dialect** (the detection table above), whatever the srsName says | strong | GML 2 predates the authority-order policy: 02-069 has no axis-order concept and every GML 2 producer writes x/y. This is the `GmlVersion { gml2: XY, … }` rule used as evidence. It needs nothing but the geometry, so it is the only strong evidence available for a plain file |
| 6 | WFS context: version, the response's srsName form and the form *we requested* | strong | 1.0 → x/y; 1.1 and 2.0 with a legacy URL in the response → x/y (GeoServer writes that form exactly when its coordinates are x/y, see [below](#observed-in-real-services)); 1.1 with a URN in the response → authority, otherwise by the form we requested (`EPSG:` → x/y, URN → authority); 2.0 → authority. Known on a live WFS read, which begins with `GetCapabilities` ([wfs.md](wfs.md#flow)). When a saved response is read as a file, take the version from `xsi:schemaLocation` (`…/wfs/1.0.0/…`, or the `VERSION=` of the `DescribeFeatureType` URL) — the WFS 1.0 and 1.1 namespaces are identical and neither response carries a `version` attribute |
| 7 | Envelope consistency: the collection/feature `boundedBy` and the `BBOX` we sent must match the geometry under the chosen order | supporting | Only used to break ties and to raise warnings |
| 8 | `CrsHeuristic` rule | fallback | |

- The range check needs raw coordinates. Evidence gathering therefore reads the **first
  position of every geometry**, which is cheap, instead of skipping coordinates
  entirely. It keeps a bounding box per decision key, in *as written* order.
- The range check knows only what the CRS declares. It cannot use **where the data
  came from**: that a file holds French stations, or Polish parcels, is provenance a
  reader doesn't have. (`tests/data/samples.toml` does record it, per sample, in
  `axis_places` — which is why the axis order in `samples.json` is ground truth that
  tests may assert against, and `Auto`'s own output never is. See
  [testing.md](testing.md#two-kinds-of-test).)
- Evidence 5 exists because rows 2 and 3 are so often silent on a file with no
  request behind it. Worked example,
  `tests/data/samples/wfs/fr-sandre-stations-wfs100-urn-lonlat.xml`: a
  `<gml:Point srsName="urn:ogc:def:crs:EPSG::4326">` whose `<gml:coordinates>` read
  `45.127806,-12.807975`, a station in Mayotte written lon/lat although the URN
  promises authority order. No `axisLabels` (row 2 needs GML 3); both orders are legal
  latitudes (row 3); no quirk for this server (row 4); the envelope is written in the
  same order as the geometry, so it agrees either way (row 7); and the fallback (row 8)
  reads the URN and swaps, putting the station in the Atlantic — which is what GDAL
  3.13 does with it. The `<gml:coordinates>` carrier makes it GML 2 dialect, and row 5
  decides it correctly on its own.
- When evidence contradicts the chosen rule, for example a range check that says
  "swapped" while the srsName heuristic says "as written", `Auto` takes the stronger
  evidence and **always** reports the conflict. `xeibe gml scan` prints these conflicts
  first.
- `Auto` always uses all of the evidence above; there are no switches for single
  rows. When nothing is decisive, the `CrsHeuristic` fallback applies with a
  warning. To decide differently, use a fixed mode.

### Observed in real services

Measured on 2026-09-19 with the corpus in `example_data/wfs/` (first coordinate of
the same feature type requested in each WFS version):

| Producer | WFS | srsName written | Actual order | Matches `CrsHeuristic`? |
|---|---|---|---|---|
| GUGiK MapServer (`xmlns:ms="http://mapserver.gis.umn.edu/mapserver"`) | 1.0.0 | `EPSG:2180`, `…/gml/srs/epsg.xml#2180` | x/y (easting first) | yes |
| GUGiK MapServer | **1.1.0** | **`EPSG:2180`** (short form) | **y/x (authority order)** | **no** |
| GUGiK MapServer | 2.0.0 | `urn:ogc:def:crs:EPSG::2180` | y/x (authority order) | yes |
| GUGiK INSPIRE services (`wss/service/wfs*/guest`) | 2.0.0 | `http://www.opengis.net/def/crs/EPSG/0/4258` | lat/lon (authority order) | yes |
| GUGiK INSPIRE `wfsBU` | 2.0.0 | **`http://www.opengis.net/gml/srs/epsg.xml#4258`** (legacy URL) | **lat/lon (authority order)** | **no** |
| PRG file download (`example_data/PRG-*`) | — | `EPSG:2180` | x/y | yes |
| GUGiK 3D building models, CityGML 2.0 (`example_data/downloads/geoportal.gov.pl/…/gugik-3d_*`, checked 2026-12-12: LoD2 2017 of 10 powiaty, LoD1 2019, 2021, 2022, 2024) | — | **`urn:ogc:def:crs,crs:EPSG::2180,crs:PL-KRON86-NH`** (LoD2, LoD1 2019), **`…,crs:PL-EVRF2007-NH`** (LoD1 2021, 2022), **`…,crs:EPSG::9651`** (LoD1 2024) | **x/y** | **no** |
| GUGiK 3D tree models, CityGML 2.0 (2023) | — | `EPSG:2180` | x/y | yes |
| GEOPOZ, Poznań's 3D model, CityGML 2.0 exported by FME (`sip.poznan.pl/model3d`, 2026) | — | **`urn:ogc:def:crs:EPSG::2177`** | **x/y** | **no**; the range check settles it (PL-2000 zone 6's eastings and northings don't overlap) |

**Wider survey** (`scripts/corpus/axis_survey.py` → `example_data/wfs/axis_survey.txt`,
~900 responses from 212 European WFS endpoints). Only CRSs whose authority order is
north/lat-first can show a difference (2180, 3301, 3035, 4326, 4258):

| Observation | Producers | Consequence |
|---|---|---|
| WFS 1.1/2.0 with `urn:ogc` / `urn:x-ogc` → authority order | GeoServer (4326, 3301), MapServer (2180), ArcGIS (2180, 4258), others (3035, 4326) | URN forms can be trusted in 1.1/2.0 |
| WFS 1.1 with **short** `EPSG:2180` → authority order | MapServer **and ArcGIS Server** | short form ≠ x/y for these producers in 1.1 |
| WFS **1.0** with short `EPSG:4258` → **lat/lon** | ArcGIS (`geoserver.vuvh.sk`), `geodienste.bfn.de` | "WFS 1.0 is always x/y" is false |
| WFS **1.0** with **URN** `EPSG::4326` → **lon/lat** | `services.sandre.eaufrance.fr` | "URN means authority order" is false in 1.0 |
| GeoServer WFS 1.0: legacy `epsg.xml#` URL → x/y | GeoServer | consistent with the convention |
| GeoServer WFS 1.1/2.0: legacy `epsg.xml#` URL → x/y (Vienna, CENIA) | GeoServer | by design, see below |

**GeoServer's legacy URL** (checked 2026-10-26 on three GeoServers, data.aad.gov.au,
data.wien.gv.at and unionepratomagno.ldpgis.it, in WFS 1.1 and 2.0 with each srsName
request form; `scripts/corpus/fetch_srs_variants.py`). GeoTools' GML encoder
(`GML2EncodingUtils.toURI`) writes `http://www.opengis.net/gml/srs/epsg.xml#CODE`
whenever the CRS it encodes with is east/north (judged by the base geographic CRS),
because the URN forms promise the CRS's axis order. So a request for CRS84, for a
short `EPSG:4326` or for the legacy URL comes back as `…/epsg.xml#4326`, longitude
first, and a URN request as a URN, latitude first: 42 of 42 responses. A newer setup
(Vienna) writes CRS84 as `…/crs.xml#84` or `…/ogc.xml#84`, and one server (Tuscany)
answers a legacy-URL request with a URN in latitude-first order. GUGiK's INSPIRE
services are the one producer seen writing the legacy URL in authority order
(`epsg.xml#4258`, lat/lon); the range check settles them, as Poland read the wrong way
round falls outside EPSG:4258's area of use. Until 2026-10-26 row 6 read every WFS 2.0
response in authority order, and so swapped GeoServer's lon/lat wherever the range
check couldn't tell (all of Europe in EPSG:4326).

**GDAL 3.13 as a reference gets 4 of 21 axis-order samples wrong** (MapServer WFS 1.1 short
form, BfN WFS 1.0 short form lat/lon, Sandre WFS 1.0 URN lon/lat, GUGiK BU legacy URL lat/lon);
see the axis-order lines in `tests/data/BOM.md`. Tests must assert against the verified
`axis_order` in `tests/data/samples.toml`, not against GDAL's output.

The recorded orders are verified independently of any GML reader by
`scripts/corpus/axis_evidence.py`: every position is read both ways and tested against the
CRS area of use and a region the features are known to be in from non-geometric evidence
(TERYT codes in attributes → PRG boundaries, publisher country → Natural Earth). The area of
use alone cannot settle every case. EPSG:2180 eastings and northings overlap, so both readings of Polish
data usually fall inside Poland (the swapped MapServer address lands 213 km away, in another
powiat); EPSG:4326 covers the world (the swapped Sandre station in Mayotte lands in the
Atlantic); and Belgium is compact enough that 83 % of the swapped NGI network still falls
inside it. These are also the limits of the range check in `Auto` mode: it can only reject a
reading when the CRS area of use is small relative to the gap between the two readings.

Producer fingerprints must be exact: ArcGIS endpoint paths contain `/MapServer/WFSServer`,
which a naive "mapserver" substring match confuses with MapServer.

GUGiK's 3D building models have no producer namespace of their own (the LoD1
editions share citygml4j's long namespace list with other producers), so their
fingerprint is the srsName: a compound URN of EPSG:2180 and a height system, in
a document with a CityGML root. Nothing else in the corpus writes such an
srsName (`PL-KRON86-NH` and `PL-EVRF2007-NH`, the names of Polish height systems
in the national regulation, occur elsewhere only as attribute values, in GUGiK's
LiDAR indexes and in price registers). The range check would not catch it:
EPSG:2180's eastings and northings overlap, so both readings fall inside Poland.

What this means for `Auto`:
- **WFS 1.1 + short form is ambiguous.** MapServer uses authority order, while the
  GDAL-style convention says x/y. The producer quirks (row 4) have a MapServer entry,
  detected from the namespace above: *WFS 1.1 short form → authority order*.
- **The range check is decisive for the `wfsBU` case** (swapped latitude 19.97° lies
  outside EPSG:4258's area of use) but **not for EPSG:2180** (easting and northing
  ranges overlap), so the MapServer case needs the quirk table or an override.
- The same server gives different answers per WFS version, so the decision key must
  include the source, and the WFS version is part of the evidence (`xeibe-wfs` knows what it requested).

### Edge cases

- **Only the first two ordinates are swapped.** Z (and any further ordinate) stays in
  place. A compound CRS's horizontal part decides.
- **Axes that aren't east/north**, such as westing/southing (South African Lo systems,
  EPSG:2046–2055) or southing/westing (Krovak EPSG:2065): swapping gives the
  correct order but not the right signs. Such data is passed through with a warning.
  Normalizing sign/orientation is out of scope. Use the east-north variant of the
  CRS (e.g. EPSG:5514 instead of 2065) with `crs_override`.
- **Mixed srsName forms in one column**, e.g. some geometries with `EPSG:4326` and
  others with `urn:ogc:def:crs:EPSG::4326`: separate decision keys, so each can
  be decided differently. The output CRS is the same.
- **srsName only inherited** (declared on the collection `boundedBy`): the inherited
  string is the key.
- **`ArcByCenterPoint` in geographic CRSs**: the center point follows the decision,
  but the angles are compass bearings either way (see above).
- **BBOX in WFS requests** is written in the order our decision *assumes* for the
  requested srsName. Paging and tiling therefore use the same interpretation as the
  read.

### CRS axis order table

`Crs`, `CrsHeuristic` and `Auto` need to know which CRSs have northing/latitude as the
first axis (the CRS's "authority" axis order).
- A compact **built-in table** in `xeibe-crs`, generated from the EPSG Dataset by
  `scripts/gen_crs_tables.py` and committed, with, for each code: first-axis
  direction, dimension, units and the area of use (for the range check: EPSG's
  box in degrees, which `xeibe-geom` projects into a projected CRS's units
  itself, with `xeibe-reproject`). There is no PROJ dependency. See [open question 3](#open-questions-srsname--crs).
  Northing first means what PROJ swaps for `always_xy`: northing then easting,
  latitude then longitude, and of the polar CRSs whose axes both point along
  meridians only UPS North and South (N,E) and RSPS2000. EPSG:3031's "E" points
  north along 90°E and its "N" north along 0°E, so it is easting first, as GDAL
  reads it. Northing then westing (Faroe Lambert) is reported, not swapped.
  The directions decide for every kind of CRS: the north-first engineering
  grids (EPSG:5801 to 5816) are northing first here, where PROJ's rule leaves
  engineering CRSs as written.
- A user-supplied table for extra codes and other authorities
  (`CrsTable::with_user_entries`, passed as `AxisOrderOptions::crs_table`). User
  entries win over built-in ones. It can be set from code only, not from the
  settings file or the CLI.

Every applied decision is recorded in field metadata: `gml:axis_swapped` (true/false,
or "mixed" when decision keys differ) and `gml:axis_decision`: per srsName, the rule
or evidence that decided, in words, and any evidence against it (`EPSG:2180: nothing
in the file settles the order, so GDAL's rule applies: a short srsName like
"EPSG:2180" means the file is x/y (easting first), whatever axis order its CRS
has`). Each reason ends with the order it takes the file to have. `--explain`, the
`AxisConflict` warnings and the web page show the same text.

### CRS metadata

The three output formats accept different CRS forms (checked 2026-09-19):

| Format | CRS value | Unknown CRS |
|---|---|---|
| GeoArrow extension metadata (`crs`, `crs_type`) | PROJJSON recommended ("for maximum compatibility, producers should write PROJJSON"). `authority_code` (`EPSG:2180`) is allowed but "should only be used as a last resort" | a code not in the table: `authority_code`. An srsName that names no CRS: the srsName as an opaque string, without `crs_type`. No srsName: `crs` omitted |
| GeoParquet 1.1 `geo` metadata (also 2.0) | **MUST be PROJJSON**, or `null` | explicit `null`. A *missing* `crs` means OGC:CRS84, so it must never be left out for an unknown CRS |
| Parquet `GEOMETRY` logical type | any string that identifies the CRS: `EPSG:2180`, PROJJSON, `projjson:<key>` (a key-value metadata entry), `srid:<n>` | `srid:0` |

So **every known CRS needs a PROJJSON form** for GeoParquet output, which is P0.
It comes from `xeibe-crs`, for every EPSG CRS (see
[open question 4](#open-questions-srsname--crs)):

```json
{ "crs": { "type": "ProjectedCRS", "name": "ETRF2000-PL / CS92", "id": { "authority": "EPSG", "code": 2180 }, … },
  "crs_type": "projjson" }
```

with `{ "crs": "EPSG:2180", "crs_type": "authority_code" }` only as GeoArrow's
fallback when no PROJJSON is available (a code EPSG doesn't have).

- CRS84 and similar are `OGC:CRS84`.
- A compound CRS (horizontal + vertical, any of the compound srsName forms) gets
  a PROJJSON `CompoundCRS` built from its parts' PROJJSON, as PROJ builds
  `EPSG:25832+7837`: named `"A + B"`, components without `$schema`, and no `id`,
  even when EPSG registers the same pair under a code of its own (EPSG:5555 is
  `25832+5783`). The Parquet `GEOMETRY` type gets the PROJ spelling,
  `EPSG:25832+7837`. If a known part has no PROJJSON, the whole CRS falls back to
  `authority_code` in that spelling. A part that names no known CRS is left
  out, so `EPSG:2180+PL-XYZ` is written as EPSG:2180 ([CRS names](#crs-names)).
- The CRS comes from the schema when it names one (a settings file column's
  `crs`, which the scan writes; the GeoArrow metadata of a given Arrow
  schema), else from the data: the most common srsName of the geometries of a
  sample of it (inherited as described above), seen before the first batch.
  Only that second way needs the sample, so a read with the scan's settings
  takes none.
- `crs_override` replaces either.
- If one column's srsNames resolve to more than one CRS, the feature that brings
  the second CRS is a feature error. A column has one CRS, and there is no extra
  per-row CRS column (it would have no path in the schema). In the corpus, only 2
  of 1,575 documents mix CRSs. Different spellings of one CRS (`EPSG:4647` and
  `urn:ogc:def:crs:EPSG:9.2:4647`) are not mixed: srsNames are the same CRS when
  the parser resolves them to the same one. Unknown srsNames are compared as
  strings, trimmed and ignoring case (`LOCAL:Grid` and ` local:grid ` are one).
  A read converts coordinates only when asked to, with `target_crs`
  ([Reprojection](#reprojection)); the column then has the target's CRS.

### Open questions: srsName → CRS

1. ~~**Normalisation.**~~ **Resolved.** Two srsNames are the same CRS when the
   parser resolves them to the same one. The parser ignores authority and prefix
   case (`epsg:2180`), surrounding whitespace, the doubled colon in `EPSG::2180`,
   `http` vs `https` and a trailing `/` on HTTP URIs. Unknown srsNames are
   compared trimmed and ignoring case. Axis-order decision keys and overrides stay
   on the srsName as written, trimmed: different spellings of one CRS can be
   decided differently ([Decision key and scope](#decision-key-and-scope)). A
   bare `#2180` without `…/gml/srs/epsg.xml` is not recognised; no data uses it.
2. ~~**AdV mapping and alias table**~~ **Resolved.** One name lookup serves every
   srsName form, from our list in `xeibe-geom` and EPSG's aliases generated into
   `xeibe-crs` ([CRS names](#crs-names)). Users can't extend it: `--crs` and
   `--axis-order` / `--axis-override` already cover an unknown name, and only 2 of
   1,575 corpus documents mix CRSs. Names seen in real data are added to the
   built-in list.
3. ~~**Generating the CRS table.**~~ **Resolved.** `scripts/gen_crs_tables.py`
   generates `crates/xeibe-crs` from the EPSG Dataset's own "PostgreSQL scripts"
   release, not from PROJ's `proj.db`: it is the authoritative source, it is
   more current, and unlike the WKT release it includes deprecated CRSs (real
   data uses them -- `EPSG:27582` appears in the corpus). The scripts load into
   SQLite unchanged apart from a BOM strip. No PROJ, GDAL or pyproj is involved
   at any stage. The EPSG version and date are read from `epsg_versionhistory`
   and written into the generated files; the download is recorded in
   `example_data/SOURCES.md` and the terms in `crates/xeibe-crs/EPSG-NOTICE.md`.
4. ~~**Where PROJJSON comes from.**~~ **Resolved.** It is generated for every
   EPSG CRS by the same script, from the same relational tables, and shipped in
   `crates/xeibe-crs/data/projjson.bin`: LZ4 blocks of 64 CRSs each, addressed
   by code, so one lookup decompresses ~100 KiB rather than the 14 MB whole.
   All 9,176 CRSs cost **640 KiB**, which made the "ship only a subset" and
   "optional PROJ feature flag" options pointless. The CRS facts table is
   separate and uncompressed (a sorted `static`), because it is on the
   axis-decision hot path. Each CRS's areas of use and scopes are stored by
   reference in `data/usages.bin`, and `projjson` adds them to the document
   as PROJ writes them (repeating EPSG's long area descriptions in every
   document would cost three times as much). EPSG's remarks are in
   `data/remarks.bin`, decompressed only when one is asked for.

   Two traps, both of which silently produce *plausible* numbers rather than
   errors, so both are asserted on in the generator:

   - EPSG stores many angles in sexagesimal packings (units of measure 9110
     `DDD.MMSSsss`, 9111 `DDD.MMm`), affecting 2,692 CRSs. `-58.3` means
     -58°30' = -58.5°. Those units have no conversion factor, so generic unit
     handling passes the raw value through unchanged; the generator asserts
     rather than defaulting. The value is decoded *and* relabelled as degrees.
   - Eight further angular units (9107, 9108, 9115--9120) are *display formats*
     for degrees rather than packings, and take the degree factor.

   Correctness is gated by a differential check against EPSG's own WKT2
   release, which is an independent rendering of the same database and is
   already normalised. It currently agrees on 7,465/7,465 comparable CRSs, and
   the generator refuses to write if it does not. The WKT release covers
   non-deprecated CRSs only, which is exactly why it is the oracle and not the
   source.

   Deprecated codes get full PROJJSON like any other. A code that is not in
   EPSG at all (`404000`) still falls back to `authority_code`, and GeoParquet
   gets an explicit `null` plus an `UnknownCrs` report entry.

5. ~~**Compound CRSs**~~ **Resolved.** PROJJSON `CompoundCRS` built from the
   parts' PROJJSON (see [CRS metadata](#crs-metadata)); `authority_code` uses
   PROJ's `EPSG:25832+7837`, which the srsName parser also reads.
6. ~~**`crs_type`**~~ **Resolved.** It describes the format of the value, not how
   sure we are of the CRS, so it is always written when the value is in a known
   form: `projjson` (EPSG codes, names and aliases, compounds) or
   `authority_code` (a code EPSG doesn't have). It is omitted only for an srsName
   that names no CRS, which is written as an opaque string. Aliases need no
   exception: only aliases that name exactly one EPSG CRS are kept, and the
   PROJJSON is EPSG's own for that code.

## Reprojection

**Implemented 2026-10-20.** With `target_crs` (`--target-crs`, `target_crs=`
in SQL and SedonaDB, `options.geometry.target_crs` in a settings file and in
Python's options), a read converts every geometry to that CRS with
`xeibe-reproject` ([reprojection.md](reprojection.md), decision 7). The CRS
takes any srsName form, `EPSG:25832+7837` included.

- **Where.** Right after a geometry is parsed, once its axis order is decided
  and, with `--linearize`, its arcs are lines; the builders then get target
  coordinates, easting or longitude first as always. The column's CRS
  metadata (GeoArrow, GeoParquet, the Parquet `GEOMETRY` type,
  `gml:srs_name`) is the target's, also for a given schema.
- **From which CRS.** The geometry's srsName, its own or inherited, or
  `crs_override` when set. One transform per srsName as written. A column
  whose features are in several CRSs converts them all, so the "another CRS
  than the column's" feature error doesn't apply.
- **Heights.** With a compound or geographic 3D CRS on both sides, heights
  convert too (geoid models, vertical offsets). A 2D target keeps the third
  value as it is, and so does a 2D position in a 3D column (a NaN Z).
- **Boxes.** A `boundedBy` box column converts by its densified edges
  (`Transform::convert_bounds`); a third ordinate is kept.
- **Grids.** When an srsName's transform is set up, the grids of the
  operations it may choose are loaded over the source CRS's EPSG area of use:
  before the read for the srsNames of the read's sample and of a given schema,
  on first use for srsNames that turn up later. A read streams once, so the
  data's own extent isn't known before it; the area of use covers every valid
  coordinate, at the cost of more of a grid than the data needs. They come
  from the read's `GridLoader`:

  | Caller | Grids from |
  |---|---|
  | CLI, Python | ranges fetched from `cdn.proj.org`, nothing saved to disk; or `--grid-dir` / `grid_dir=` (a directory of PROJ-data's files) |
  | DataFusion | `grid_dir=` only |
  | Library | the `ReadOptions::grid_loader` the caller sets (`GridLoader::from_dir`, or a fetch function); none by default |

  A grid that can't be loaded fails the read, before it starts where the
  sample saw the srsName: never a fallback to a less accurate operation.
  `no_grids` (`--no-grids`) keeps to the operations without grids, and
  nothing is fetched. Loaded grids stay in the process for later reads.
- **Feature errors** (`OnFeatureError`): a geometry without srsName and no
  `crs_override`; an srsName that names no known CRS, or that no
  transformation reaches the target from; a geometry with arcs (linearize
  it first: an arc doesn't stay an arc through a projection); a coordinate
  that can't be converted (outside the projection's domain, or outside every
  operation's grid).
- **Report.** `ReadReport::reprojections` lists, per srsName, the operations
  the transform chooses among and their grids, or why it can't convert; the
  CLI prints one line per srsName.
- Not done: the operation each coordinate took isn't written into the output.
  The web page converts only in its Export ([web.md](web.md#export)); its map
  converts for display only.

## GML Simple Features profile

The GML Simple Features profile 2.0 (10-100r3) is the main target, and a
document that follows it reads with default options at every compliance
level, with one exception (below). The profile constrains schemas more than
documents. The clauses that constrain documents, and how they are read
(`crates/xeibe-arrow/tests/it/gmlsf.rs`):

| Clause | Documents | Read as |
|---|---|---|
| §8.4.2 collections | The application's own collection element as the root, with members in its own `featureMember` (the application namespace). Also `wfs:FeatureCollection` (§8.4.4.11.3's example) | A built-in member rule: `featureMember` that is a child of the root, in the root's namespace ([architecture.md](architecture.md#feature-boundary-splitter)) |
| §8.4.4.1–15 SF-0 property types | Integers, measurements (`uom`), strings, `xml:lang` strings, `date`/`dateTime`, booleans, binary (`mimeType`, `role`), URIs, references (`xlink:href`), code lists (`codeSpace`), reals (`double`, `decimal`) | Typed columns by the generic rules. Constant attributes go to field metadata; `#` is stripped from local references. Booleans in both spellings (`true` and `0`) are text unless inference is `Lossy` ([type-mapping.md](type-mapping.md#scalars)) |
| §8.4.4.11 Tables 6 and 7 | `Point`, `LineString`, `Curve` of `LineStringSegment`/`Arc`/`Circle`/`CircleByCenterPoint`, `Polygon`, `Surface` of `PolygonPatch`es with `LinearRing` or `Ring` boundaries, `MultiPoint`, `MultiCurve`, `MultiSurface`, `MultiGeometry` with their `*Member` containers; `pos`/`posList`; 1 to 3 dimensions | See the [mapping table](#mapping-table). `CircleByCenterPoint` (and `ArcByCenterPoint`) in a geographic CRS with a radius in metres is not supported yet ([ArcByCenterPoint](#arcbycenterpoint-and-circlebycenterpoint), 🤔) |
| §8.4.4.11.3 CRS | srsName on the collection's envelope, the feature's or the geometry | [srsName inheritance](#srsname-inheritance) |
| §9 SF-1 | Complex properties one level deep, repeated properties, `xsi:nil` | Flat columns, lists, null with a `@nilReason` column |
| §10 SF-2 | No restrictions on non-spatial properties | The generic rules |

Annex D's two instance documents are read verbatim. D.5 gives `descText` and
its `xml:lang` as aligned lists. D.6 is a single feature as the root, which
needs `allow_single_feature_root` (in a settings file:
`"options": {"splitter": {"allow_single_feature_root": true}}`). Its circle is
in EPSG:4326 with a radius in metres, the unsupported case, so the feature is
a feature error unless `OnFeatureError::NullGeometry` keeps the rest of it.

## Geometry ids

A geometry element's `gml:id` (GML 3) or `gid` (GML 2) is dropped by default:
it rarely means anything outside the file. With `GmlOptions::geometry_id =
Column` (in a settings file, `"options": {"inference": {"gml": {"geometry_id":
"Column"}}}`), a scan adds a `text` column after each geometry column whose
geometries had one, at the path `<property>/*/@id` (`<property>/*/@gid`),
named `<property>.@id` when the feature's `@id` is a column too. Below a
repeated property it is a `text[]` aligned with the `geometry[]`; a geometry
without an id is null. An array property (`pointArrayProperty`, …) has no id
column: its geometries make one value. An implicit geometry's template always
gets its id column: other features refer to it by that id
([implicit geometry](#implicit-geometry)).

The reader takes any attribute of a geometry element that a column's path
names, so a settings file can also ask for, say, `geom/*/@srsName` as text.

## Envelopes

- `Envelope` uses `lowerCorner` and `upperCorner`. The older forms (two `pos`,
  `coordinates`, GML 2 `Box` with `coord`/`coordinates`) are deprecated but accepted
  (07-036 §10.1.4.6).
- The lower corner holds the minimum of each axis, *in CRS axis order*. The same
  axis-order rules apply as for geometry.
- In geographic CRSs, an envelope that crosses the antimeridian has
  `lower.x > upper.x`. It is kept as written (the GeoArrow box type allows it), not
  "fixed".

## Empty, invalid and degenerate geometry

- An empty geometry element, such as `<gml:Point/>`, `<gmlce:SimpleArc/>` or
  `posList count="0"`, becomes an empty geometry, not null. An empty curve segment
  is an error: a segment is not a geometry of its own.
- A missing geometry property becomes null.
- GML's array properties (`gml:pointArrayProperty`, `curveArrayProperty`,
  `surfaceArrayProperty`) hold several geometries. Their value is the Multi
  geometry of that family, also for a single part: MultiPoint; MultiLineString, or
  MultiCurve with arcs; MultiPolygon, or MultiSurface with arcs. The scan counts
  them as that Multi kind, so `Auto` picks a type that holds them.
  `solidArrayProperty` holds solids, whose faces make one MultiPolygon
  ([solids](#solids)).
- Any other geometry property holds one geometry. A second one is a second value
  where the column holds one: a feature error, not a geometry error, so
  `NullGeometry` doesn't apply
  ([architecture.md](architecture.md#error-handling)).
- A property with both `xlink:href` **and** inline content: the standard says the
  link is authoritative and the inline content is a cached copy (07-036 §7.2.3.4). We
  use the inline content and keep the href in a `<property>/@href` column when
  `XlinkMode` isn't `Drop`. Only members with no inline content are
  [followed](#geometry-by-reference).
- A polygon with no `exterior`, only `interior` rings, is allowed by the standard for
  "general manifold" surfaces (§10.5.5) but can't be represented in WKB. It is an
  [unsupported geometry](#unsupported-geometry).
- Geometries are **not validated** (ring orientation, self-intersection, planarity).
  Rings are written as they are.
- A ring that isn't closed is closed (its first position is repeated at the end),
  with a warning. An unclosed ring isn't valid in WKB or GeoParquet, and adding
  the closing position loses nothing.
- A LineString with fewer than 2 positions, or a LinearRing with fewer than 4, is a
  feature error.
- A geometry nested more than 128 elements deep (`xeibe_geom::parse::MAX_DEPTH`)
  is invalid. GML allows composites of composites without end, and the parser
  recurses into members, so without a bound a small document could overflow the
  stack and abort the process. Real geometry nests about a dozen elements deep.

### Unsupported geometry

A `Tin` given only by control points, GML 3.3's `gmltin:TIN`, splines,
clothoids, geodesics, implicit geometry (grids, GML 3.3's referenceable grids too),
`xlink:href` geometry references that don't point into the same feature
([references](#geometry-by-reference)) and polygons with no exterior are
**geometry errors**, handled by `OnFeatureError` like any other (see
[architecture.md](architecture.md#error-handling)): `Error` stops with the
location, `Skip` drops the feature, and `NullGeometry` keeps the feature with a null
geometry. To keep the source GML as well, add a `text` column whose path is the
geometry property.

### Linearization

`curves = Linearize(LinearizeOptions)` converts arcs into line segments, with the
same parameters and defaults as GDAL:

| Option | CLI | Default | GDAL equivalent | Meaning |
|---|---|---|---|---|
| `max_angle_step_deg` | `--linearize [STEP_DEG]` | 4 | `OGR_ARC_STEPSIZE` | Largest angle one segment may span on the arc |
| `max_gap` | `--arc-max-gap LEN` | none | `OGR_ARC_MAX_GAP` (0 = none) | Largest distance between adjacent vertices, in CRS units |

An angle step works the same in every CRS, projected or geographic, and needs no
units. Matching GDAL's defaults keeps our output comparable with the GDAL reference
outputs in `tests/data/`. Stored control points are always kept as vertices. This
is lossy and opt-in. It is
**required for Parquet output** of columns with curves (see
[Curves](#curves)); elsewhere, use it when targets can't read curve WKB.
It is a read option (`--linearize` on `gml convert` and `wfs convert`; in the settings
file `options.geometry.curves`: `{ "Linearize": {} }` for GDAL's defaults, or
`{ "Linearize": { "max_angle_step_deg": 2, "max_gap": 0.5 } }`), not an output option, so every consumer of a read gets the same
geometry.


## Parquet and GeoParquet output

Two standards describe geometry in Parquet. Both can be written at once:

| | Native Parquet geometry (format 2.11+) | GeoParquet 1.1 |
|---|---|---|
| Where | `GEOMETRY` logical type on a `BYTE_ARRAY` (WKB) column | `geo` key in the file's key-value metadata |
| CRS | in the logical type | PROJJSON in `geo` |
| Statistics | **bbox per row group** (`GeospatialStatistics`), plus the geometry types seen | one bbox for the file; per row group only via a `bbox` covering column |
| Encodings | WKB only | WKB, or native (struct/list coordinates) |
| Readers | recent readers only (e.g. arrow-rs `parquet` 59); older ones see plain binary | nearly all geospatial Parquet readers |

`geoarrow.wkb` is itself a GeoArrow type, so the pipeline stays GeoArrow
end to end. Only the storage encoding changes. The `parquet` crate (feature
`geospatial`, enabled in the workspace) maps a `geoarrow.wkb` field to the
`GEOMETRY` logical type and computes the statistics on its own. `xeibe-export`
writes these files, for the CLI and the web page.

Defaults for `xeibe gml convert` and `xeibe wfs convert` with `--format parquet` (the default):

- **WKB.** Every geometry column is written as WKB,
  even if it is a native GeoArrow type in memory. It gets the `GEOMETRY` logical
  type **and** GeoParquet 1.1 `geo` metadata (encoding `WKB`, `geometry_types`, CRS
  as PROJJSON or `null` (see [CRS metadata](#crs-metadata)), file bbox). New readers use the row-group statistics, and older
  readers still find the `geo` metadata.
- No GeoParquet native (GeoArrow) encoding, not even for columns that are native
  in memory. GeoParquet 2.0.0 removed it ("WKB" is again the only `encoding`) and
  requires the `GEOMETRY` or `GEOGRAPHY` logical type, which already gives the
  row-group bbox statistics the native encoding's x/y leaf columns would.
  Measured on corpus layers (24,026 BDOT10k buildings, the PRG voivodeship
  boundaries), it was no smaller than WKB, and DuckDB 2.0 reads it as plain
  structs and lists, not as geometry.
- `--bbox-column auto|always|never`: GeoParquet 1.1 `bbox` covering column. `auto`
  (default) adds it for non-point columns and leaves it out for points, where it
  would duplicate the coordinates. It helps readers that don't understand
  `GEOMETRY` statistics prune row groups, and, as an ordinary struct column with a
  page index, lets any reader prune pages within a row group.
  - The column is named `<geometry column>_bbox` (`_bbox_2`, … if a column already
    has that name) and follows its geometry column. It is a
    `Struct(xmin, ymin, xmax, ymax)` of `Float64`, x/y only, named in the geometry
    column's `covering` in the `geo` metadata.
  - A null geometry has a null bbox. An empty geometry has a bbox of NaNs, as
    GeoPandas writes; Parquet statistics leave NaN out.
  - A point column for `auto` is a `geoarrow.point` column, or a WKB column whose
    values in the first batch are all points. The first batch decides because the
    schema must be fixed before writing. A WKB column that holds only nulls there
    gets a covering.
- `--row-group-size N` (default 128,000 rows). Row-group statistics and the
  covering prune at this granularity. The writer holds a whole row group in
  memory, so lower it for layers with large polygons.
- Coordinates are always x/y (easting/longitude first), as both standards require.
  See [CRS and axis order](#crs-and-axis-order).
- The Parquet `GEOMETRY` CRS is written as `authority:code` (e.g. `EPSG:2180`) when
  the CRS is known. If it is unknown, `srid:0` is written.

### Several geometry columns

Every geometry property is a column of its own, with its own type, CRS and
axis-order decision. Nothing is merged. In the corpus, 21 of 719 feature types have
more than one geometry property:

- **Separate geometries** (7): ALKIS `AX_Flurstueck` (`objektkoordinaten` and
  `position`), BDOT10k `OT_ADMS_P` (`geometria`, `geometria2`), PRG
  `AD_Miejscowosc` (`geometria`, `pozycja`), INSPIRE `CadastralParcel`
  (`geometry`, `referencePoint`). Both are often present in one feature.
- **Either/or** (14, from FME and ArcGIS exports): the XSD declares both
  `gml:surfaceProperty` and `gml:multiSurfaceProperty`, and each feature uses the
  one that fits its geometry. They become two columns, each null where the other
  one is used. They can be combined in SQL (`COALESCE`) if needed.

GeoParquet marks one column as `primary_column`. It is the column named by the
read option `geometry.primary` (a column name, e.g. `"primary": "position"` in the
settings file's `options.geometry`), or the first geometry column in
schema order that has a CRS when it isn't set (else simply the first one). A
column without a CRS, such as an implicit geometry's template in local
coordinates ([implicit geometry](#implicit-geometry)), can't be placed on a map.

### Curves

The Parquet geometry types and GeoParquet's `geometry_types` both list only the
seven simple-feature types. Many readers don't support ISO WKB curve types. The
`parquet` crate's statistics code can't read curve WKB either: it drops the
bbox statistics for a column chunk that contains one (checked in
`parquet-geospatial` 59.3).

GeoParquet 1.1 forbids them outright: its WKB encoding allows only "the standard
geometry types … non-linear geometry types are not yet supported." Curves are
common: 253 of the 1,699 corpus documents with geometry contain arcs. So:

- A column without curves is written as described above.
- **A column with curves is an error** unless `curves = Linearize` (`--linearize`).
  We never write an invalid file, and never linearize without being asked, because
  it is lossy. The error names the layer and column, the first curve element seen,
  and the option to add. Passing `--linearize` is the user's acceptance of the
  loss; the original curves are not kept anywhere.
- The check runs **before writing** when the schema or the read sample already
  shows curves (`GeometryStats`). A curve that first appears later in the stream
  stops the write at that feature, and the partial output file is removed.
- Other outputs (Arrow IPC, Python, DataFusion) keep curves as ISO WKB curve types
  in `geoarrow.wkb`; `--linearize` is optional there.
