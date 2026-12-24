# Changelog

The workspace crates, the `xeibe` CLI and the `xeibe` Python package, released
together under one version by a `v*` tag ([docs/releasing.md](docs/releasing.md)).
`xeibe-crs` has its own changelog of EPSG releases
([crates/xeibe-crs/CHANGELOG.md](crates/xeibe-crs/CHANGELOG.md)), and
`xeibe-proj` its own ([crates/xeibe-proj-py/CHANGELOG.md](crates/xeibe-proj-py/CHANGELOG.md)).

## Unreleased

- EPSG Dataset 13.113 (`xeibe-crs` 0.7.0); see
  [crates/xeibe-crs/CHANGELOG.md](crates/xeibe-crs/CHANGELOG.md).
- `xeibe-reproject` knows the grids PROJ 9.9.1 does: heights in Japan
  (EPSG:6697, the CRS of PLATEAU's city models, and the plane rectangular
  zones with JGD2011 heights), the Faroes, Greenland, Cyprus and
  NN2000:2025 in Norway convert to ellipsoidal heights where they were
  errors. Latvian heights on ETRS89 use the newer geoid model LV'14 (2020),
  about 1 cm from the old one.
- Vienna, Poolbeg, SVS2000 and N43 heights convert to ETRS89, through the
  geoid model on the country's realization of it.

## 0.5.0

- EPSG Dataset 13.112 (`xeibe-crs` 0.6.0); see
  [crates/xeibe-crs/CHANGELOG.md](crates/xeibe-crs/CHANGELOG.md).
- EPSG Dataset 13.111 (`xeibe-crs` 0.6.0), with 13.109; see
  [crates/xeibe-crs/CHANGELOG.md](crates/xeibe-crs/CHANGELOG.md):
  Norwegian and Swiss data, and a corrected name of a Swiss
  transformation. No CRS added or removed.
