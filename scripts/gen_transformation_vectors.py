#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["lz4>=4", "pyproj==3.8.0"]
# ///
"""Generate datum-transformation test vectors for `crates/xeibe-reproject`
(`docs/reprojection.md`, levels 2 and 3), with PROJ as the oracle.

PROJ (pyproj 3.8.0 = PROJ 9.8.1) runs on a `proj.db` rebuilt from the same
EPSG release as `xeibe-crs` (`scripts/build_proj_oracle.py`), so the vectors
test our code, not the gap between EPSG releases. Its operations are EPSG's
plus PROJ's null operations between a datum ensemble and its members, which
xeibe-reproject has too (`target/proj-oracle-epsg`). It runs without
network, with ballpark transformations disallowed (`ONLY_BEST=NO`), and
either:

* without grids, discarding grid-based operations: level 2's world; or
* with `--grids DIR`, a directory of PROJ-data's grids (all of them, as on
  `cdn.proj.org`): level 3's world, the vectors then named `*-grids.jsonl`.

Two kinds of vectors:

* `operations`: one EPSG transformation forced, forward, for points in its
  area of use. Tests each method's math, independent of the selection.
* `selection`: the automatic choice between two CRSs. For each pair, PROJ's
  sorted list of operations, and for points in the area of interest the
  output and the name of the operation PROJ used for each. With
  `--vertical`, between CRSs with heights (`selection-vertical*.jsonl`):
  compound CRSs to geographic 3D ones and to each other. With `--options`,
  the same with pyproj's `area_of_interest` or `accuracy` (and both)
  on a sample of pairs (`selection-options.jsonl`, fields
  `area_of_interest` and `accuracy`); the points lie in the area of
  interest.

With `--epochs`, coordinates with an epoch each, PROJ's fourth value
(`epochs.jsonl`): every time-dependent Helmert transformation forced,
forwards and back, and the automatic choice between CRSs they join, each
point at one of a few epochs or at none. With `--epochs --grids DIR`, what
needs an epoch and a grid (`epochs-grids.jsonl`): New Zealand's deformation
model and the velocities from ETRF2014 at the coordinate's epoch to
NKG_ETRF14, forced and chosen, and transformations between two coordinate
epochs (`EPSG:8254@2010` to `EPSG:8254@2002`), which PROJ runs through a
point motion operation's velocity grid. The committed ones are for
`tests/data/reprojection/grids/cropped`, grids cut down to a window
(`scripts/gen_grid_fixtures.py`): their points lie in the windows. With
`--grids` on such a cropped set alone, the operations on its grids, forced,
with points in the windows (`operations-cropped.jsonl`).

PROJ can't run "Geographic3D to Depth" (methods 1116 and 1121); xeibe can.
For each, PROJ runs instead the "reversible alternative" EPSG publishes beside
it, the same hydroid model to a compound CRS of the same depth CRS (methods
1115 and 1122), and the record names that operation (`"oracle"`).

    scripts/build_proj_oracle.py                    # once per EPSG release
    scripts/gen_transformation_vectors.py           # committed subsets -> tests/data/reprojection/
    scripts/gen_transformation_vectors.py --grids tests/data/reprojection/grids
    scripts/gen_transformation_vectors.py --vertical [--grids tests/data/reprojection/grids]
    scripts/gen_transformation_vectors.py --options
    scripts/gen_transformation_vectors.py --epochs
    scripts/gen_transformation_vectors.py --epochs --grids tests/data/reprojection/grids/cropped
    scripts/gen_transformation_vectors.py --grids tests/data/reprojection/grids/cropped
    scripts/gen_transformation_vectors.py --all     # everything -> target/reprojection/
    scripts/gen_transformation_vectors.py --all --epochs --grids target/proj-grids
    scripts/gen_transformation_vectors.py --all --grids target/proj-grids [--vertical]
"""

from __future__ import annotations

import argparse
import json
import math
import multiprocessing
import random
import re
import struct
import sys
import warnings
from pathlib import Path

import pyproj
import lz4.block
from concurrent.futures import ProcessPoolExecutor
from concurrent.futures.process import BrokenProcessPool
from pyproj.transformer import TransformerGroup

ROOT = Path(__file__).resolve().parent.parent
ORACLE = ROOT / "target" / "proj-oracle-epsg"
OPERATIONS_BIN = ROOT / "crates/xeibe-crs/data/operations.bin"
COMMITTED = ROOT / "tests/data/reprojection"
ALL = ROOT / "target/reprojection"

