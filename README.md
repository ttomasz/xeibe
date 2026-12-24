# xeibe

An AI-generated Rust library for reading **GML (Geography Markup Language)** files and **OGC WFS (Open Geospatial Consortium Web Feature Service)** responses as **Apache Arrow**
record batches with **GeoArrow** geometry. The batches can be written to Parquet or
GeoParquet, queried with DataFusion or SedonaDB, or passed to Python.

- GML 2, 3.1, 3.2 and 3.3, including curves; WFS 1.0, 1.1 and 2.0 with paging.
- Streaming with bounded memory, parsed in parallel.
- Schemas inferred from the data, with explicit, configurable rules.

> **Warning: experimental, not for production use.** xeibe is AI-generated
> and has not been thoroughly tested yet. Its interfaces (the Rust API, the
> CLI, the Python module and the settings file) are not stable and will change
> in the near future, in breaking ways. Do not use it in production.

Every crate is implemented and the test suites pass. The design lives in
[`docs/`](docs/README.md), and [`docs/support-matrix.md`](docs/support-matrix.md)
tracks what is supported.

## Crates

| Crate | Role |
|---|---|
| `xeibe-core` | Streaming XML, namespaces, feature splitting, byte sources, zip |
| `xeibe-crs` | EPSG CRS facts, PROJJSON and coordinate operations, generated from the EPSG dataset |
| `xeibe-esri` | Esri's names of EPSG CRSs and datums, for reading ESRI WKT, generated from Esri's data |
| `xeibe-reproject` | Pure-Rust coordinate conversion between CRSs |
| `xeibe-geom` | GML geometry, WKB, CRS and axis order |
| `xeibe-schema` | Scanning and schema inference |
| `xeibe-arrow` | `scan()` and `read()`: features to Arrow, settings file, parallel pipeline |
| `xeibe-export` | Writers: Parquet with GeoParquet metadata, Arrow IPC |
| `xeibe-io` | HTTP and object-store inputs |
| `xeibe-wfs` | WFS capabilities and paged reads |
| `xeibe-datafusion` | DataFusion table provider and `read_gml()` |
| `xeibe-cli` | The `xeibe` command: `gml scan`, `gml convert`, `wfs layers`/`count`/`convert` |
| `xeibe-py` | Python module `xeibe` |
| `xeibe-proj-py` | Python package `xeibe_proj`, with a pyproj-compatible API |
| `xeibe-wasm` | Bindings for the GML page in [`web/`](web/) (not published) |
| `xeibe-wasm-reproject` | Bindings for the reproject page in [`web/`](web/) (not published) |
| `xeibe-testkit` | Test support for the suites (not published) |

Setting up a development environment is described in [`CLAUDE.md`](CLAUDE.md).

## Licensing

**Not everything in this repository is under the same licence.** xeibe's own
code and documentation are released under **CC0 1.0** (public domain
dedication, see [`LICENSE`](LICENSE)). The parts below come from other
projects and keep their licences.

### Third-party code and data in the crates

| Where | What | Licence | Notice |
|---|---|---|---|
| `xeibe-reproject` | Code ported from [PROJ](https://proj.org) (projections, grids, geodesics and more) and tables taken from it; each ported module names its PROJ source file | MIT | [`PROJ-NOTICE.md`](crates/xeibe-reproject/PROJ-NOTICE.md) |
| `xeibe-crs` | Data from the EPSG Geodetic Parameter Dataset, owned by IOGP | [EPSG Terms of Use](https://epsg.org/terms-of-use.html) | [`EPSG-NOTICE.md`](crates/xeibe-crs/EPSG-NOTICE.md) |
| `xeibe-esri` | Esri's names and codes for EPSG objects | Apache 2.0 | [`ESRI-NOTICE.md`](crates/xeibe-esri/ESRI-NOTICE.md) |
| `xeibe-proj-py` | Python code that follows [pyproj](https://github.com/pyproj4/pyproj) | MIT | [`NOTICE.md`](crates/xeibe-proj-py/NOTICE.md) |

These licences apply alongside CC0, not as alternatives to it: if you
redistribute one of these crates, or something built with it, pass its notice
on. The `xeibe` command, the Python packages and the web pages all include the
PROJ code and the EPSG data; only the `xeibe-proj` Python package also includes
Esri's names.

### Test data

**The test data in [`tests/data/`](tests/data/) is not all CC0 either.** Much of
it is excerpts of real datasets, and each keeps its publisher's licence. Most
are public domain or need only attribution (such as CC BY 4.0, Licence Ouverte
and Datenlizenz Deutschland), but some are **share-alike** (CC BY-SA 3.0
Estonia and CC BY-SA 4.0). Keep the required attribution when you redistribute
the files. The details are in:

- [`tests/data/BOM.md`](tests/data/BOM.md): the source, licence and attribution
  of every dataset excerpt;
- [`tests/data/reprojection/grids/README.md`](tests/data/reprojection/grids/README.md):
  the same for the datum and geoid grids;
- [`tests/data/README.md`](tests/data/README.md): everything else, including
  test vectors that contain EPSG and Esri data;
- [`LICENSE-GDAL.txt`](tests/data/LICENSE-GDAL.txt) and
  [`LICENSE-STEMLab.txt`](tests/data/LICENSE-STEMLab.txt): the MIT licences of
  the GDAL test-suite snippets and the IndoorGML samples.

### Downloaded data

Some data is downloaded by scripts and never committed: the raw test corpus
(`example_data/`, sources and licences in
[`example_data/SOURCES.md`](example_data/SOURCES.md)) and the OGC schemas and
specifications (`ogc_schemas/`, under OGC's terms).
