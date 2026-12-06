# xeibe: GML → GeoArrow

A set of Rust crates that read **GML** (Geography Markup Language) documents and
**WFS** (Web Feature Service) responses and convert them into **Apache Arrow** record batches with
**GeoArrow** geometry columns. The resulting batches can be written to Parquet or
GeoParquet, queried with DataFusion or SedonaDB, or passed to Python.

> **Status: early implementation.** Every crate is implemented and the test suites
> pass, but the API isn't stable yet. These documents describe the design and remain
> the source of truth. [`support-matrix.md`](support-matrix.md) tracks what is supported.

## Goals

- **Bulk conversion** of large GML files (multi-GB) and complete WFS datasets,
  following pagination until every feature has been fetched.
- **GML 2, 3.1, 3.2 and 3.3.** The target is the simple-feature part of GML plus curves,
  not all of GML. Of GML 3.3's additions, that is the compact geometry encodings.
- **Streaming.** Memory stays bounded no matter how large the input is.
- **Lossless where possible.** Curves are kept as curves. Identifiers such as `0012`
  stay strings. Repeated elements become lists that stay aligned with each other.
- **Schema inference first.** Real datasets rarely come with a usable XSD.
  The schema is inferred from the data using explicit, configurable rules.
- **Flat schemas with rich Arrow types.** One column per leaf path, no nested
  structs. `Utf8View`, `Date32`, `Timestamp`, `List`, `Map` and GeoArrow extension
  types.
- **Pure Rust.** No GDAL or other C dependencies. Can run on WebAssembly.

## Non-goals

- 3D models in their own right: CityGML is read as tables (solids as
  MultiPolygon Z, see the [support matrix](support-matrix.md)), not as meshes,
  textures or topology.
- Resolving `xlink:href` references beyond a feature. They are kept as string
  columns, which can be used as foreign keys. Only geometry that a feature
  shares within itself (CityGML's solids made of its surfaces' polygons) is
  followed.
- XSD-driven schema mapping in the style of GDAL's GMLAS driver.
- **Writing GML, ever.** The project converts in one direction only, GML → GeoArrow.
  There will be no GML encoder, no round-tripping, and no WFS-T (transactions).
- Coverages, topology, GML 3.3 linear referencing, and GML dictionaries or CRS
  definitions.

## Documents

| Document | Contents |
|---|---|
| [architecture.md](architecture.md) | `scan` / `read` API, settings file, crate layout, data flow, sources, parallelism, integrations |
| [schema-inference.md](schema-inference.md) | Scan, path tree, value statistics, `InferenceOptions`, rule engine, sampled schemas, `--explain` |
| [type-mapping.md](type-mapping.md) | How XML values and structures map to Arrow types; field metadata |
| [geometry.md](geometry.md) | GML geometry → GeoArrow/WKB, curves, CRS and axis order |
| [wfs.md](wfs.md) | WFS bulk-read client: paging, pages streamed into a read |
| [reprojection.md](reprojection.md) | Pure-Rust reprojection from the EPSG data: levels, PROJ's operation selection, validation |
| [pyproj-compat.md](pyproj-compat.md) | pyproj-compatible Python package `xeibe_proj` over `xeibe-crs` and `xeibe-reproject`: scope, extras, phases (all four built) |
| [crs-wkt.md](crs-wkt.md) | Reading and writing CRS WKT (WKT1, ESRI, WKT2) through PROJJSON, identifying EPSG codes, and Bound CRSs (implemented) |
| [pyproj-phase2.md](pyproj-phase2.md) | The rest of `xeibe_proj`'s phase 2: the full geodesic port and `Geod`, `Proj`, `to_2d`/`to_3d`, units, selection options, operation JSON/WKT, grid downloads (built) |
| [pyproj-phase3.md](pyproj-phase3.md) | `xeibe_proj`'s phase 3: `install_as_pyproj()` and GeoPandas, PROJ strings, builders, CF, GeoArrow, Pyodide (built) |
| [web.md](web.md) | Browser page on WebAssembly: layout, map views, inputs, network limits, building it (first version built) |
| [web-reproject.md](web-reproject.md) | The page split into a landing page, the GML page and a reproject page: two wasm builds, coordinate input, operation metadata, why an operation is chosen (proposed) |
| [support-matrix.md](support-matrix.md) | Supported, planned and out-of-scope GML/WFS features (progress tracker) |
| [testing.md](testing.md) | How the test suites are organized: synthetic tests, the samples, the GDAL reference |
| [benchmarks.md](benchmarks.md) | `cargo bench`: synthetic datasets, what each crate's benchmarks measure, comparing runs, reference numbers |
| [releasing.md](releasing.md) | Versions, tags and the release workflow: crates.io, CLI binaries, PyPI, licences in the artifacts |
| [links.md](links.md) | External resources for testing, including GDAL's GML autotests |