# Methods PROJ can run without grids (its helmert and other transformations).
GRID_FREE_METHODS = {
    1031, 1032, 1033, 1034, 1035, 1037, 1038, 1039, 1053, 1054, 1055, 1056, 1057, 1058,
    1061, 1062, 1063, 1065, 1066, 1132, 1133, 1140, 9603, 9606, 9607, 9636,
    9601, 9618, 9619, 9621, 9624, 9656, 9660,
}  # fmt: skip
# Grid-based methods xeibe implements: NADCON, NTv1, NTv2, NADCON5 (2D,
# 3D), IGN's geocentric translations by grid, velocity grids over a fixed
# time span (NTv2_Vel geographic 3D offsets, Position Vector + NKG
# velocities), TIN interpolation (Cartesian, Geographic2D).
GRID_METHODS = {9613, 9614, 9615, 1074, 1075, 1087, 1114, 1142, 1143, 1138, 1145}
# Vertical methods: geoid models (PROJ's `isGeographic3DToGravityRelatedHeight`
# list, run from a grid, and Geographic3D to Depth), vertical offset grids,
# VERTCON, the vertical TIN and velocity grid; without grids, constant offsets
# and geoid heights.
GEOID_GRID_METHODS = {
    1025, 1030, 1045, 1047, 1048, 1050, 1059, 1060, 1072, 1073, 1081, 1082, 1099, 1106, 1117,
    1123, 1134, 9661, 9662, 9663, 9664, 9665, 1083, 1088, 1089, 1090, 1091, 1092, 1093, 1094,
    1095, 1096, 1097, 1098, 1100, 1103, 1105, 1109, 1110, 1115, 1118, 1122, 1124, 1127, 1128,
    1135, 9635, 1116, 1121,
}  # fmt: skip
# Geographic3D to Depth (txt, gtx), which PROJ can't run, and the method of
# the "reversible alternative" EPSG publishes beside each: the same hydroid
# model to the compound CRS (Geog3D to Geog2D+Depth). PROJ's pipeline for
# that twin is the oracle for the depth.
DEPTH_TWIN_METHODS = {1116: 1115, 1121: 1122}
VERTICAL_GRID_METHODS = GEOID_GRID_METHODS | {1112, 1126, 1071, 1080, 1084, 1085, 1129, 1101, 9658, 1137, 1113}
VERTICAL_FREE_METHODS = {9616, 1046, 1136, 1131}
PER_METHOD = 4
# Time-dependent Helmert methods: Position Vector and Coordinate Frame, in
# their geocentric, geog2D and geog3D domains.
TIME_DEPENDENT_METHODS = {1053, 1054, 1055, 1056, 1057, 1058}
# With --epochs: the epochs coordinates come with, in turn. None is a
# coordinate without one, which PROJ converts at the reference epoch.
EPOCHS = [None, 1997.0, 2010.0, 2020.0, 2024.5, 2030.25]
# With --epochs: pairs beyond the two ends of each operation, whose routes
# have other steps too: a projection, a geographic 2D CRS, a pivot.
EPOCH_PINNED_PAIRS = [
    (7912, 7843), (7843, 7912), (9000, 7844), (7844, 9000), (9000, 7853), (7853, 9000),
    (7912, 4937), (4937, 7912), (7789, 4936), (7911, 6319), (6319, 7911), (7912, 4979),
    (9989, 4937), (4937, 9989), (7912, 7911), (9989, 7912),
]  # fmt: skip

# With --epochs --grids: the deformation model method (New Zealand's), the
# epochs its coordinates come with (before the model's first earthquake,
# between its patches, after the last) and pairs beyond the operations' two
# ends.
DEFORMATION_MODEL_METHODS = {1079}
MODEL_EPOCHS = [None, 1998.5, 2005.3, 2011.3, 2014.0, 2016.95, 2020.0, 2030.25]
MODEL_PINNED_PAIRS = [(4917, 4958), (4958, 4917), (8995, 4167), (4167, 8995), (7907, 2193), (2193, 7907)]
# With --epochs --grids: velocities from the coordinate's epoch to a target
# epoch (ETRF2014 to NKG_ETRF14), which also need each coordinate's epoch,
# and pairs whose routes go through them: from ITRF2014 and ITRF2020 to
# Sweden's ETRS89 (the cropped grid's window), geocentric and geographic.
EPOCH_VELOCITY_METHODS = {1144}
EPOCH_VELOCITY_PINNED_PAIRS = [
    (7789, 10805), (10805, 7789), (7789, 4976), (4976, 7789), (7912, 4977), (4977, 7912),
    (9988, 4976), (8403, 4977), (7912, 4619),
]  # fmt: skip
# With --epochs --grids: CRS pairs with a coordinate epoch each, which PROJ
# joins through a point motion operation (EPSG's code, with its velocity
# grid in `MOTION_GRIDS`: the committed points lie in the grid's window,
# the others in the operation's area of use). Within one CRS (geographic
# 3D, 2D, geocentric), across the CRSs of one datum, and with a
# transformation before or after the motion. PROJ 9.8.1 crashes on some
# other pairs (a projected CRS, EPSG:8254@2010 to EPSG:4955@1997), so each
# runs in a process of its own; and it leaves the motion out where one
# registered operation joins the two CRSs, which isn't recorded.
MOTION_GRIDS = {9483: "ca_nrc_NAD83v70VG.tif", 8676: "ca_nrc_NAD83v6VG.tif", 10808: "eur_nkg_nkgrf17vel.tif"}
MOTION_PAIRS = [
    (8254, 8254, 9483), (8255, 8255, 9483), (8253, 8253, 9483), (8255, 8254, 9483), (8254, 8253, 9483),
    (7912, 8254, 9483), (8254, 7912, 9483), (9000, 8255, 9483), (8255, 9000, 9483), (8254, 8251, 9483),
    (8251, 8254, 8676), (8251, 8251, 8676), (8252, 8252, 8676), (8250, 8250, 8676),
    (8403, 8403, 10808), (8401, 8401, 10808), (9069, 9069, 10808), (7931, 8403, 10808), (8403, 7931, 10808),
]  # fmt: skip
MOTION_EPOCHS = [(2010.0, 2002.0), (1997.0, 2020.5)]

# Pairs always in the committed selection vectors: what xeibe's data meets.
PINNED_PAIRS = [
    (2180, 4326), (2180, 2176), (2180, 2177), (2180, 2178), (2180, 2179), (4258, 4326),
    (2176, 4326), (25832, 4326), (25833, 4326), (31466, 25832), (31467, 25832), (31468, 25833),
    (27700, 4326), (27700, 4258), (2154, 4326), (28992, 4326), (5514, 4326), (2056, 4326),
    (3006, 4326), (3301, 4326), (3059, 4326), (4230, 4326), (4230, 4258), (4314, 4258),
    (4267, 4269), (4269, 4326), (32633, 4258), (3035, 4326), (4936, 4978), (4937, 4979),
    (31700, 4326), (2100, 4326), (3763, 4326), (2193, 4326), (4283, 7844), (4807, 4326),
]  # fmt: skip


# With --vertical and no --all: compound CRSs always in the committed vectors.
PINNED_COMPOUNDS = {9705, 7409, 5555, 9286, 7415, 8360, 9389, 6871, 5972}

# With --vertical --grids and no --all: pairs through the committed vertical
# fixtures: a geoid model (La Désirade) and two offset grids (Denmark,
# interpolated in ETRS89; Wellington, in NZGD2000).
VERTICAL_GRID_PINNED_PAIRS = [
    (9536, 5488), (5488, 9536), (9536, 4979), ([5489, 5618], 5488), (5488, [5489, 5618]),
    (7416, 9422), (9422, 7416), (4098, 9422),
    (9528, [4167, 5770]), ([4167, 5770], 9528), ([2193, 5770], 9528),
]  # fmt: skip

