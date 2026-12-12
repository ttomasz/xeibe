#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Inventory and download GUGiK's 3D models (CityGML 2.0): buildings LoD1/LoD2, trees.

    scripts/corpus/fetch_gugik_3d.py inventory [--workers 4]
    scripts/corpus/fetch_gugik_3d.py download
    scripts/corpus/fetch_gugik_3d.py status

GUGiK's product pages (geoportal.gov.pl/pl/dane/inne-dane/modele-3d-budynkow/,
.../modele-3d-drzew/) only link the interactive "Pobierz dane" map. Its popup
is a WMS GetFeatureInfo answer (ModeleBudynkow3D, ModeleDrzew3D) whose links
follow fixed patterns per powiat TERYT code; they are plain files on
opendata.geoportal.gov.pl (no login, no range requests needed). The same
answer states the licence: CC BY 4.0.

inventory: HEADs every building product for every powiat (codes and boxes
           from example_data/reference/axis_reference.gpkg, built by
           scripts/corpus/reference_data.py; about 1,900 requests). A missing
           tree file gets no answer at all, so trees are first looked up with
           GetFeatureInfo at the centre of each powiat's box, and only listed
           files are HEADed. Writes example_data/_inventory/gugik_3d.jsonl
           (teryt, product, url, bytes, last_modified, status). The server
           ignores Range: a file can only be fetched whole (tree files are
           1-3 GB per powiat).
download:  downloads SELECTION into
           example_data/downloads/geoportal.gov.pl/opendata.geoportal.gov.pl/
           and appends each to example_data/downloads/log.jsonl (the log
           scripts/corpus/build_samples.py reads provenance from). Existing
           files are skipped.