## Key decisions

| Decision | Rationale |
|---|---|
| Separate crates: core / crs / reproject / geom / schema / arrow / io / wfs / integrations (DataFusion, CLI, Python) | Users who only need geometry don't pull in Arrow. Each part is testable on its own. |
| Standalone project with a thin DataFusion adapter, instead of developing inside SedonaDB | Faster iteration while the API is unstable. Also usable outside SedonaDB. Upstream an adapter later. |
| `geo-traits` as the geometry interface | One GML geometry model can feed GeoArrow builders, WKB writers and `geo`. |
| Schema inference = **observation** (path tree) + **policy** (`InferenceOptions`) | Different rules can be applied to one scan. Decisions can be explained. |
| XML attributes always prefixed with `@` | Predictable, never collides with element names. |
| **Flat schemas**: one column per leaf path. A column is a list when an element on its path repeats; lists under the same repeated element are padded with nulls so that they stay aligned | Geometry is always a top-level column, as GeoParquet requires. GDAL/QGIS, pandas and CSV/GPKG exports handle flat columns and lists of scalars much better than nested structs. Schemas merge across files by column. Much simpler builders. Aligned lists can be zipped back into records. In the corpus, 97% of feature types have no repeated element with several leaves. |
| No `Decimal128` | Poor support in downstream tools. Uses a "value-lossless" float rule instead. See type-mapping. |
| Two operations: **scan** (layers + schemas, full or sampled) and **read** (one layer, given or sampled schema) | Same model as DataFusion/Spark/Polars: pass a schema or infer it from a sample. Scan once, keep the schema, read many times. |
| Read parameters and schemas are kept apart; both fit in one JSON **settings file**. A schema maps `name → {type, path}`; without `path` the name is the path. Types are Arrow strings or PostgreSQL-style aliases (`text`, `bigint`, `timestamptz`, `text[]`, `geometry(Point)`) | Editable by hand, reusable across inputs of the same kind. CRS and axis order are parameters, not schema. |
| Scan and read are decoupled: the scan decides names, types and lists; the read only matches paths | Names are free (the scan suggests the shortest unique one). The read needs no naming rules. |
| **Stateless: every source is one sequential stream.** No download cache, no chunk index, no range requests, no saved WFS pages | Important servers such as geoportal.gov.pl don't support range requests. The splitter skips other layers cheaply, so an index buys little. Caching is left to the embedding framework. Much less to build and to keep consistent. |
| Zip kept minimal: the `zip` crate as it is, **local files only**, GML members found by content, one input per archive, no zips inside zips | DataFusion, Spark and Polars don't read zip at all. Only GDAL does it thoroughly. Remote zips are downloaded by the user. |
| A read without a schema samples **the requested layer**, with conservative types | Layers stored one after another (PRG) make a sample of the file's start useless. A frozen schema must accept data it hasn't seen. |
| One layer per read; the CLI stays simple (`gml scan`, `gml convert` one layer, `wfs`) | A multi-output read needs unbounded buffering when outputs drain at different speeds. |
| `ByteSource` in `xeibe-core` is synchronous. Async I/O lives in `xeibe-io` | Parsing is CPU-bound, and the core stays free of runtimes. DataFusion's `object_store` is adapted to it. |
| Parquet output: WKB + the native Parquet `GEOMETRY` type + GeoParquet 1.1 metadata | Row-group bbox statistics work for new readers, and the `geo` metadata keeps older ones working. Columns with curves are an error unless linearized: GeoParquet 1.1 forbids curve types. |
| xlinks kept as strings; only geometry references within one feature are followed | Keeps reading streaming: a feature is in memory anyway, and nothing outside it is needed. Works as foreign keys for SQL joins. |
| The schema is the projection: content outside it is not read, and not reported | Leaving a column out is how a user skips data, and skipped subtrees aren't parsed. The Arrow schema never changes mid-stream. May be revisited (e.g. an opt-in column for unread content). |
| Where the specs are silent (e.g. `ArcByCenterPoint` angle convention, `EPSG:XXXX` axis order), follow GDAL | Most existing GML has been checked against GDAL. Marked **[GDAL]** in the docs |