# With --grids and no --all: pairs whose candidate grids are all in the
# committed fixtures (scripts/gen_grid_fixtures.py), both ways.
GRID_PINNED_PAIRS = [
    (4138, 4269), (4269, 4138), (4139, 4269), (4269, 4139), (4139, 4326), (4326, 4139),
    (4470, 10671), (10671, 4470),
]  # fmt: skip


def load_registry() -> dict:
    blob = OPERATIONS_BIN.read_bytes()
    assert blob[:4] == b"XOP1"
    raw_len = struct.unpack("<I", blob[4:8])[0]
    return json.loads(lz4.block.decompress(blob[8:], uncompressed_size=raw_len))


def clean(values) -> list[float] | None:
    values = list(values)
    return values if all(math.isfinite(v) for v in values) else None


def sample_area(seed: int, west: float, south: float, east: float, north: float) -> list[tuple[float, float]]:
    """A 3 x 3 grid and three random points, as (lon, lat) degrees."""
    if east < west:
        east += 360.0
    rng = random.Random(seed)
    pts = [
        (west + (east - west) * (j + 0.5) / 3, south + (north - south) * (i + 0.5) / 3)
        for i in range(3)
        for j in range(3)
    ]
    pts += [(rng.uniform(west, east), rng.uniform(south, north)) for _ in range(3)]
    return [((lon + 180.0) % 360.0 - 180.0, lat) for lon, lat in pts]


def points_in(crs: pyproj.CRS, lonlat: list[tuple[float, float]], seed: int) -> list[list[float]]:
    """Points in `crs` (authority order and units) near the given lon/lat."""
    to_crs = pyproj.Transformer.from_crs("EPSG:4326", crs, allow_ballpark=True)
    dim = len(crs.axis_info)
    rng = random.Random(seed)
    out = []
    for lon, lat in lonlat:
        if dim == 3:
            h = round(rng.uniform(0.0, 500.0), 3)
            p = to_crs.transform(lat, lon, h, errcheck=False)
        else:
            p = to_crs.transform(lat, lon, errcheck=False)
        p = clean(p)
        if p is not None:
            if dim == 3 and len(p) == 2:
                p.append(0.0)
            out.append(p)
    return out


# Engineering CRSs: the other end of an EPSG operation each one has, filled
# in by `engineering_pairs`; their points come from there.
ENGINEERING_PARTNERS: dict[int, int] = {}


def engineering_points(code: int, crs: pyproj.CRS, seed: int) -> list[list[float]]:
    """Points in an engineering CRS: PROJ's conversion of points around the
    CRS an EPSG operation joins it to, or, with none, a grid of local
    coordinates (any are valid on a datum no other CRS reaches)."""
    partner = ENGINEERING_PARTNERS.get(code)
    if partner is not None:
        other = pyproj.CRS.from_epsg(partner)
        to_eng = pyproj.Transformer.from_crs(other, crs, authority="EPSG", allow_ballpark=False)
        lonlat = sample_area(seed, *(crs_area(crs) or crs_area(other)))
        return [p for q in points_in(other, lonlat, seed) if (p := clean(to_eng.transform(*q, errcheck=False)))]
    rng = random.Random(seed)
    pts = [[1000.0 + 1500.0 * i + 0.37, 2000.0 + 1300.0 * j + 0.61] for i in range(3) for j in range(3)]
    return pts + [[round(rng.uniform(0.0, 9000.0), 3), round(rng.uniform(0.0, 9000.0), 3)] for _ in range(3)]


def depth_twin(op: dict, registry: dict) -> int | None:
    """The operation EPSG publishes as the reversible alternative of a
    Geographic3D to Depth one: from the same CRS, by the twin method, with
    the same hydroid model, to a compound CRS of the same depth CRS."""
    model = dict(map(tuple, op.get("params", []))).get(8666)
    for other in registry["operations"]:
        if (
            other["deprecated"]
            or other["method"] != DEPTH_TWIN_METHODS[op["method"]]
            or other["src"] != op["src"]
            or dict(map(tuple, other.get("params", []))).get(8666) != model
        ):
            continue
        parts = pyproj.CRS.from_epsg(other["dst"]).sub_crs_list
        if len(parts) == 2 and parts[1].to_epsg() == op["dst"]:
            return other["code"]
    return None


