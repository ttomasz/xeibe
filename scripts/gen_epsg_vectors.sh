#!/usr/bin/env bash
# Regenerate every committed test vector set that PROJ writes from EPSG's data
# (tests/data/crs-objects, crs-wkt, proj-string and reprojection/*.jsonl),
# for the EPSG release xeibe-crs is at. Run it after gen_crs_tables.py; the
# EPSG workflow (.github/workflows/epsg.yml) does, so that the tests compare
# the new tables with PROJ's reading of the same release, not an older one.
#
#     scripts/gen_epsg_vectors.sh SQL_ZIP WKT_ZIP
#
# SQL_ZIP and WKT_ZIP are EPSG's PostgreSQL and WKT archives of that release,
# the two gen_crs_tables.py read. This rebuilds the PROJ oracle from the first
# (scripts/build_proj_oracle.py, ~1 min), fetches Esri's CSVs if missing, and
# runs each generator. A missing input is an error here, where the generators
# would leave the committed file as it was.
#
# Not regenerated, because EPSG's data doesn't reach them: geodesic/ and the
# grid fixtures in reprojection/grids/ (gen_geodesic_vectors.py,
# gen_grid_fixtures.py).
set -euo pipefail

if [ $# -ne 2 ]; then
  sed -n '2,/^set /p' "$0" | sed '$d; s/^# \{0,1\}//' >&2
  exit 2
fi
sql=$(realpath "$1")
wkt=$(realpath "$2")
cd "$(dirname "$0")/.."

step() {
  local start=$SECONDS
  echo "::group::$*"
  "$@"
  echo "::endgroup::"
  echo "$* ($((SECONDS - start)) s)"
}

step scripts/build_proj_oracle.py --sql "$sql"
step scripts/gen_esri_tables.py --fetch-only

step scripts/gen_object_vectors.py
step scripts/gen_wkt_vectors.py --wkt "$wkt"
step scripts/gen_proj_string_vectors.py

# Level 1: PROJ on xeibe-crs's own PROJJSON. Doesn't need the oracle, but
# the PROJJSON is the new release's.
step scripts/gen_reprojection_vectors.py

# Levels 2 and 3, one output file per invocation (tests/data/README.md).
grids=tests/data/reprojection/grids
step scripts/gen_transformation_vectors.py
step scripts/gen_transformation_vectors.py --grids "$grids"
step scripts/gen_transformation_vectors.py --vertical
step scripts/gen_transformation_vectors.py --vertical --grids "$grids"
step scripts/gen_transformation_vectors.py --options
step scripts/gen_transformation_vectors.py --epochs
step scripts/gen_transformation_vectors.py --epochs --grids "$grids/cropped"
step scripts/gen_transformation_vectors.py --grids "$grids/cropped"

# Every file must now say it is of this release (gen_reprojection_vectors.py
# writes no version: its input is the table itself).
version=$(sed -n 's/^version = "[^"+]*+epsg-\([0-9.]*\)"/\1/p' crates/xeibe-crs/Cargo.toml)
stale=$(grep -L "\"epsg\": \"v$version\"" \
  tests/data/crs-objects/*.jsonl tests/data/crs-wkt/*.jsonl tests/data/proj-string/*.jsonl \
  $(ls tests/data/reprojection/*.jsonl | grep -v '/vectors\.jsonl$') || true)
if [ -n "$stale" ]; then
  echo "not regenerated for EPSG v$version:" >&2
  printf '  %s\n' $stale >&2
  exit 1
fi
echo "every EPSG-dependent vector set is at EPSG v$version"