## Test corpus

Curated samples in `tests/data/` (committed; see its `README.md`): 18 small
extracts listed in `samples.toml`, each with GDAL's `ogrinfo` output and a verified
axis order. They cover GML 2 with `<gml:coordinates>`, GML 3.1.1, 3.2 and 3.3, WFS 1.0,
1.1 and 2.0 responses from MapServer and GeoServer, arcs and circles, AdV CRS URNs
and the common srsName forms. `tests/data/gdal/` holds geometry snippets from GDAL's
test suite.

Real data in `example_data/` (not committed):

- **PRG address points** (Polish national address register): GML 3.2, 0.6–3.3 GB per
  file. Three feature types stored one after another (`AD_Miejscowosc`,
  `AD_UlicaPlac`, `AD_PunktAdresowy`). About 1.1M `xlink:href="#…"` references.
  `srsName="EPSG:2180"` in short form with coordinates in x/y order. Contains empty
  elements, INSPIRE-style type-wrapper elements, and datetimes both with and without
  a time zone.
- **BDOT10k** (Polish national topographic database): a multi-file package with XSDs.
- **PRG administrative boundaries** (`A00_Granice_panstwa.gml`, national border;
  `A01_Granice_wojewodztw.gml`, voivodeship borders): `gml:Surface` geometries.

- **Wallonia LPIS and GSA** (agricultural parcels, data.europa.eu): GML 3.3 by
  declaration. The root declares GML 3.3's encoding-rule namespace (`gmlexr`), and
  every element is GML 3.2's. No real data with GML 3.3 compact encodings was found;
  those are tested with hand-written snippets and GDAL's.
- **WFS**: capabilities and small `GetFeature` responses from the endpoints in
  `example_data/wfs/endpoints-*.txt` (geoportal.gov.pl and data.europa.eu).
- **Portal downloads**: GML files selected from the Polish and EU portal
  inventories.

Still needed: an `ArcByBulge` test case with independently known geometry (see
the support matrix).

Reference material:
- `ogc_schemas/`: a local copy of schemas.opengis.net, plus the spec PDFs (GML 2.1.2,
  3.1.1, 3.2.1, 3.3 (10-129r1); GML SF profile 2.0; WFS 1.0/1.1/2.0.0/2.0.2; FES 2.0.2; OWS Common 2.0;
  CRS naming 07-092r3, 09-048r7, 11-135r2). The docs cite sections as `07-036 §10.4.7`
  and similar.
- [links.md](links.md): links, including GDAL's GML autotests.
- `scripts/schema_coverage.py` checks that every schema element appears in the
  support matrix.
- `scripts/gdal <cmd>` runs GDAL **3.13.3** (Docker image `ghcr.io/osgeo/gdal:ubuntu-full-3.13.3`,
  with the GML, GMLAS, WFS, Parquet and Arrow drivers) as the reference implementation.
  The system GDAL is 3.8.4 and has no Parquet driver. The script keeps a
  background container running, so calls take ~50 ms instead of ~5 s.
  `example_data/`, `ogc_schemas/` and `tests/data/` are mounted read-only, so GDAL
  can't write `.gfs` files there. Write outputs to `target/gdal/`.
  `scripts/gdal --stop` removes the container.
- `scripts/validate-gml FILE…` validates samples offline with `xmllint --stream`
  against the schemas named in their `xsi:schemaLocation`. `schemas-extra/catalog.xml`
  maps `schemas.opengis.net` to `ogc_schemas/`, and `schemas-extra/` also holds the
  W3C `xlink.xsd`/`xml.xsd` and the extracted OGC xlink 1.0.0 schemas (both folders
  are git-ignored and built by `scripts/fetch_ogc_schemas.py`). Use `--schema ns=path` for
  local application schemas and `--net` for remote ones.
- Rust test tooling: `cargo nextest run --workspace`. The suites are written
  against these documents: see [testing.md](testing.md).

## Open questions

None at the moment. Decisions taken on former open questions are recorded where
they apply: srsName normalisation, CRS names and `crs_type` in
[geometry.md](geometry.md#open-questions-srsname--crs), the `DescribeFeatureType`
hint in [wfs.md](wfs.md#schema-hint-from-describefeaturetype), HTTP inputs and
settings files in [architecture.md](architecture.md).