def operation_vectors(registry: dict, everything: bool, grids: Path | None, windows: dict | None = None) -> list[dict]:
    """Forced operations. With `windows` (a cropped set of grids), only the
    operations whose grids it has, with points in their windows."""
    by_method: dict[int, list[dict]] = {}
    first = "grid_transformation" if grids else "helmert_transformation"
    tables = (first, "other_transformation")
    methods = (GRID_METHODS | VERTICAL_GRID_METHODS) if grids else (GRID_FREE_METHODS | VERTICAL_FREE_METHODS)
    geodetic = {g[0]: g for g in registry["geodetic_crs"]}
    vertical = {v[0] for v in registry["vertical_crs"]}
    for op in registry["operations"]:
        if op["deprecated"] or op["table"] not in tables:
            continue
        if op["method"] not in methods or not op["src"] or not op["dst"]:
            continue
        by_method.setdefault(op["method"], []).append(op)
    chosen = []
    for ops in by_method.values():
        # With grids, every operation whose grids the directory has.
        chosen += ops if everything or grids else ops[:PER_METHOD]
    records = []
    for op in chosen:
        code = op["code"]
        ends = vertical_ends(op, geodetic, vertical)
        if ends is None:
            print(f"operation {code}: skipped (no horizontal CRS for its heights)", file=sys.stderr)
            continue
        src_x, dst_x, swap = ends
        oracle = None
        try:
            co = pyproj.crs.CoordinateOperation.from_epsg(code)
            proj_string = co.to_proj4()
            if proj_string is None and op["method"] in DEPTH_TWIN_METHODS:
                oracle = depth_twin(op, registry)
                if oracle is not None:
                    proj_string = pyproj.crs.CoordinateOperation.from_epsg(oracle).to_proj4()
            if proj_string is None:
                print(f"operation {code}: PROJ has no pipeline for it", file=sys.stderr)
                continue
            pipeline = pyproj.Transformer.from_pipeline(proj_string)
            src = crs_of(src_x)
            area = co.area_of_use
            if area is None:
                continue
            files = re.findall(r"\+(?:grids|file)=(\S+)", proj_string)
            if windows is not None:
                if not files or not all(f in windows for f in files):
                    continue
                lonlat = window_points(code, windows[files[0]], 12)
            else:
                lonlat = sample_area(code, area.west, area.south, area.east, area.north)
            pin = points_in(src, lonlat, code)
        except (pyproj.exceptions.CRSError, pyproj.exceptions.ProjError) as e:
            print(f"operation {code}: skipped ({e})", file=sys.stderr)
            continue
        # pyproj reports some grids by EPSG's name as unavailable although
        # the pipeline reads PROJ-data's file: look for the pipeline's files.
        if grids and not all((grids / g).exists() for g in files):
            print(f"operation {code}: skipped (grid missing)", file=sys.stderr)
            continue
        out = [run_pipeline(pipeline, p, swap) for p in pin]
        if op["method"] in GEOID_GRID_METHODS:
            # PROJ's pipeline for a geoid model leaves the height in metres;
            # its CRS-to-CRS pipelines then convert to the target's unit.
            factor = crs_of(dst_x).axis_info[-1].unit_conversion_factor
            out = [None if o is None else [*o[:2], o[2] / factor] for o in out]
        record = {"op": code, "method": op["method"], "src": src_x, "dst": dst_x, "in": pin, "out": out}
        if oracle is not None:
            # PROJ ran this operation's twin.
            record["oracle"] = oracle
        records.append(record)
    return records


def crs_of(x) -> pyproj.CRS:
    """An EPSG code, or `[horizontal, vertical]` for their compound CRS."""
    if isinstance(x, list):
        return pyproj.CRS.from_user_input(f"EPSG:{x[0]}+{x[1]}")
    return pyproj.CRS.from_epsg(x)


def seed_code(x) -> int:
    """A CRS's number for seeding its sample points."""
    return x[0] * 100003 + x[1] if isinstance(x, list) else x


def geographic_2d(code: int, geodetic: dict) -> int | None:
    """The geographic 2D CRS of a geographic 3D one's name and datum."""
    g = geodetic.get(code)
    if g is None or g[2] == "geographic 2D":
        return code
    twins = [c for c in geodetic.values() if c[2] == "geographic 2D" and c[1] == g[1] and c[3] == g[3]]
    twins.sort(key=lambda c: (c[4], c[0]))
    return twins[0][0] if twins else None


def vertical_ends(op: dict, geodetic: dict, vertical: set) -> tuple | None:
    """The CRSs xeibe runs a forced operation between, and whether PROJ's
    pipeline takes the first two values the other way round: an operation
    to or from a vertical CRS runs between compound CRSs, its vertical CRS
    with the operation's interpolation CRS (or the geographic CRS of its
    other end, for a geoid model)."""
    src, dst = op["src"], op["dst"]
    if src not in vertical and dst not in vertical:
        return src, dst, False
    params = {p[0]: p[1] for p in op.get("params", [])}
    if src in vertical and dst in vertical:
        interp = int(params.get(1048) or params.get(1037) or 4326)
        h = geographic_2d(interp, geodetic)
        if h is None:
            return None
        # PROJ's vertical steps read the position east first.
        swap = pyproj.CRS.from_epsg(h).axis_info[0].direction in ("north", "south")
        return [h, src], [h, dst], swap
    if dst in vertical:
        h = geographic_2d(src, geodetic)
        return (src, [h, dst], False) if h else None
    h = geographic_2d(dst, geodetic)
    return ([h, src], dst, False) if h else None


def run_pipeline(pipeline, p: list[float], swap: bool) -> list[float] | None:
    if swap:
        out = clean(pipeline.transform(p[1], p[0], *p[2:], errcheck=False))
        return None if out is None else [out[1], out[0], *out[2:]]
    return clean(pipeline.transform(*p, errcheck=False))


def crs_area(crs: pyproj.CRS):
    a = crs.area_of_use
    return None if a is None else (a.west, a.south, a.east, a.north)


def pseudo_area(a) -> float:
    w, s, e, n = a
    if w > e:
        e += 360.0
    return (e - w) * (math.sin(math.radians(n)) - math.sin(math.radians(s)))


def selection_record(src_code, dst_code, aoi=None, accuracy=None) -> dict | None:
    """The record for two CRSs: EPSG codes, or `[horizontal, vertical]`,
    with pyproj's `area_of_interest` (west, south, east, north) and
    `accuracy` when given."""
    try:
        src = crs_of(src_code)
        dst = crs_of(dst_code)
    except pyproj.exceptions.CRSError:
        return None
    # A compound CRS made up here has no area of its own: its parts'.
    parts = []
    for x, crs in ((src_code, src), (dst_code, dst)):
        parts += crs.sub_crs_list if isinstance(x, list) else [crs]
    areas = [a for a in map(crs_area, parts) if a]
    if not areas:
        return None
    interest = aoi or min(areas, key=pseudo_area)
    record: dict = {"src": src_code, "dst": dst_code}
    options: dict = {}
    if aoi is not None:
        record["area_of_interest"] = list(aoi)
        options["area_of_interest"] = pyproj.aoi.AreaOfInterest(*aoi)
    if accuracy is not None:
        record["accuracy"] = accuracy
        options["accuracy"] = accuracy
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        try:
            # Informational only: pyproj's TransformerGroup fails on a few pairs.
            group = TransformerGroup(src, dst, allow_ballpark=False, **options)
            record["operations"] = [t.description for t in group.transformers]
        except (pyproj.exceptions.ProjError, pyproj.exceptions.CRSError, IndexError):
            record["operations"] = None
        try:
            transformer = pyproj.Transformer.from_crs(src, dst, allow_ballpark=False, only_best=False, **options)
        except (pyproj.exceptions.ProjError, pyproj.exceptions.CRSError):
            record["points"] = []
            return record
        pts = []
        seed = seed_code(src_code) * 100003 + seed_code(dst_code)
        try:
            if src.is_engineering:
                inputs = engineering_points(src_code, src, seed)
            else:
                inputs = points_in(src, sample_area(seed, *interest), seed)
        except pyproj.exceptions.ProjError:
            return None
        for p in inputs:
            out = clean(transformer.transform(*p, errcheck=False))
            op = None
            if out is not None:
                try:
                    op = transformer.get_last_used_operation().description
                except pyproj.exceptions.ProjError:
                    # A transformer with a single operation reports none.
                    op = transformer.description
            point = {"in": p, "out": out, "op": op}
            if out is not None:
                try:
                    used = re.findall(r"\+grids=(\S+)", transformer.get_last_used_operation().definition)
                except pyproj.exceptions.ProjError:
                    used = []
                if used:
                    point["grids"] = used
            pts.append(point)
    record["points"] = pts
    return record