- CityGML reads: `cityObjectMember` is a feature member, `Solid`,
  `CompositeSolid` and `MultiSolid` become the MultiPolygon Z of their
  faces, and a member given as `xlink:href` to a `gml:id` in the same
  feature is read from that element, as LoD2 shells reference their
  wall and roof polygons
  ([docs/geometry.md](docs/geometry.md#solids)).
- A geometry property given only by `xlink:href` to a geometry of the same
  feature is read from there, in the scan and in the read: CityGML 3.0's
  `lod0MultiSurface xlink:href="#…"` (a building's footprint is its
  ground surface) is a geometry column instead of text, and a linked
  `lod3MultiSurface` is no longer a silent null. Where a link leads out of
  the feature, the geometry is null and the property's links are kept in a
  `<property>/@href` column, which the scan adds when it sees such a link;
  without that column in the schema it is a feature error. This replaces
  the rule that dropped a geometry property's link: `priorityLocation`
  with an `xlink:href` to another feature now gets an `@href` column
  ([docs/geometry.md](docs/geometry.md#geometry-by-reference)).
- CityGML implicit geometry (trees, street furniture): the template
  (`relativeGMLGeometry`, `relativeGeometry`) is read in its local
  coordinates. It no longer inherits the file's srsName, is never
  axis-swapped or reprojected, has no CRS in its GeoArrow metadata and is
  no part of the layer's extent or of the axis-order evidence. Its
  `gml:id` and the `@href` of the features that share it are columns, so
  they join in SQL
  ([docs/geometry.md](docs/geometry.md#implicit-geometry)).
- CityGML implicit geometry is placed: the property that holds it
  (`lod2ImplicitRepresentation`, …) is a geometry column with the template
  multiplied by the `transformationMatrix` and moved to the
  `referencePoint`, in the reference point's CRS, so trees and street
  furniture show on a map and reproject. A template in another feature, of
  any layer and before or after the tree, is found by a second pass over
  the source, made only when such a column is read; one not found (or in
  a source read once, such as stdin) leaves the placed geometry null with
  a warning, `ImplicitTemplate` (in Python a `TemplateWarning`, once per
  template). The template's own columns stay as they
  were. GeoParquet's primary column is now the placed one. The second pass
  and the placing about double the read time of a layer with such a
  column (Hamburg's wind turbines: 0.45 s → 0.91 s on one thread);
  other layers read as before
  ([docs/geometry.md](docs/geometry.md#implicit-geometry)).
- CityGML nested city objects are layers of their own: a scan lists each
  type found inside the features (`WallSurface`, `RoofSurface`,
  `BuildingPart`, `Window`, …, from the CityGML 1.0–3.0 schemas), and a
  read of one has a row per element, wherever it is, with
  `parent.@id`, `parent.local-name()` and `feature.@id` to join it to the
  city object and the feature it is in. So walls and roofs draw on a map,
  a window knows its wall and a building part's walls their part. The
  feature's layer is unchanged and still holds them as list columns. A
  scan of CityGML therefore lists more layers than before, and
  `xeibe gml scan -o` writes their schemas to the settings file too;
  settings files written earlier read as they did. Where a nested layer
  sits is in `LayerInfo::nested_in` (Rust), `nested_in` in Python's
  `Scan.layers`, `in Building, BuildingPart` in `xeibe gml scan` and an
  "Inside" line on the web page. A name that several CityGML 2.0 modules
  share, such as `WallSurface` in a file of buildings and bridges, needs
  its prefix (`bldg:WallSurface`)
  ([docs/schema-inference.md](docs/schema-inference.md#citygml-nested-city-objects)).
- GeoParquet's primary column is the first geometry column with a CRS,
  else the first, so a template column no longer becomes the one QGIS
  draws.
- `PolyhedralSurface`, `TriangulatedSurface` and `Tin` are read as the
  MultiPolygon of their patches, like a solid's faces, so CityGML's
  `TINRelief` and PLATEAU's DEM tiles read. GDAL makes them a
  PolyhedralSurface or TIN. A `Tin` given only by its control points is
  still a geometry error
  ([docs/geometry.md](docs/geometry.md#polyhedral-and-triangulated-surfaces)).
- Where the scan merges several type wrappers under one property, it adds a
  text column with each wrapper element's name, path `…/*/local-name()`,
  aligned with the rest: `boundedBy.local-name()` tells a building's
  `WallSurface`, `RoofSurface` and `GroundSurface` apart, next to their
  geometries. A settings file may end any path with `local-name()`
  ([docs/schema-inference.md](docs/schema-inference.md#32-structure)).
- CityGML generic attributes are a column per name, typed from their
  values, as GDAL reads them: GUGiK's `buildingId`, `wersjaId` and
  `aktZrodla` instead of an `@name` list and a `value` list of text. Each
  name's path has a keyed step, `stringAttribute[@name='buildingId']/value`
  (CityGML 3.0: `genericAttribute[*/name='x']/*/value`), which a settings
  file may use on any element. A scan of CityGML data with generic
  attributes now suggests other columns than before; settings files
  written earlier read as they did
  ([docs/schema-inference.md](docs/schema-inference.md#citygml-generic-attributes)).
- CityGML appearances of the city model (`app:appearanceMember`:
  textures and materials), which are not read, are no longer dropped
  silently: a read warns once per source (`WarningKind::SkippedAppearance`;
  in Python an `AppearanceWarning`), and a scan lists them
  (`ScanResult::appearance_members`, `xeibe gml scan`, the web page).
- The settings file gives a geometry column's CRS (`"crs"`, an srsName in
  any form `--crs` takes), and `xeibe gml scan -o` writes the one it saw.
  A read with such settings takes no sample of the data to find the CRS,
  which on GUGiK's LoD2 buildings saved a quarter of the time. `--crs`
  replaces it, as it replaces the data's. In Rust, `ColumnSpec::Detailed`
  has a new `crs` field
  ([docs/architecture.md](docs/architecture.md#settings-file)).
- Axis order with `auto`:
  - The range check works for projected CRSs too: their EPSG area of use,
    in degrees, is put through the CRS's projection. Poznań's
    `urn:ogc:def:crs:EPSG::2177` written easting first is now read so.
    It can't help where eastings and northings overlap, as in EPSG:2180.
    `xeibe-geom` now depends on `xeibe-reproject` (without its `arrow`
    feature).
  - GUGiK's 3D building models, CityGML whose srsName is a compound URN of
    EPSG:2180 and a height system, are read easting first, as they are
    written. Before, the URN made them swapped
    ([docs/geometry.md](docs/geometry.md#observed-in-real-services)).
  - A scan decides once per srsName (and source and dialect), from the
    evidence of all of a layer's geometry columns. It decided per column,
    which printed one conflict per column and could decide columns of one
    srsName differently.
- `xeibe gml scan` prints a conflict that repeats in many sources (a dataset
  split into map sheets) once, with the number of sources.
- An empty CityGML `CityModel` (GUGiK's map sheets without buildings) is an
  empty collection, not a source skipped with "no feature collection or
  feature member".
- Following references within a feature is faster: the index of its ids is
  built from the start and end tags alone. A GUGiK LoD2 powiat converts
  about 15 % faster.
- IndoorGML 1.0 and 1.1 reads. An IndoorGML document has no collection: its
  root `IndoorFeatures` is now read as the document's one feature without
  `allow_single_feature_root`, where before the read failed with "no
  feature collection or feature member". Its rooms (`CellSpace` and the
  navigation module's spaces), boundaries, nodes (`State`), edges
  (`Transition`), space layers, inter-layer connections and routes are
  layers of their own, as CityGML's nested city objects are, with
  `parent.@id` (a node's `SpaceLayer`), `parent.local-name()` and
  `feature.@id`. A room's `Geometry3D` solid is a MultiPolygon Z, its
  `Geometry2D` a polygon. The whole document is one chunk, held in memory
  and read on one thread: Lotte World Mall (47 MB) reads a layer in
  0.6–0.7 s. Extension types in other namespaces that stand for a core type
  are not layers
  ([docs/schema-inference.md](docs/schema-inference.md#indoorgml)).
- A row of a nested type (a CityGML wall, an IndoorGML room) follows a
  geometry reference anywhere in its top-level feature, not only inside its
  own element, and the rows of one feature share its id index, built once.
  IndoorGML needs this, since a door's far side is a reference to the near
  side's polygon in another boundary
  ([docs/geometry.md](docs/geometry.md#geometry-by-reference)).
- A geometry property whose name starts with a capital letter, inside
  another property, is a geometry column. It was taken for a type wrapper,
  and its geometry was dropped without a warning: IndoorGML's
  `cellSpaceGeometry/Geometry3D` and `Geometry2D`, a room's solid or
  polygon. A property whose child holds a geometry is no longer a wrapper
  ([docs/schema-inference.md](docs/schema-inference.md#32-structure)).

## 0.4.0

- EPSG Dataset 13.108 (`xeibe-crs` 0.5.0), from 13.106: 599 new CRSs, among
  them US State Plane 2022 zones for 17 states and data for Guyana,
  Singapore and Venezuela, and corrections for Greece, Latvia and South
  Africa ([crates/xeibe-crs/CHANGELOG.md](crates/xeibe-crs/CHANGELOG.md)).
- `xeibe-reproject` converts SVY21 ellipsoidal heights to SHD heights and
  back by Singapore's height separation model (EPSG:26012, method 1166),
  which PROJ doesn't import: in the choice, as SHD height's only
  operation. PROJ keeps the height as it is, about 10 m off
  ([docs/reprojection.md](docs/reprojection.md#beyond-proj)).
- A projected CRS of one's own on an EPSG geographic CRS (OSGB36, NAD27,
  ED50 and the like) now converts. PROJJSON and WKT2 give an id only on
  the outermost object, so its datum came without one, and nothing
  converted to it, not even its own base CRS.
- The WKT1 of EPSG's UTM grid systems (EPSG:32600 and 32700) now reads as
  the EPSG CRS. Its "Zone width" has no unit, was taken as 6 radians, and
  the CRS didn't build.

## 0.3.0

- GML Simple Features profile files that use their own collection element
  (as in the profile's Annex D.5) now read with default options. Before,
  they failed with "no feature collection or feature member found".
- Geometry ids (`gml:id`, or `gid` in GML 2) can be kept as a text column
  with `geometry_id = "Column"`. They are still dropped by default.
  Attributes on a geometry property itself, such as `priorityLocation`'s
  `@priority`, are now read like any other attribute.
- `ArcByBulge`, `ArcStringByBulge` and GML 3.3's simple variants now follow
  the standard's definition. A two-number normal is used as a vector (only
  its first number was used before, so `0 1` gave a straight line). The
  midpoint is now computed before the axis swap, which fixes arcs in CRSs
  written y/x: they used to bulge to the wrong side.
- `xeibe wfs convert` without a layer schema in the settings reads the
  server's DescribeFeatureType schema. It gives types to columns that
  have no values in the sample, and adds declared properties the sample
  never saw. The sample's own types still win, and a failed request is
  only a warning.
- `--sort-by` (`WfsOptions::sort_by`) takes WFS sort keys such as
  `'name DESC,id'` and sends them with every request of a read. Before, it
  was only sent with offset pages, so reads that follow `next` links were
  never sorted. There are warnings when paging without a sort order could
  return pages out of order, and when the server can't sort.
- `xeibe wfs count` and `xeibe wfs convert` take `--filter` (an OGC filter
  as XML, or `@FILE`). A request whose URL would be longer than 1,800 bytes
  is sent as an XML `POST` (WFS 1.1 and 2.0; `WfsOptions::method`,
  `--http-method auto|get|post`). Some servers, ArcGIS Server among them,
  fail on URLs from about 2,000 bytes. Vendor parameters (`--param`) and a
  bbox are only sent by `GET`, so a request that must be a `POST` with them
  fails with a message. `next` links too long to send, which GeoServer
  writes after a `POST`, give way to `startIndex` paging. A `POST` that
  the server redirects, and that then fails or isn't answered with features,
  is an error that names the URL to use as the service URL.
- A WFS page whose `numberReturned` is below the features it holds (deegree
  writes `0`), or whose `numberMatched` is below the features received so
  far, no longer ends a `startIndex` read after the first page. The counted
  features are used instead, and such a total is treated as unknown.
- Parquet files with repeated text properties now open in pandas and
  geopandas. View types are written as plain `Utf8`/`Binary`; Arrow IPC
  output keeps the view types.
- WFS 2.0 responses with several queries, and the features a `resolve`
  adds under `wfs:additionalObjects`, are now tested end to end.
- `xeibe-reproject`: geocentric coordinates that are already in an
  operation's source CRS go into it as they are. They used to be converted
  to latitude, longitude and height and back first, which moved them by
  about a nanometre and took most of the time. Conversions from, to or
  through geocentric CRSs, such as ITRF2014 to GDA2020, are up to four
  times faster, and a geocentric CRS to itself returns the input exactly.
- `xeibe-reproject`: `Transform::trace_point` returns every step of one
  point's conversion. Each step is a projection, an operation (named, and
  marked when run inverted) or a leg through a Bound CRS's hub, and comes
  with the CRS the point is in after it, its coordinates and the kind of
  height. An operation between geocentric CRSs also gives its change at
  the point as metres east, north and up, since a change of Z is not a
  change of height. A point that fails keeps the steps up to the failure.
  Conversions are no slower for it. The reproject page shows the steps in
  each point's details.
- `xeibe-reproject`: time-dependent transformations (ITRF2014 to GDA2020,
  say) now run at the epoch of the coordinates. Give it for the whole
  transform with `Transform::with_epochs`, or per coordinate with
  `Transform::convert_at`, `convert_xyt` and `convert_xyzt`. Without an
  epoch they run at their reference epoch, as before. As in PROJ, only a
  dynamic CRS takes an epoch (`Crs::is_dynamic`), and the transform's
  epoch replaces a coordinate's own (`Transform::overrides_epoch` tells).
  Conversions are no slower for it.
- `xeibe-reproject`: two different epochs on a transform
  (`with_epochs(Some(2010.0), Some(2002.0))`, PROJ's `EPSG:8254@2010` to
  `EPSG:8254@2002`) move the coordinates in time with EPSG's point motion
  operations, by velocity grid: within and between the realizations
  NAD83(CSRS)v6 and v7, and ETRF2014 in the Nordic and Baltic countries
  (NKG_RF17vel), also with a transformation before or after. The grid
  loads like any other. PROJ's routes, names and results; unlike PROJ,
  also between CRSs that one EPSG operation joins and from projected
  CRSs. Where EPSG has no point motion operation for either CRS, or none
  xeibe can run (Canada's v8 grid, Indonesia, New Caledonia), two
  different epochs are an error (`Error::Epoch`).
- `xeibe-reproject`: New Zealand's deformation model (`ITRF96 to NZGD2000
  (1)` to `(7)`, EPSG method 1079), a port of PROJ's `defmodel`. It needs
  the epoch of each coordinate: without one the coordinate fails with the
  new `CoordinateError::MissingEpoch`, as in PROJ, and outside the model's
  time with `CoordinateError::EpochOutOfRange`. `OperationInfo::needs_epoch`
  tells in advance. The model's master file names its grids, so they are
  asked for (`Transform::grid_requests`) once it is loaded.
- `xeibe-reproject`: the NKG transformations from ITRF2014 and ITRF2020 to
  the Nordic and Baltic ETRS89 realizations, which start with the
  velocities from the coordinate's epoch to 2000.0 ("ETRF2014 to NKG_ETRF14
  (1)", EPSG method 1144). They need each coordinate's epoch
  (`OperationInfo::needs_epoch`); a coordinate without one goes through the
  next operation, as in PROJ.
- `xeibe-reproject`: every live EPSG CRS now converts. The five projection
  methods PROJ has no mapping for run from EPSG's formulas: Lambert Conic
  Conformal (West Orientated), Polar Stereographic (variant C), Lambert
  Conic Near-Conformal, Tunisia Mining Grid and Transverse Mercator Zoned
  Grid System. 21 CRSs didn't convert before, and the 26 CRSs on these
  methods are now identified from WKT.
- `xeibe-reproject`: Lambert Conic Conformal (2SP Belgium) now turns the
  grid by 29.2985″, as EPSG defines the method and PROJ doesn't.
  Coordinates in BD72 / Belge Lambert 72 (EPSG:31300), the one CRS on it,
  move by 745 m from 0.2.0 and from PROJ, onto EPSG's worked example.
  Belgian Lambert 72 (EPSG:31370) is unchanged. PROJ strings still write
  the CRS as PROJ does, without the turn.
- `xeibe-reproject`: hydroid models to chart datum depths ("Geographic3D to
  Depth", EPSG methods 1116 and 1121), which PROJ can't run. ETRS89 +
  LAT-NLD or MSL-NLD depth now converts to ETRS89, also from UTM and RD
  with those depths.
- `xeibe-reproject`: heights on a national realization of ETRS89 reach the
  ensemble through the realization's own geoid model. ETRS89-SVK [SKTRF09]
  + EVRF2007 height to ETRS89 had no transformation, and SKTRF09 + Baltic
  1957 height took the Czech geoid model: its results change.
- `xeibe-reproject`: EPSG's concatenated operations with two vertical
  conversions in a row ("KOC CD height to KOC WD depth (ft) (1)": an
  offset, height to depth, metres to feet) were left out. They now convert
  as in PROJ.
- `xeibe-reproject`: EVRF2019 zero-tide to mean-tide heights (EPSG method
  1107), from EPSG's formula, which PROJ doesn't import. It is in the
  choice, so 4 pairs change: 0.2.0, like PROJ, applied a constant −0.054 m
  everywhere, and the formula goes from −0.053 m at 42°N to +0.072 m at
  69°N.
- `xeibe-reproject`: EPSG's polynomial transformations (methods 9645, 9648,
  9651 to 9654 and 9617), which PROJ doesn't import. Those that do at
  least as well as what PROJ chooses are in the choice, so their pairs
  change from 0.2.0 and from PROJ: TM75 to ETRS89 (1) and to WGS 84 (1)
  (0.4 m, over the 1 m Helmert), Fiji's (over a route through a 5 m
  Helmert) and ED50 to ED87 (1) (1 m, like the Helmert). Madrid 1870
  (Madrid), which had no transformation, converts to ED50. The others
  (NAM's RD polynomials, ED50 to WGS 84 (35), Belge Lambert 72 to ED50 /
  UTM zone 31N) run only with `Transform::via`.
- `xeibe-reproject`: time-specific Helmert transformations (EPSG methods
  1065 and 1066), which hold at one epoch and which PROJ can't run. They
  run with `Transform::via`, and in the choice only for a coordinate at
  the operation's epoch (to the thousandth of a year), inside its area,
  when nothing else there is more accurate: "WGS 84 to ETRS89 (2)" at
  2014.81 in the German and Dutch North Sea, say. Every other coordinate,
  and every one without an epoch, chooses as before. The routes are listed
  last, with `OperationInfo::only_at_epoch`. A pair with only such routes
  now sets up, and its coordinates fail without an epoch
  (`CoordinateError::MissingEpoch`) or at another one (`EpochOutOfRange`).
  At the epoch such a pair's route converts them whatever its area, as any
  only operation does ("ITRF2000 to SIRGAS 2000 (1)" at 2000.4).
  `Transform::explain_point` says of such a route that the coordinate isn't
  at its epoch (`Outcome::NotAtEpoch`), and of an operation it displaces
  why (`PassReason::AtEpoch` when the two are as accurate). The reproject
  page marks these routes, and doesn't count them among the candidates.
- The reproject page takes a coordinate epoch, optionally: none by
  default, one decimal year for every point, or each point's own as a
  fourth value on its line (`x y z t`, as `cs2cs` reads it), chosen in the
  operation options. With it the time-dependent operations run at that
  epoch, a deformation model's points convert, and a point at a
  time-specific Helmert's epoch goes through it. Where an operation
  depends on the epoch and none is set, its card says so and offers to
  set one (the operation's own, for a time-specific Helmert), and lines
  of four numbers come with the offer to read the fourth as the epoch.
  The PROJ commands carry the epoch as the fourth column; the output is
  the coordinates alone, and swapping source and target puts each
  point's epoch back.
  `xeibe-reproject`: `Transform::explain_point_at`,
  `trace_point_at`, `operation_for_at` and `operation_index_for_at`, for a
  coordinate with an epoch of its own, as `convert_at` converts it.
- The reproject page places the points of a CRS that isn't in degrees
  from Greenwich where they are: NTF (Paris), in grads from the Paris
  meridian, and the projected CRSs on it (the Lambert zones), say. Before,
  their points were warned about as outside the CRS's area of use, "the
  points' bounds" and the distances between results were off, latitudes
  over 90 grad were refused, and the CRS's card gave the prime meridian's
  longitude in grads as degrees.
- `xeibe-crs` 0.4.3: the operations table gains the transformations of the
  methods above that PROJ doesn't import (EVRF2019's and the polynomials).
- Rust API changes that break callers, besides those above:
  `MemberRule::element` gave way to `MemberRule::matches`;
  `xeibe_geom::arcs::arc_by_bulge_midpoint` takes a `BulgeNormal`;
  `xeibe_wfs::paging::NextPage`, `CoordinateError`, `Outcome`, `PassReason`
  and the `Error` enums of `xeibe-reproject` and `xeibe-wfs` have new
  variants; `OperationInfo`,
  `Capabilities`, `Constraints`, `GeometrySniff`, `GeometryStats`,
  `InferenceOptions`, `GmlOptions` and `WfsOptions` have new fields; and
  `xeibe_io::Error::HttpStatus` names the URL the response came from after
  redirects.

## 0.2.0

- `xeibe-reproject`: `Crs::from_user_input` reads a CRS from text in any
  form pyproj's `CRS.from_user_input` takes: EPSG codes in their usual
  spellings (`2180`, `EPSG:2180`, OGC URNs and URLs, `EPSG:2180+9650`),
  OGC's CRS84, CRS83 and CRS27, EPSG names and aliases, Esri's old codes of
  EPSG CRSs (`ESRI:102100`), PROJ strings (with or without `+type=crs`),
  WKT and PROJJSON. `user_input::parse` says which one a text is without
  reading it.

## 0.1.0

First release. Experimental: the Rust API, the CLI, the Python module and the
settings file will change, in breaking ways.

- GML 2, 3.1, 3.2 and 3.3 files and WFS 1.0, 1.1 and 2.0 responses (with
  paging) read into Arrow record batches with GeoArrow geometry, streamed
  with bounded memory and parsed in parallel, with schemas inferred from the
  data.
- Writers for Parquet with GeoParquet metadata and for Arrow IPC; a
  DataFusion table provider and `read_gml()`.
- Pure-Rust coordinate conversion (`xeibe-reproject`) with EPSG Dataset
  13.106 embedded (`xeibe-crs` 0.4.2).
- The `xeibe` command: `cargo install xeibe-cli`, or the binaries attached to
  this release (Linux x86_64 and aarch64, macOS arm64, Windows x86_64).
- The `xeibe` Python package: `pip install xeibe`.
