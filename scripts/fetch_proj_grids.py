#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Copy PROJ-data's grids into `target/proj-grids/` for level 3's oracle.

The `scripts/gdal` image (`ubuntu-full`) bundles all of PROJ-data, the grids
`cdn.proj.org` serves, in `/usr/local/gdal-internal/share/proj`. With them in
one directory, PROJ (pyproj, `scripts/gen_transformation_vectors.py --grids`)
counts every published grid as available, as it does with network access,
and the `--ignored` tests of `crates/xeibe-reproject` read them the same way.

The image's PROJ-data can be older than the grids the catalog
(`crates/xeibe-reproject/src/grid/catalog.rs`) names; the ones it lacks come
from `cdn.proj.org`.

    scripts/fetch_proj_grids.py            # about 850 MB, a few seconds

Files already there are kept.
"""

from __future__ import annotations

import re
import subprocess
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "target" / "proj-grids"
SOURCE = "/usr/local/gdal-internal/share/proj"
CATALOG = ROOT / "crates" / "xeibe-reproject" / "src" / "grid" / "catalog.rs"
CDN = "https://cdn.proj.org/"


def catalog_files() -> set[str]:
    """The GeoTIFF grids and TINs the catalog says the CDN serves."""
    entries = re.findall(r'file: "([^"]+)",\s*inverse: \w+,\s*cdn: true', CATALOG.read_text())
    return {f for f in entries if f.endswith((".tif", ".json"))}


def download(name: str) -> str:
    partial = OUT / f"{name}.part"
    with urllib.request.urlopen(CDN + name) as response:
        partial.write_bytes(response.read())
    partial.rename(OUT / name)
    return name


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    # The container mounts the project read-write at the same path.
    command = f"cp --update=none {SOURCE}/*.tif {SOURCE}/*.json {OUT}/"
    result = subprocess.run([str(ROOT / "scripts" / "gdal"), "sh", "-c", command], check=False)
    if result.returncode != 0:
        return result.returncode
    missing = sorted(f for f in catalog_files() if not (OUT / f).exists())
    with ThreadPoolExecutor(4) as pool:
        for name in pool.map(download, missing):
            print(f"{name} from {CDN}")
    files = sorted(OUT.iterdir())
    size = sum(f.stat().st_size for f in files)
    print(f"{len(files)} files, {size / 1e6:.0f} MB in {OUT.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