def with_epoch(transformer, p: list[float], epoch: float | None, **kwargs) -> list[float] | None:
    """`transform` of a point at `epoch`: PROJ's result without the epoch,
    which no step changes."""
    if epoch is None:
        return clean(transformer.transform(*p, errcheck=False, **kwargs))
    out = clean(transformer.transform(*p, tt=epoch, errcheck=False, **kwargs))
    return None if out is None else out[: len(p)]


def epoch_records(registry: dict, everything: bool) -> list[dict]:
    """Coordinates with epochs: each time-dependent Helmert transformation
    forced (`"kind": "operation"`: `out` is PROJ's pipeline forwards, `back`
    the pipeline backwards on `out`), then the automatic choice between
    CRSs (`"kind": "pair"`)."""
    by_method: dict[int, list[dict]] = {}
    for op in registry["operations"]:
        if op["deprecated"] or op["method"] not in TIME_DEPENDENT_METHODS or not op["src"] or not op["dst"]:
            continue
        by_method.setdefault(op["method"], []).append(op)
    chosen = [op for ops in by_method.values() for op in (ops if everything else ops[:PER_METHOD])]
    records = []
    pairs = list(EPOCH_PINNED_PAIRS)
    for op in chosen:
        code = op["code"]
        try:
            co = pyproj.crs.CoordinateOperation.from_epsg(code)
            pipeline = pyproj.Transformer.from_pipeline(co.to_proj4())
            src = pyproj.CRS.from_epsg(op["src"])
            area = co.area_of_use
            if area is None:
                continue
            pin = points_in(src, sample_area(code, area.west, area.south, area.east, area.north), code)
        except (pyproj.exceptions.CRSError, pyproj.exceptions.ProjError) as e:
            print(f"operation {code}: skipped ({e})", file=sys.stderr)
            continue
        points = []
        for i, p in enumerate(pin):
            epoch = EPOCHS[(i + code) % len(EPOCHS)]
            out = with_epoch(pipeline, p, epoch)
            back = None if out is None else with_epoch(pipeline, out, epoch, direction="INVERSE")
            points.append({"in": p, "t": epoch, "out": out, "back": back})
        records.append(
            {"kind": "operation", "op": code, "method": op["method"], "src": op["src"], "dst": op["dst"], "points": points}
        )
        for pair in ((op["src"], op["dst"]), (op["dst"], op["src"])):
            if pair not in pairs:
                pairs.append(pair)
    for src_code, dst_code in pairs:
        src, dst = pyproj.CRS.from_epsg(src_code), pyproj.CRS.from_epsg(dst_code)
        areas = [a for a in map(crs_area, (src, dst)) if a]
        if not areas:
            continue
        seed = src_code * 100003 + dst_code
        try:
            transformer = pyproj.Transformer.from_crs(src, dst, allow_ballpark=False, only_best=False)
            inputs = points_in(src, sample_area(seed, *min(areas, key=pseudo_area)), seed)
        except (pyproj.exceptions.ProjError, pyproj.exceptions.CRSError) as e:
            print(f"{src_code} to {dst_code}: skipped ({e})", file=sys.stderr)
            continue
        points = []
        for i, p in enumerate(inputs):
            epoch = EPOCHS[(i + seed) % len(EPOCHS)]
            out = with_epoch(transformer, p, epoch)
            name = None
            if out is not None:
                try:
                    name = transformer.get_last_used_operation().description
                except pyproj.exceptions.ProjError:
                    name = transformer.description
            points.append({"in": p, "t": epoch, "out": out, "op": name})
        records.append({"kind": "pair", "src": src_code, "dst": dst_code, "points": points})
    return records


def engineering_pairs(registry: dict) -> list[tuple[int, int]]:
    """Pairs with engineering CRSs: across each EPSG operation, both ways;
    each to the geographic CRS of the operation's other end and to WGS 84;
    and between the CRSs on one engineering datum."""
    codes = sorted(int(c) for c in pyproj.get_codes("EPSG", "ENGINEERING_CRS", allow_deprecated=False))
    engineering = set(codes)
    pairs = []
    for op in registry["operations"]:
        a, b = op["src"], op["dst"]
        if op["deprecated"] or not (a in engineering or b in engineering):
            continue
        eng, other = (a, b) if a in engineering else (b, a)
        ENGINEERING_PARTNERS.setdefault(eng, other)
        pairs += [(a, b), (b, a)]
        base = pyproj.CRS.from_epsg(other).geodetic_crs
        if base is not None and base.to_epsg():
            pairs += [(eng, base.to_epsg()), (base.to_epsg(), eng)]
    by_datum: dict[str, list[int]] = {}
    for code in codes:
        pairs.append((code, 4326))
        by_datum.setdefault(pyproj.CRS.from_epsg(code).datum.name, []).append(code)
    for members in by_datum.values():
        pairs += [(x, y) for x in members for y in members if x != y]
    return pairs


