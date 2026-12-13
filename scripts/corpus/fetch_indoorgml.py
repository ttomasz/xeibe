#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Download a fixed selection of IndoorGML samples.

    scripts/corpus/fetch_indoorgml.py download [--only SOURCE ...]
    scripts/corpus/fetch_indoorgml.py list

IndoorGML has little public data. These are the files the official IndoorGML
page (http://indoorgml.net/resources/) links, in STEMLab's indoorgml-dev
repository, and the datasets Hugo Ledoux collected for val3dity's IndoorGML
validation (https://github.com/hugoledoux/indoorgml_validation), which adds
three buildings given to him to distribute freely and an IFC conversion.
Picked in December 2026. Both repositories are pinned to a commit.

Files go to example_data/downloads/github.com/<owner>_<repo>/... and are
appended to example_data/downloads/log.jsonl (url, licence, sha256, why), like
fetch_citygml.py. Existing files are skipped.

Left out: STEMLab's uncorrected 201.gml (an earlier version of
201-2019-05-24-corrected.gml) and the copies of STEMLab's files in Ledoux's
repository.
"""
import argparse
import hashlib
import json
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

PROJECT = Path(__file__).resolve().parents[2]
DL = PROJECT / "example_data" / "downloads"
LOG = DL / "log.jsonl"
UA = {"User-Agent": "xeibe-corpus (test data collection)"}
MAX_BYTES = 100_000_000  # a guard: nothing selected here is larger

STEMLAB = "STEMLab/indoorgml-dev"
STEMLAB_SHA = "9862a3a57c0a8b0d8bdf6b9322db5c68cab90b3b"  # 2020-01-29
LEDOUX = "hugoledoux/indoorgml_validation"
LEDOUX_SHA = "0637dd2b9b9b8153c4037bde7bac3e51a7195b76"  # 2020-07-04

SOURCES = {
    "stemlab": {
        "portal": "github.com", "country": "kr",
        "title": "STEMLab indoorgml-dev, sample-data (linked from http://indoorgml.net/resources/)",
        "dataset": f"https://github.com/{STEMLAB}/tree/{STEMLAB_SHA}/sample-data",
        "licence": "MIT (LICENSE in the repository, Copyright (c) 2018 STEMLab)",
    },
    "ledoux": {
        "portal": "github.com", "country": "int",
        "title": "Hugo Ledoux, 'A few IndoorGML datasets that can be publicly used' (val3dity tests)",
        "dataset": f"https://github.com/{LEDOUX}/tree/{LEDOUX_SHA}/datasets",
        "licence": "not stated (no LICENSE in the repository). Each dataset's source.txt: the KU "
                   "buildings were given to him by Ki-Joune Li 'with the written permission to "
                   "distribute it freely'; FZK-Haus was converted from KIT's IFC by Abdoulaye "
                   "Diakité. Corpus only until clarified",
    },
}


def gh_raw(repo: str, sha: str, path: str) -> str:
    return f"https://raw.githubusercontent.com/{repo}/{sha}/{urllib.parse.quote(path)}"


# (source, url, path under example_data/downloads/, why)
FILES: list[tuple[str, str, str, str]] = [
    ("stemlab", gh_raw(STEMLAB, STEMLAB_SHA, "sample-data/FJK-Haus_IndoorGML_withEXR-corrected_1_0_3.gml"),
     "github.com/STEMLab_indoorgml-dev/FJK-Haus_IndoorGML_withEXR-corrected_1_0_3.gml",
     "KIT's FZK-Haus in IndoorGML 1.0.3 with external references to its CityGML objects (0.3 MB)"),
    ("stemlab", gh_raw(STEMLAB, STEMLAB_SHA, "sample-data/201-2019-05-24-corrected.gml"),
     "github.com/STEMLab_indoorgml-dev/201-2019-05-24-corrected.gml",
     "Navigation module 1.0.3: one floor with navigable spaces and boundaries (1.7 MB)"),
    ("stemlab", gh_raw(STEMLAB, STEMLAB_SHA, "sample-data/SAMPLE_DATA_LWM_3D_1.0.3.gml"),
     "github.com/STEMLab_indoorgml-dev/SAMPLE_DATA_LWM_3D_1.0.3.gml",
     "Lotte World Mall, a large real building in 3D, IndoorGML 1.0.3 (47 MB): the size limit of "
     "reading a document as one feature"),
    ("ledoux", gh_raw(LEDOUX, LEDOUX_SHA, "datasets/KU-CentralPlaza/KU-Central-Plaza-IndoorGML-PS-without-Texture-04-26-corrected.gml"),
     "github.com/hugoledoux_indoorgml_validation/KU-Central-Plaza-IndoorGML-PS-without-Texture-04-26-corrected.gml",
     "Korea University Central Plaza, primal space only (0.8 MB)"),
    ("ledoux", gh_raw(LEDOUX, LEDOUX_SHA, "datasets/KU-Eng/KU-EngBuilding-IndoorGML-2019-02-12_with_NRG.gml"),
     "github.com/hugoledoux_indoorgml_validation/KU-EngBuilding-IndoorGML-2019-02-12_with_NRG.gml",
     "Korea University engineering building with its node-relation graph (states, transitions)"),
    ("ledoux", gh_raw(LEDOUX, LEDOUX_SHA, "datasets/KU-Eng-nodual/KU-EngBuilding-IndoorGML-2019-01-31.gml"),
     "github.com/hugoledoux_indoorgml_validation/KU-EngBuilding-IndoorGML-2019-01-31.gml",
     "The same building without the dual graph"),
    ("ledoux", gh_raw(LEDOUX, LEDOUX_SHA, "datasets/FZK/FZK-Haus_full.gml"),
     "github.com/hugoledoux_indoorgml_validation/FZK-Haus_full.gml",
     "FZK-Haus converted from IFC by another producer than STEMLab's"),
]


def fetch(url: str, path: Path) -> tuple[int, str]:
    digest = hashlib.sha256()
    size = 0
    tmp = path.with_name(path.name + ".part")
    path.parent.mkdir(parents=True, exist_ok=True)
    for attempt in range(3):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=120) as response, \
                    tmp.open("wb") as out:
                while chunk := response.read(1 << 20):
                    out.write(chunk)
                    digest.update(chunk)
                    size += len(chunk)
                    if size > MAX_BYTES:
                        raise RuntimeError(f"{url} is larger than {MAX_BYTES} bytes")
            break
        except urllib.error.HTTPError as error:
            if error.code < 500 or attempt == 2:
                raise
        except OSError:
            if attempt == 2:
                raise
            digest, size = hashlib.sha256(), 0
            time.sleep(5 * (attempt + 1))
    tmp.rename(path)
    return size, digest.hexdigest()


def download(only: set[str]) -> None:
    logged = {json.loads(line)["path"] for line in LOG.open()} if LOG.exists() else set()
    for source, url, rel_dl, why in FILES:
        if only and source not in only:
            continue
        meta = SOURCES[source]
        path = DL / rel_dl
        rel = str(path.relative_to(PROJECT))
        if path.exists() and rel in logged:
            continue
        print(f"get  {url}", file=sys.stderr)
        try:
            size, sha = fetch(url, path)
        except (OSError, RuntimeError) as error:
            print(f"FAIL {url}: {error}")
            continue
        record = {
            "portal": meta["portal"], "url": url, "title": meta["title"], "licence": meta["licence"],
            "country": meta["country"], "dataset": meta["dataset"],
            "kind": path.suffix.lstrip(".").lower() or "bin", "path": rel, "status": "ok",
            "bytes": size, "sha256": sha, "retrieved": time.strftime("%Y-%m-%dT%H:%M:%S"),
            "source": source, "why": why,
        }
        with LOG.open("a") as log:
            log.write(json.dumps(record, ensure_ascii=False) + "\n")
        print(f"ok   {rel} ({size / 1e6:.2f} MB)")


def listing() -> None:
    for source, _url, rel, why in FILES:
        print(f"{source:10} {rel}\n{'':10} {why}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    dl = sub.add_parser("download")
    dl.add_argument("--only", nargs="*", default=[], help=f"sources: {', '.join(SOURCES)}")
    sub.add_parser("list")
    args = parser.parse_args()
    if args.command == "download":
        download(set(args.only))
    else:
        listing()


if __name__ == "__main__":
    main()
