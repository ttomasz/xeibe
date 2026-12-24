# xeibe-crs

EPSG CRS facts and PROJJSON definitions, for the axis-order decision and for
GeoArrow/GeoParquet CRS metadata, and EPSG's CRS aliases, for srsNames that
give a name (`PL-1992`) instead of a code. Part of
[xeibe](https://github.com/ttomasz/xeibe); see its
[geometry document](https://github.com/ttomasz/xeibe/blob/main/docs/geometry.md) for how they are used. Since 0.2.0 also
EPSG's coordinate operations, datums and areas of use, from which
`xeibe-reproject` chooses datum transformations (see the
[reprojection document](https://github.com/ttomasz/xeibe/blob/main/docs/reprojection.md)).
Since 0.3.0 also each CRS's areas of use and scopes, and EPSG's remarks.
Since 0.4.2 also EPSG's ellipsoids, prime meridians, datums and conversions on
their own, with their names, for looking one up by code or name.

> **Warning: experimental, not for production use.** This crate is
> AI-generated and has not been thoroughly tested yet. Its interfaces are not
> stable and will change in the near future, in breaking ways. Do not use it in
> production.

Everything in `src/table.rs`, `src/aliases.rs`, `src/names.rs`, `src/datums.rs`, `src/deprecations.rs`, `src/units.rs` and `data/` is **generated** by
`scripts/gen_crs_tables.py`; do not edit any of it by hand. `src/lib.rs` and the
tests are hand-written.

The embedded data is the EPSG Geodetic Parameter Dataset, which is IOGP's, not
CC0 like the rest of this workspace. **[`EPSG-NOTICE.md`](EPSG-NOTICE.md) is the
notice the EPSG terms require us to pass on** — read it before redistributing
anything built from this crate.

## Where the data comes from

From the EPSG Dataset's own relational release, not from PROJ's `proj.db`:

```mermaid
flowchart TD
    A["epsg.org<br/>EPSG-v13_103-PostgreSQL.zip"] -->|"27 MB of DDL + INSERTs"| B["SQLite<br/>(BOM strip, no translation)"]
    B --> C["render PROJJSON<br/>per CRS"]
    B --> D["extract CRS facts<br/>axis, dimension, units, area"]
    E["epsg.org<br/>EPSG-v13_103-WKT.Zip"] -->|"EPSG's own WKT2"| F{"differential<br/>check"}
    C --> F
    F -->|"disagrees"| G["refuse to write"]
    F -->|"agrees"| H["data/projjson.bin"]
    D --> I["src/table.rs"]
    B --> J["aliases naming<br/>one CRS"] --> K["src/aliases.rs"]
    B --> R["method and parameter<br/>names and aliases"] --> S["src/names.rs"]
    B --> T["datum names<br/>and aliases"] --> U["src/datums.rs"]
    B --> V["replacements of<br/>deprecated CRSs"] --> W["src/deprecations.rs"]
    B --> X["units of measure<br/>and their factors"] --> Y["src/units.rs"]
    B --> L["coordinate operations,<br/>datums, areas of use"] --> M["data/operations.bin"]
    B --> N["each CRS's areas of use<br/>and scopes, by reference"] --> O["data/usages.bin"]
    B --> P["remarks on CRSs<br/>and operations"] --> Q["data/remarks.bin"]
    B --> Z["ellipsoids, prime meridians,<br/>datums, conversions"] --> AA["data/objects.bin"]
```

No PROJ, GDAL, pyproj or network access is involved, at generation time or at
run time. Three reasons for going to EPSG directly rather than through PROJ:

- it is the authoritative source, and more current than whatever EPSG version a
  given PROJ release happens to bundle;
- it includes **deprecated** CRSs, which PROJ partly drops and the EPSG WKT
  release omits entirely. Real data uses them: `EPSG:27582` is deprecated and
  appears in our corpus;
- the PostgreSQL scripts load into SQLite unmodified apart from a UTF-8 BOM, so
  there is no SQL translation layer to get wrong.

## Regenerating

```sh
scripts/fetch_epsg_dataset.py                   # sign in, download into example_data/
scripts/gen_crs_tables.py                       # uses example_data/EPSG-*.zip
scripts/gen_crs_tables.py --sql PATH --wkt PATH
scripts/release.py epsg-update                  # minor bump, changelog entries
```

The archives come from <https://epsg.org/download-dataset.html>, which needs a
free account. `fetch_epsg_dataset.py` reads `EPSG_LOGIN_USER` and
`EPSG_LOGIN_PASSWORD` from the environment or a git-ignored `.env`. EPSG
publishes a few releases a year.

The script prints what it did, rewrites `Cargo.toml`'s version metadata and
prepends to [`CHANGELOG.md`](CHANGELOG.md) — one entry per EPSG release, with
EPSG's release note, the change requests behind it (resolved against the
dataset's `epsg_change` table) and the measured effect on this crate. Skipping
several releases still produces a complete history, and re-running adds
nothing.
It **refuses to write** if anything fails to render or if the WKT check
disagrees. Regeneration is reproducible: the same release always yields
byte-identical output.

`scripts/release.py epsg-update` then does the release side, which the
generator leaves alone: the minor bump an EPSG update needs (see
[Versioning](#versioning)), with the workspace's requirement, and a line for
the update in the changelogs: [Changelog](#changelog) below, and
`## Unreleased` in the workspace's and `xeibe-proj`'s. It bumps only if the
version is on crates.io already, so a second update before a release keeps
the version the first one gave. It compares the version's build metadata
with `HEAD`'s, so run it before committing the regenerated crate
(`--since REV` otherwise).

### Automated

`.github/workflows/epsg.yml` runs daily. Its `check` job asks the public EPSG
API (no account) whether a newer release exists; if so the `update` job
downloads it, regenerates, bumps the version (`release.py epsg-update`),
runs the regression diff and the independent verification, regenerates the
committed PROJ test vectors from the same release
(`scripts/gen_epsg_vectors.sh`), runs the tests, and opens a pull request
whose description carries EPSG's own release notes. The
changelog lines it adds only name the EPSG releases: say what changed in them
before merging.

Both jobs live in one workflow because a workflow cannot reliably dispatch
another with `GITHUB_TOKEN` — events raised by that token do not start new runs
— so `needs:` is the dependable gate.

The update job signs in with the `EPSG_LOGIN_USER`/`EPSG_LOGIN_PASSWORD`
secrets, or takes the two archive URLs directly if you would rather configure
no secrets.

The sign-in is an OpenID Connect flow and works headless — no browser needed.
Two things make it fiddly: the login form's submit button is a named field
(`button=login`) whose absence is treated as a *cancel*, and the OIDC result
comes back as a self-submitting `form_post` whose markup uses single quotes.
The credentials only ever read the link targets off the gated page; the
archives themselves are public CDN URLs fetched unauthenticated.

## Verifying

`scripts/verify_crs_tables.py` adds what the WKT gate cannot cover:

| check | what it catches |
|---|---|
| `--self` | blob index, facts table and documents disagreeing |
| `--schema` | invalid PROJJSON, **including the deprecated CRSs** |
| `--pyproj` | semantic differences against an independent implementation |
| `--regression` | codes removed, axis orders flipped, units changed since the last release |

The schema check earns its keep: it found four doubly-derived vertical CRSs
(`EPSG:8051` = MSL depth (ft) ← MSL depth ← MSL height) emitted as nested
`DerivedVerticalCRS`, which PROJJSON forbids — and which the WKT oracle was
blind to, because those are exactly the four CRSs EPSG's own WKT export gives
up on.

PROJ diverges from us in two known ways, both allow-listed by name so a *new*
divergence fails: it flattens derived vertical CRSs, and it omits the
Krovak Modified coefficients that EPSG defines. EPSG's own WKT backs our
rendering in both cases.

## The correctness gate

EPSG also publishes every non-deprecated CRS as WKT2:2019 — an independent
rendering of the same database, by EPSG, already normalised. The generator
parses it and compares projection method, parameter values and axis directions
against its own output. It currently agrees on **7,465/7,465** comparable CRSs.

This matters more than schema validation, because the failure mode here is not
invalid output: it is *plausible* output with wrong numbers. Every normalisation
bug found so far produced well-formed, schema-valid, silently incorrect data,
and the WKT diff is what caught them. The WKT release covers non-deprecated CRSs
only, which is exactly why it is the oracle and not the source.

## Normalisations applied to the raw tables

EPSG's relational data is not normalised for direct use. The EPSG terms permit
representation changes that preserve numeric equivalence, and these are the ones
made (`EPSG-NOTICE.md` states them for redistribution purposes):

- **Sexagesimal angles are decoded.** Units of measure 9110 (`DDD.MMSSsss`),
  9111 (`DDD.MMm`) and 9121 pack degrees, minutes and seconds into one decimal
  number, positionally, right-padded: `-58.3` is −58°30′ = −58.5°, not −58.3°
  and not −58°03′. This affects 2,692 CRSs. Those units have no conversion
  factor, so generic unit handling would pass the raw number straight through —
  the generator therefore **asserts** rather than defaulting. Values are decoded
  *and* relabelled as degrees. Fields are never range-checked: EPSG:10788
  genuinely stores `44.75` meaning 44°75′ = 45.25°.
- **Degree display formats take the degree factor.** Units 9107, 9108 and
  9115–9120 describe how a degree is *written* ("45°30′15″N"), not what it
  measures.
- **Unit 9122** ("degree (supplier to define representation)") is emitted as
  unit 9102 ("degree").
- **Spheres use the radius form.** `ellipsoid_shape = 0` becomes PROJJSON's
  `{"radius": …}` rather than equal semi-axes.
- **20 worked examples are skipped.** EPSG publishes entries like `EPSG seismic
  bin grid example A` and `enter here name of I=J+90 bin grid` as if they were
  CRSs. PROJ omits them too.

Nothing else is recalculated, re-fitted or reprojected.

## Why the two tables have different shapes

|  | `src/table.rs` | `data/projjson.bin` |
|---|---|---|
| Used | on the axis-order hot path | once per geometry column, only when writing metadata |
| Size | 2.8 MB of Rust source | 640 KiB for all 9,176 CRSs |
| Form | sorted `static` array | 144 LZ4 blocks of 64 CRSs |
| Cost | binary search, no allocation or lazy init | one block (~100 KiB) decompressed and cached |

`table.rs` is generated Rust rather than a binary blob because it is small
enough to stay readable and reviewable in diffs, needs no parsing code, and is
const-evaluated — it adds under a second to a clean build despite its size.

PROJJSON is 12.5 MiB raw and compresses to 2.8% of that, so it cannot be a
`static`. Sharding by code means a lookup decompresses ~98 KiB instead of the
whole thing, and shards are cached after first touch. `src/lib.rs` documents the
container layout.

## Deliberate limits

- **Areas of use are EPSG's own WGS 84 bounds, verbatim.** They are *not*
  reprojected into each CRS's units or axis order: that needs a projection
  engine, and the result would be our number rather than EPSG's — which the EPSG
  terms would not let us attribute to the dataset. `area_in_axis_order()`
  therefore returns `None` for projected CRSs, so the range check abstains
  rather than comparing metres against degrees.
- **Coordinate operations without grid files.** Operations are extracted as
  PROJ imports them (the same methods, supersession rules and concatenations),
  plus the transformations of a few methods PROJ doesn't import (EVRF2019
  zero-tide to mean-tide heights, the polynomials),
  parameters included, but grid-based ones only name their grid file: the
  grids themselves aren't part of the EPSG Dataset
  ([reprojection document](https://github.com/ttomasz/xeibe/blob/main/docs/reprojection.md), level 3).
- **CRS names change between EPSG releases** and must never be matched on.
  EPSG:2180 is `ETRS89 / PL-1992` in v13.103 and was `ETRF2000-PL / CS92` in
  v12.029.

## Versioning

```
0.1.0+epsg-13.103
└─┬──┘ └────┬────┘
  │         └── the EPSG Dataset version, rewritten by the generator
  └── the crate's own version: a minor bump for each EPSG update
```

The semver core is the crate's own and follows Cargo's 0.x rule: a minor bump
is a breaking change, a patch a compatible one. **Every EPSG update is a minor
bump**, even when the API doesn't change, because the results do: EPSG may
correct a parameter, supersede an operation or add one that
`xeibe-reproject`'s selection then prefers, and the same code then gives
different coordinates. A patch would reach dependents through `cargo update`
unasked; a minor bump makes them opt in. `scripts/release.py epsg-update` makes
it. Patches are for changes that don't come with a new EPSG release, such as
a generator fix or more data from the same release; those are bumped by hand.

The EPSG version rides along as build metadata, which Cargo shows but ignores
when resolving, so it can't stand for the bump: crates.io takes
`0.5.0+epsg-13.111` for the `0.5.0` it has already. This is the same approach
`curl-sys` and `libgit2-sys` use for bundled sources.

EPSG's numbering cannot be used as `major.minor` directly: `13.005` is not a
legal semver minor ("invalid leading zero"), `12.059a` and `12.059b` are real
releases with letters in them, and v13 runs two parallel streams (13.001–13.005
alongside 13.101–13.103, two of them released the same day) so the minor can go
backwards.

`EPSG_VERSION` and `EPSG_DATE` are also exposed as consts, and a test asserts
they match the Cargo version so the two cannot drift.

## Changelog

The crate's own versions; [`CHANGELOG.md`](CHANGELOG.md) lists the EPSG Dataset
releases embedded in each.

### 0.7.0

- EPSG Dataset v13.113 (2026-12-22); see [`CHANGELOG.md`](CHANGELOG.md).

### 0.6.0

- EPSG Dataset v13.112 (2026-12-18); see [`CHANGELOG.md`](CHANGELOG.md).
- EPSG Dataset v13.111 (2026-12-11), with v13.109; see
  [`CHANGELOG.md`](CHANGELOG.md): Norwegian and Swiss data, 9775 CRSs as
  before. The regeneration ran with the WKT cross-check (8941 of 8941
  agree).

### 0.5.0

- EPSG Dataset v13.108 (2026-11-30), with v13.107; see
  [`CHANGELOG.md`](CHANGELOG.md). EPSG published no WKT archive for
  v13.108, so the regeneration ran without the WKT cross-check
  (`--no-check`); `scripts/verify_crs_tables.py` passed with every check,
  the operations against PROJ's import of v13.108 included.
- `operations_json()` also has "SVY21 to SHD height" (EPSG:26012), on
  Singapore's height separation model (method 1166), which PROJ doesn't
  import and `xeibe-reproject` runs from EPSG's formula
  (`data/operations.bin`, `data/remarks.bin`).

### 0.4.3

- `operations_json()` also has the transformations of methods PROJ doesn't
  import, which `xeibe-reproject` runs from EPSG's formulas
  (`docs/reprojection.md`, "Beyond PROJ"): EVRF2019 zero-tide to mean-tide
  heights (method 1107) and the polynomials (9645, 9648, 9651 to 9654,
  9617), with their remarks (`data/operations.bin`, `data/remarks.bin`).
  The `xeibe-reproject` release after 0.2.0 needs them.

### 0.4.2

- `object(kind, code)`, `objects(kind)` and `objects_by_name(kind, name)`:
  EPSG's ellipsoids, prime meridians, datums and ensembles, and conversions
  on their own, as PROJJSON with their names and aliases
  (`data/objects.bin`), found by name in PROJ's order
  (`docs/pyproj-phase3.md`, "The objects table").
- `name_key(name)`: names compare lowercase in any script, without accents,
  with typographic apostrophes and dashes as ASCII ones and whitespace
  collapsed. `objects_by_name` and `alias` use it; `alias` ignored case
  only. Accents need the `unicode-normalization` crate.

### 0.4.0

- `replacements(code)`: the CRSs EPSG names as replacements of a
  deprecated one (`src/deprecations.rs`, from `epsg_deprecation`, 766
  pairs), as PROJ's `getNonDeprecated` gives them; for pyproj's
  `CRS.get_non_deprecated` (`docs/pyproj-phase2.md`).
- `UNITS_OF_MEASURE` and `unit(code)`: EPSG's units of measure with their
  kind and factor to SI, `factor_b / factor_c` as PROJ's database has it
  (`src/units.rs`); for pyproj's `get_units_map`.
- `method_code(name)` and `parameter_code(name)`: EPSG's operation methods
  and parameters by name or alias, case-insensitively (`src/names.rs`, 317
  method and 264 parameter names). They are for definitions that name
  methods without ids, such as WKT (`docs/crs-wkt.md`).
- `unit_code(name)`: EPSG's units of measure by exact name, for WKT1's
  unit authorities.
- `DATUMS`, `DATUM_ALIASES` and `datum(code)`: EPSG's datums and datum
  ensembles (code, name, kind, deprecation) and its aliases for them
  (`src/datums.rs`), for definitions that name datums without ids.
- `projjson()` gives datums EPSG's anchor epoch (`anchor_epoch`, about
  2,400 CRSs), as PROJ writes it.
- `CrsRecord::datum` and `CrsRecord::method`: the EPSG codes of each CRS's
  datum (or ensemble) and projection method, through its base CRS or
  horizontal part, which narrow identification's candidates
  (`docs/crs-wkt.md`). Breaking for code that builds `CrsRecord` values.
- `operations_json()` adds `methods` (EPSG's operation methods by code and
  name), `parameters` (its parameters, each with the kind of unit its values
  are in) and `projections` (each projected CRS's conversion code), for
  describing operations in PROJJSON.

### 0.3.1

- `operations_json()` gives each datum EPSG's own publication date as well
  as the date PROJ derives (the frame reference epoch first, which is 1989
  for every ETRF realization). `xeibe-reproject` prefers routes through the
  realizations EPSG published last when nothing else tells them apart.

### 0.3.0

- `projjson()` includes each CRS's areas of use (EPSG's description and
  box) and scopes, as PROJ writes them: `scope`, `area` and `bbox`, or
  `usages` when there are several. They are stored by reference in
  `data/usages.bin` (113 KiB), not repeated in every document, and
  `usages(code)` returns them.
- `crs_remarks(code)` and `operation_remarks(code)`: EPSG's remarks, from
  `data/remarks.bin` (145 KiB), decompressed on first use. Code that never
  asks for a remark doesn't carry the data.
- `operations_json()` gives each operation's scope (its first usage's).
- Texts have Unix line ends, as in PROJ's database.

### 0.2.0

- `operations_json()`: EPSG's coordinate operations (transformations,
  concatenated operations and the conversions they use), datums with their
  ensembles and anchor epochs, vertical CRSs and datums, and areas of use, in
  `data/operations.bin`.
  Operations note the ones EPSG's remarks say they emulate, and EPSG's
  supersessions are kept as published (PROJ's import skips three for NAD27
  to NAD83). `xeibe-reproject` uses them for datum transformations, grid
  files named as EPSG names them.

### 0.1.0

- First version: CRS facts (`get`, `CRS`), PROJJSON definitions (`projjson`)
  and EPSG's CRS aliases (`alias`).