def selection_pairs(registry: dict, everything: bool, grids: bool) -> list[tuple[int, int]]:
    if grids and not everything:
        return list(GRID_PINNED_PAIRS)
    pairs = list(PINNED_PAIRS)
    if not grids:
        # Engineering CRSs: few, all in, without grids (none of theirs uses one).
        pairs += [p for p in engineering_pairs(registry) if p not in pairs]
    if everything:
        seen = set(pairs)
        # Level 2 is about geodetic CRSs: pairs of them.
        geodetic = {g[0] for g in registry["geodetic_crs"]}
        for op in registry["operations"]:
            if op["deprecated"] or op["table"] == "conversion" or not op["src"] or not op["dst"]:
                continue
            if op["src"] not in geodetic or op["dst"] not in geodetic or op["src"] == op["dst"]:
                continue
            pair = (op["src"], op["dst"])
            if pair not in seen:
                seen.add(pair)
                pairs.append(pair)
        # Pairs no single operation joins, so the search has to pivot: every
        # live geographic 2D CRS to WGS 84 and ETRS89, and every tenth live
        # projected CRS to WGS 84. Then every CRS with several areas of use
        # (xeibe takes the area covering them, PROJ the first) to both.
        extra = []
        for g in registry["geodetic_crs"]:
            code, _, kind, _, deprecated = g
            if kind == "geographic 2D" and not deprecated:
                extra += [(code, 4326), (code, 4258)]
        projected = sorted(
            r for r in (int(c) for c in pyproj.get_codes("EPSG", "PROJECTED_CRS", allow_deprecated=False))
        )
        extra += [(code, 4326) for code in projected[::10]]
        for code, areas in registry["crs_extent"]:
            if len(areas) > 1 and code in set(projected) | {g[0] for g in registry["geodetic_crs"]}:
                extra += [(code, 4326), (code, 4258)]
        for pair in extra:
            if pair[0] != pair[1] and pair not in seen:
                seen.add(pair)
                pairs.append(pair)
    return pairs


def option_records(registry: dict, everything: bool) -> list[dict]:
    """Selection with options: for every other selection pair (all of them
    with --all), an area of interest inside the pair's interest, a small
    one, an accuracy that keeps some candidates out, and both."""
    pairs = selection_pairs(registry, everything, False)
    pairs = [p for p in pairs if not isinstance(p[0], list)][:: (1 if everything else 2)]
    records = []
    for i, (a, b) in enumerate(pairs):
        try:
            src, dst = crs_of(a), crs_of(b)
        except pyproj.exceptions.CRSError:
            continue
        areas = [x for x in (crs_area(src), crs_area(dst)) if x]
        if len(areas) < 2:
            continue
        w, s = max(areas[0][0], areas[1][0]), max(areas[0][1], areas[1][1])
        e, n = min(areas[0][2], areas[1][2]), min(areas[0][3], areas[1][3])
        if w >= e or s >= n:
            continue
        rng = random.Random(seed_code(a) * 7919 + seed_code(b))
        x0, x1 = sorted(rng.uniform(w, e) for _ in range(2))
        y0, y1 = sorted(rng.uniform(s, n) for _ in range(2))
        x, y = rng.uniform(w, e), rng.uniform(s, n)
        small = (x, y, min(x + 0.1, e), min(y + 0.1, n))
        accuracy = rng.choice([0.5, 1.0, 2.0, 5.0, 20.0])
        for aoi, acc in (((x0, y0, x1, y1), None), (small, None), (None, accuracy), ((x0, y0, x1, y1), accuracy)):
            record = selection_record(a, b, aoi, acc)
            if record is not None and (everything or record["points"]):
                records.append(record)
        if not everything and len(records) >= 400:
            break
    return records


def vertical_pairs(registry: dict, everything: bool) -> list[tuple[int, int]]:
    """Pairs with heights: compound CRSs to geographic 3D CRSs (through a
    geoid model, or nothing without one), back, to other compound CRSs
    across EPSG's vertical operations, and to geographic 2D CRSs (the
    height dropped)."""
    geodetic = {g[0]: g for g in registry["geodetic_crs"]}
    vertical = {v[0] for v in registry["vertical_crs"]}
    compounds = []
    for code in sorted(int(c) for c in pyproj.get_codes("EPSG", "COMPOUND_CRS", allow_deprecated=False)):
        crs = pyproj.CRS.from_epsg(code)
        parts = [c.to_epsg() for c in crs.sub_crs_list]
        if len(parts) == 2 and None not in parts:
            compounds.append((code, parts[0], parts[1]))
    if not everything:
        compounds = [c for c in compounds if c[0] in PINNED_COMPOUNDS]

    def base_geographic(h: int) -> int | None:
        if h in geodetic:
            return h
        try:
            base = pyproj.CRS.from_epsg(h).geodetic_crs
        except pyproj.exceptions.CRSError:
            return None
        return base.to_epsg() if base else None

    def twin_3d(g: int) -> int | None:
        row = geodetic.get(g)
        if row is None:
            return None
        twins = [c for c in geodetic.values() if c[2] == "geographic 3D" and c[1] == row[1] and c[3] == row[3]]
        twins.sort(key=lambda c: (c[4], c[0]))
        return twins[0][0] if twins else None

    pairs = []
    for i, (code, h, v) in enumerate(compounds):
        g = base_geographic(h)
        g3 = twin_3d(g) if g else None
        if g3:
            pairs += [(code, g3), (g3, code)]
        pairs.append((code, 4979))
        if g and i % 5 == 0:
            pairs.append((code, g))
    by_vertical: dict[int, list[int]] = {}
    for code, h, v in compounds:
        by_vertical.setdefault(v, []).append(code)
    for op in registry["operations"]:
        a, b = op["src"], op["dst"]
        if op["deprecated"] or a not in vertical or b not in vertical:
            continue
        for x, y in ((a, b), (b, a)):
            if by_vertical.get(x) and by_vertical.get(y):
                pairs.append((by_vertical[x][0], by_vertical[y][0]))
    seen = set()
    return [p for p in pairs if p[0] != p[1] and not (p in seen or seen.add(p))]