"""
import argparse
import hashlib
import json
import re
import sqlite3
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

PROJECT = Path(__file__).resolve().parents[2]
REFERENCE = PROJECT / "example_data" / "reference" / "axis_reference.gpkg"
INVENTORY = PROJECT / "example_data" / "_inventory" / "gugik_3d.jsonl"
DL = PROJECT / "example_data" / "downloads" / "geoportal.gov.pl" / "opendata.geoportal.gov.pl"
LOG = PROJECT / "example_data" / "downloads" / "log.jsonl"
UA = {"User-Agent": "xeibe-corpus (test data collection)"}
BASE = "https://opendata.geoportal.gov.pl/InneDane"
TREES_WMS = "https://mapy.geoportal.gov.pl/wss/service/PZGIK/FOTO/WMS/ModeleDrzew3D"
TREES_LAYER = "Modele_3D_drzew_LoD1_2023"
LICENCE = "CC BY 4.0 (stated in the WMS GetFeatureInfo answer of ModeleBudynkow3D / ModeleDrzew3D)"
DATASET_PAGE = {
    "buildings": "https://www.geoportal.gov.pl/pl/dane/inne-dane/modele-3d-budynkow/",
    "trees": "https://www.geoportal.gov.pl/pl/dane/inne-dane/modele-3d-drzew/",
}

# product → (kind, URL for a powiat TERYT code). `{woj}` is the code's first two digits.
PRODUCTS = {
    "lod2-2017": ("buildings", BASE + "/Budynki3D/LOD2/{teryt}_gml.zip"),
    "lod1-2019": ("buildings", BASE + "/Budynki3D/LOD1/2019/{woj}/{teryt}_gml.zip"),
    "lod1-2021": ("buildings", BASE + "/Budynki3D/LOD1/2021/{woj}/{teryt}.zip"),
    "lod1-2022": ("buildings", BASE + "/Budynki3D/LOD1/2022/{woj}/{teryt}.zip"),
    "lod1-2024": ("buildings", BASE + "/Budynki3D/LOD1/2024/{woj}/{teryt}.zip"),
    "trees-2023": ("trees", BASE + "/Drzewa3D/LOD1/2023/{woj}/{teryt}.zip"),
}

# What `download` fetches: (product, TERYT, why). Small files, chosen from the
# inventory of 2026-11-08 for variety (see SOURCES.md). LoD2 was produced
# region by region (CAPAP), so its encoding may differ between voivodeships:
# one powiat each, the smallest, except Opole (1661), examined first.
# Trees: one file, the smallest found (tree files are 279 MB to tens of GB per
# powiat), in a powiat whose LoD2 buildings are also selected.
SELECTION: list[tuple[str, str, str]] = [
    ("lod2-2017", "0417", "LoD2, kujawsko-pomorskie: smallest powiat (wąbrzeski)"),
    ("lod2-2017", "0664", "LoD2, lubelskie: smallest powiat (Zamość)"),
    ("lod2-2017", "1262", "LoD2, małopolskie: smallest powiat (Nowy Sącz)"),
    ("lod2-2017", "1461", "LoD2, mazowieckie: smallest powiat (Ostrołęka)"),
    ("lod2-2017", "1661", "LoD2, opolskie: Opole, the first GUGiK LoD2 file examined"),
    ("lod2-2017", "1801", "LoD2, podkarpackie: smallest powiat (bieszczadzki)"),
    ("lod2-2017", "2062", "LoD2, podlaskie: smallest powiat (Łomża)"),
    ("lod2-2017", "2476", "LoD2, śląskie: smallest powiat (Świętochłowice), also its LoD1 editions"),
    ("lod2-2017", "2603", "LoD2, świętokrzyskie: smallest powiat (kazimierski)"),
    ("lod2-2017", "2818", "LoD2, warmińsko-mazurskie: smallest powiat (gołdapski)"),
    ("lod1-2019", "2476", "LoD1 2019 edition of the smallest powiat (Świętochłowice)"),
    ("lod1-2021", "2476", "LoD1 2021 edition of the smallest powiat (Świętochłowice)"),
    ("lod1-2022", "2476", "LoD1 2022 edition of the smallest powiat (Świętochłowice)"),
    ("lod1-2024", "2476", "LoD1 2024 edition of the smallest powiat (Świętochłowice)"),
    ("lod1-2024", "3064", "LoD1 2024 of Poznań, the area of the GEOPOZ Model 3D export"),
    ("trees-2023", "0664", "Trees LoD1 2023: the smallest tree file found (Zamość, 279 MB), with its LoD2 above"),
]


def url_for(product: str, teryt: str) -> str:
    return PRODUCTS[product][1].format(teryt=teryt, woj=teryt[:2])


def powiats() -> list[tuple[str, str, tuple[float, float]]]:
    """(TERYT, name, (lon, lat) of the centre of its bounding box)."""
    if not REFERENCE.exists():
        sys.exit(f"{REFERENCE} is missing: run scripts/corpus/reference_data.py first")
    db = sqlite3.connect(f"file:{REFERENCE}?mode=ro", uri=True)
    rows = db.execute(
        "select p.code, p.name, r.minx, r.maxx, r.miny, r.maxy from pl_powiaty p "
        "join rtree_pl_powiaty_geom r on r.id = p.fid order by p.code"
    ).fetchall()
    return [(code, name, ((x0 + x1) / 2, (y0 + y1) / 2)) for code, name, x0, x1, y0, y1 in rows]


def head(url: str, timeout: float) -> dict:
    """One HEAD request. A file that is missing gives 404 for buildings, but no
    answer at all for trees, hence the short timeout and no retries."""
    request = urllib.request.Request(url, method="HEAD", headers=UA)
    for attempt in range(4):
        try:
            with urllib.request.urlopen(request, timeout=timeout) as response:
                return {
                    "status": response.status,
                    "bytes": int(response.headers.get("Content-Length") or 0) or None,
                    "last_modified": response.headers.get("Last-Modified"),
                }
        except urllib.error.HTTPError as error:
            if error.code < 500 or attempt == 3:
                return {"status": error.code, "bytes": None, "last_modified": None}
        except TimeoutError as error:
            return {"status": f"no answer ({error})", "bytes": None, "last_modified": None}
        except OSError as error:  # connection reset or refused (URLError is one too)
            if attempt == 3:
                return {"status": f"failed ({error})", "bytes": None, "last_modified": None}
        time.sleep(5 * (attempt + 1))
    raise AssertionError("unreachable")


def tree_links(lon: float, lat: float) -> list[str]:
    """The tree files GetFeatureInfo lists at a point (the "Pobierz dane" popup)."""
    d = 0.005
    query = urllib.parse.urlencode({
        "SERVICE": "WMS", "VERSION": "1.3.0", "REQUEST": "GetFeatureInfo",
        "LAYERS": TREES_LAYER, "QUERY_LAYERS": TREES_LAYER, "STYLES": "",
        "CRS": "EPSG:4326", "BBOX": f"{lat - d},{lon - d},{lat + d},{lon + d}",  # 1.3.0: lat, lon
        "WIDTH": 11, "HEIGHT": 11, "I": 5, "J": 5,
        "INFO_FORMAT": "text/html", "FEATURE_COUNT": 5,
    })
    request = urllib.request.Request(f"{TREES_WMS}?{query}", headers=UA)
    for attempt in range(2):
        try:
            with urllib.request.urlopen(request, timeout=20) as response:
                html = response.read().decode("utf-8", "replace")
            break
        except OSError:  # the server sometimes stops reading a request; ask once more
            if attempt == 1:
                raise
            time.sleep(5)
    return sorted(set(re.findall(r"https://opendata\.geoportal\.gov\.pl/InneDane/Drzewa3D/[^\"'<> ]+\.zip", html)))


def inventory(workers: int) -> None:
    rows = powiats()
    jobs = [(teryt, name, product) for teryt, name, _ in rows
            for product, (kind, _) in PRODUCTS.items() if kind == "buildings"]

    def probe(job):
        teryt, name, product = job
        url = url_for(product, teryt)
        return {"teryt": teryt, "name": name, "product": product, "url": url, **head(url, 30)}

    def probe_trees(row):
        teryt, name, (lon, lat) = row
        url = url_for("trees-2023", teryt)
        try:
            listed = url in tree_links(lon, lat)
        except OSError as error:
            return {"teryt": teryt, "name": name, "product": "trees-2023", "url": url,
                    "status": f"GetFeatureInfo failed ({error})", "bytes": None, "last_modified": None}
        if not listed:
            # Not listed at the centre of the powiat's box (or the centre lies outside it).
            return {"teryt": teryt, "name": name, "product": "trees-2023", "url": url,
                    "status": "not listed", "bytes": None, "last_modified": None}
        return {"teryt": teryt, "name": name, "product": "trees-2023", "url": url, **head(url, 60)}

    # Resumable: records are appended as they finish; a rerun skips settled ones
    # (a status code or "not listed") and retries failures.
    INVENTORY.parent.mkdir(parents=True, exist_ok=True)
    done = {}
    if INVENTORY.exists():
        for line in INVENTORY.open():
            record = json.loads(line)
            done[(record["teryt"], record["product"])] = record
    settled = {key for key, record in done.items()
               if isinstance(record["status"], int) or record["status"] == "not listed"}
    with INVENTORY.open("w") as out:  # rewrite without the unsettled records
        for key in settled:
            out.write(json.dumps(done[key], ensure_ascii=False) + "\n")
    tasks = [(probe, job) for job in jobs if (job[0], job[2]) not in settled]
    tasks += [(probe_trees, row) for row in rows if (row[0], "trees-2023") not in settled]
    print(f"{len(settled)} settled, {len(tasks)} to probe", file=sys.stderr)
    with ThreadPoolExecutor(workers) as pool, INVENTORY.open("a") as out:
        futures = [pool.submit(fn, arg) for fn, arg in tasks]
        for i, future in enumerate(as_completed(futures), 1):
            out.write(json.dumps(future.result(), ensure_ascii=False) + "\n")
            out.flush()
            if i % 100 == 0:
                print(f"{i}/{len(tasks)}", file=sys.stderr, flush=True)
    status()


def status() -> None:
    if not INVENTORY.exists():
        sys.exit("no inventory yet: run `inventory` first")
    rows = [json.loads(line) for line in INVENTORY.open()]
    for product in PRODUCTS:
        found = [r for r in rows if r["product"] == product and r["status"] == 200]
        other = sorted({str(r["status"]) for r in rows if r["product"] == product and r["status"] != 200})
        sizes = sorted(r["bytes"] or 0 for r in found)
        total = sum(sizes) / 1e9
        median = sizes[len(sizes) // 2] / 1e6 if sizes else 0
        print(f"{product:11} {len(found):3} powiats, {total:6.1f} GB, median {median:6.1f} MB, "
              f"smallest {sizes[0] / 1e6 if sizes else 0:.1f} MB; other statuses {other}")


def download() -> None:
    if not SELECTION:
        sys.exit("SELECTION is empty")
    DL.mkdir(parents=True, exist_ok=True)
    logged = {json.loads(line)["path"] for line in LOG.open()} if LOG.exists() else set()
    for product, teryt, why in SELECTION:
        kind = PRODUCTS[product][0]
        url = url_for(product, teryt)
        path = DL / f"gugik-3d_{product}_{teryt}.zip"
        rel = str(path.relative_to(PROJECT))
        if path.exists() and rel in logged:
            print(f"skip {rel}")
            continue
        print(f"get  {url}", file=sys.stderr)
        digest = hashlib.sha256()
        size = 0
        tmp = path.with_suffix(".part")
        with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=120) as response, \
                tmp.open("wb") as out:
            while chunk := response.read(1 << 20):
                out.write(chunk)
                digest.update(chunk)
                size += len(chunk)
        tmp.rename(path)
        record = {
            "portal": "geoportal.gov.pl",
            "url": url,
            "title": f"GUGiK Modele 3D {'budynków' if kind == 'buildings' else 'drzew'} {product}, powiat {teryt}",
            "licence": LICENCE,
            "country": "pl",
            "dataset": DATASET_PAGE[kind],
            "kind": "zip",
            "path": rel,
            "status": "ok",
            "bytes": size,
            "sha256": digest.hexdigest(),
            "retrieved": time.strftime("%Y-%m-%dT%H:%M:%S"),
            "why": why,
        }
        with LOG.open("a") as log:
            log.write(json.dumps(record, ensure_ascii=False) + "\n")
        print(f"ok   {rel} ({size / 1e6:.1f} MB)")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    inv = sub.add_parser("inventory")
    inv.add_argument("--workers", type=int, default=2)
    sub.add_parser("download")
    sub.add_parser("status")
    args = parser.parse_args()
    if args.command == "inventory":
        inventory(args.workers)
    elif args.command == "download":
        download()
    else:
        status()


if __name__ == "__main__":
    main()