def window_points(seed: int, window, count: int) -> list[tuple[float, float]]:
    """Random (lon, lat) degrees in a window, clear of its edges."""
    w, s, e, n = window
    dx, dy = (e - w) * 0.03, (n - s) * 0.03
    rng = random.Random(seed)
    return [(rng.uniform(w + dx, e - dx), rng.uniform(s + dy, n - dy)) for _ in range(count)]


def model_records(registry: dict, everything: bool, grids: Path, windows: dict | None) -> list[dict]:
    """Deformation models, and velocities to a target epoch: what needs
    each coordinate's epoch and a grid. Each operation forced (`"kind":
    "operation"`, as `epoch_records`'), then the automatic choice between
    the CRSs it joins and a few others (`"kind": "pair"`). With `windows`
    (a cropped set of grids), the points lie in the grid's window."""
    records = []
    pairs = []
    for op in registry["operations"]:
        if op["deprecated"] or op["method"] not in DEFORMATION_MODEL_METHODS | EPOCH_VELOCITY_METHODS:
            continue
        code = op["code"]
        try:
            co = pyproj.crs.CoordinateOperation.from_epsg(code)
            proj_string = co.to_proj4()
            if proj_string is None:
                continue
            files = re.findall(r"\+(?:model|grids)=(\S+)", proj_string)
            if not files or not all((grids / f).exists() for f in files):
                print(f"operation {code}: skipped (model missing)", file=sys.stderr)
                continue
            pipeline = pyproj.Transformer.from_pipeline(proj_string)
            src = pyproj.CRS.from_epsg(op["src"])
            area = co.area_of_use
            if windows is not None:
                lonlat = window_points(code, windows[files[0]], 24)
            else:
                lonlat = sample_area(code, area.west, area.south, area.east, area.north)
                lonlat += window_points(code, (area.west, area.south, area.east % 360.0, area.north), 36)
            pin = points_in(src, lonlat, code)
        except (pyproj.exceptions.CRSError, pyproj.exceptions.ProjError) as e:
            print(f"operation {code}: skipped ({e})", file=sys.stderr)
            continue
        points = []
        for i, p in enumerate(pin):
            epoch = MODEL_EPOCHS[i % len(MODEL_EPOCHS)]
            out = with_epoch(pipeline, p, epoch)
            back = None if out is None else with_epoch(pipeline, out, epoch, direction="INVERSE")
            points.append({"in": p, "t": epoch, "out": out, "back": back})
        records.append(
            {"kind": "operation", "op": code, "method": op["method"], "src": op["src"], "dst": op["dst"], "points": points}
        )
        window = windows[files[0]] if windows is not None else None
        pinned = MODEL_PINNED_PAIRS if op["method"] in DEFORMATION_MODEL_METHODS else EPOCH_VELOCITY_PINNED_PAIRS
        for pair in [(op["src"], op["dst"]), (op["dst"], op["src"]), *pinned]:
            if pair not in [p[:2] for p in pairs]:
                pairs.append((*pair, window))
    for src_code, dst_code, window in pairs:
        src, dst = pyproj.CRS.from_epsg(src_code), pyproj.CRS.from_epsg(dst_code)
        seed = src_code * 100003 + dst_code
        try:
            transformer = pyproj.Transformer.from_crs(src, dst, allow_ballpark=False, only_best=False)
            if window is not None:
                lonlat = window_points(seed, window, 16)
            else:
                lonlat = sample_area(seed, *min(filter(None, map(crs_area, (src, dst))), key=pseudo_area))
            inputs = points_in(src, lonlat, seed)
        except (pyproj.exceptions.ProjError, pyproj.exceptions.CRSError) as e:
            print(f"{src_code} to {dst_code}: skipped ({e})", file=sys.stderr)
            continue
        points = []
        for i, p in enumerate(inputs):
            epoch = MODEL_EPOCHS[(i + seed) % len(MODEL_EPOCHS)]
            out = with_epoch(transformer, p, epoch)
            name = None
            if out is not None:
                try:
                    name = transformer.get_last_used_operation().description
                except pyproj.exceptions.ProjError:
                    name = transformer.description
            points.append({"in": p, "t": epoch, "out": out, "op": name})
        records.append({"kind": "pair", "src": src_code, "dst": dst_code, "points": points})
    return records


def motion_points(grids: str, src: int, dst: int, source_epoch: float, target_epoch: float, inputs: list) -> list[dict]:
    """PROJ between `EPSG:src@source_epoch` and `EPSG:dst@target_epoch`.
    Runs in a process of its own (`isolated`)."""
    from pyproj.transformer import Transformer, TransformerFromCRS

    configure(Path(grids))
    # pyproj's CRS class drops the epoch of "EPSG:code@epoch": hand PROJ the strings.
    transformer = Transformer(
        TransformerFromCRS(
            f"EPSG:{src}@{source_epoch}".encode(),
            f"EPSG:{dst}@{target_epoch}".encode(),
            always_xy=False,
            area_of_interest=None,
            authority=None,
            accuracy=None,
            allow_ballpark=False,
            force_over=False,
            only_best=False,
        )
    )
    points = []
    for p in inputs:
        out = clean(transformer.transform(*p, errcheck=False))
        name = None
        if out is not None:
            try:
                name = transformer.get_last_used_operation().description
            except pyproj.exceptions.ProjError:
                name = transformer.description
        points.append({"in": p, "out": out, "op": name})
    return points


def isolated(function, *args):
    """`function(*args)` in a process of its own, None if it crashes."""
    with ProcessPoolExecutor(1, mp_context=multiprocessing.get_context("spawn")) as pool:
        try:
            return pool.submit(function, *args).result()
        except BrokenProcessPool:
            return None


def motion_records(registry: dict, everything: bool, grids: Path, windows: dict | None) -> list[dict]:
    """Between two coordinate epochs (`"kind": "motion"`, with the CRSs'
    epochs in `from` and `to`), where PROJ puts a point motion operation in
    the route."""
    records = []
    operations = {op["code"]: op for op in registry["operations"]}
    extents = {e[0]: e for e in registry["extents"]}
    for src_code, dst_code, motion in MOTION_PAIRS:
        grid = MOTION_GRIDS[motion]
        if not (grids / grid).exists():
            print(f"{src_code} to {dst_code}: skipped ({grid} missing)", file=sys.stderr)
            continue
        src = pyproj.CRS.from_epsg(src_code)
        seed = src_code * 100003 + dst_code
        if windows is not None:
            lonlat = window_points(seed, windows[grid], 6)
        else:
            # The operation's area of use: south, west, north, east.
            _, _, south, west, north, east = extents[operations[motion]["extents"][0]]
            lonlat = sample_area(seed, west, south, east, north)
        # PROJ gives up on a whole search when one candidate fails to build
        # (EPSG 13.113's "NAD27 to ITRF2014 (2)" chains NAD83(HARN) 2D into
        # 3D, which PROJ 9.8.1 rejects), even for points from EPSG:4326.
        try:
            inputs = points_in(src, lonlat, seed)
        except (pyproj.exceptions.ProjError, pyproj.exceptions.CRSError) as e:
            print(f"{src_code} to {dst_code}: skipped ({e})", file=sys.stderr)
            continue
        for source_epoch, target_epoch in MOTION_EPOCHS:
            context = f"EPSG:{src_code}@{source_epoch} to EPSG:{dst_code}@{target_epoch}"
            try:
                points = isolated(motion_points, str(grids), src_code, dst_code, source_epoch, target_epoch, inputs)
            except (pyproj.exceptions.ProjError, pyproj.exceptions.CRSError) as e:
                print(f"{context}: skipped ({e})", file=sys.stderr)
                continue
            if points is None:
                print(f"{context}: skipped (PROJ crashed)", file=sys.stderr)
                continue
            names = {p["op"] for p in points if p["op"]}
            if not names or not all(" from epoch " in name for name in names):
                print(f"{context}: skipped (PROJ leaves the motion out: {sorted(names)})", file=sys.stderr)
                continue
            if not everything:
                points = [p for p in points if p["out"] is not None]
            records.append(
                {"kind": "motion", "src": src_code, "dst": dst_code, "from": source_epoch, "to": target_epoch, "points": points}
            )
    return records


def configure(grids: Path | None) -> None:
    """PROJ on the oracle database, with the grids of `grids` only."""
    pyproj.datadir.set_data_dir(str(ORACLE))
    if grids:
        pyproj.datadir.append_data_dir(str(grids.resolve()))
    pyproj.network.set_network_enabled(False)


def write(path: Path, records: list[dict]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w") as f:
        header = {
            "generator": "scripts/gen_transformation_vectors.py",
            "pyproj": pyproj.__version__,
            "proj": pyproj.proj_version_str,
            "epsg": pyproj.database.get_database_metadata("EPSG.VERSION"),
        }
        f.write(json.dumps(header) + "\n")
        for r in records:
            f.write(json.dumps(r, separators=(",", ":")) + "\n")
    print(f"{len(records)} records, {path.stat().st_size / 1024:.0f} KiB -> {path.relative_to(ROOT)}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--all", action="store_true", help="every operation and pair, into target/")
    parser.add_argument("--only", choices=("operations", "selection"), help="one kind of vectors")
    parser.add_argument("--grids", type=Path, help="directory of PROJ-data grids: level 3 vectors")
    parser.add_argument("--vertical", action="store_true", help="selection between CRSs with heights")
    parser.add_argument("--options", action="store_true", help="selection with area_of_interest and accuracy")
    parser.add_argument("--epochs", action="store_true", help="coordinates with epochs, through time-dependent operations")
    args = parser.parse_args()
    if not (ORACLE / "proj.db").exists():
        sys.exit("target/proj-oracle-epsg/proj.db is missing; run scripts/build_proj_oracle.py")
    configure(args.grids)
    registry = load_registry()
    want = registry["epsg_version"]
    have = pyproj.database.get_database_metadata("EPSG.VERSION")
    if have != f"v{want}":
        sys.exit(f"the oracle has EPSG {have}, xeibe-crs {want}: rerun scripts/build_proj_oracle.py")
    out = ALL if args.all else COMMITTED
    if args.options:
        write(out / "selection-options.jsonl", option_records(registry, args.all))
        return 0
    if args.epochs and args.grids:
        # A cropped set of grids says where its grids are valid.
        windows = args.grids / "windows.json"
        windows = json.loads(windows.read_text()) if windows.exists() else None
        records = model_records(registry, args.all, args.grids, windows)
        records += motion_records(registry, args.all, args.grids, windows)
        write(out / "epochs-grids.jsonl", records)
        return 0
    if args.epochs:
        write(out / "epochs.jsonl", epoch_records(registry, args.all))
        return 0
    suffix = "-grids" if args.grids else ""
    windows = args.grids / "windows.json" if args.grids else None
    if windows is not None and windows.exists():
        # A cropped set of grids: the operations on them, in their windows.
        records = operation_vectors(registry, args.all, args.grids, json.loads(windows.read_text()))
        write(out / "operations-cropped.jsonl", records)
        return 0
    if args.vertical:
        pairs = VERTICAL_GRID_PINNED_PAIRS if args.grids and not args.all else vertical_pairs(registry, args.all)
        records = [r for pair in pairs if (r := selection_record(*pair))]
        if not args.all:
            # Committed: only pairs with points to check.
            records = [r for r in records if r["points"]]
        write(out / f"selection-vertical{suffix}.jsonl", records)
        return 0
    if args.only in (None, "operations"):
        write(out / f"operations{suffix}.jsonl", operation_vectors(registry, args.all, args.grids))
    if args.only in (None, "selection"):
        pairs = selection_pairs(registry, args.all, bool(args.grids))
        records = [r for pair in pairs if (r := selection_record(*pair))]
        write(out / f"selection{suffix}.jsonl", records)
    return 0


if __name__ == "__main__":
    sys.exit(main())
