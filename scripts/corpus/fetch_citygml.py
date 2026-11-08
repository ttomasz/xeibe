#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Download a fixed selection of CityGML samples from outside Poland.

    scripts/corpus/fetch_citygml.py download [--only SOURCE ...]
    scripts/corpus/fetch_citygml.py list

The Polish CityGML (GUGiK, GEOPOZ) comes from scripts/corpus/fetch_gugik_3d.py.
This script adds other producers, CityGML versions and modules, picked in
November 2026 from the sources the OGC CityGML page links
(https://www.ogc.org/standards/citygml/): the CityGML wiki's open data and KIT
example pages, OloOcki/awesome-citygml, the OGC CityGML 3.0 GML encoding
examples, and a data.europa.eu search for "citygml". One small file per
source and kind: the smallest tile, town or mesh that still has content.

Files go to example_data/downloads/<portal>/<host>/... and are appended to
example_data/downloads/log.jsonl (url, licence, sha256, why), like
downloads.py and fetch_gugik_3d.py. The Espoo WFS answers go to
example_data/wfs/kartat.espoo.fi/... and example_data/wfs/requests.tsv, like
fetch_wfs_samples.py. Existing files are skipped. GitHub sources are pinned to
a commit.

Considered and left out: New York City (one 916 MB zip), Hamburg LoD2/LoD3
(whole-city zips of 0.4-4.5 GB), Lyon, Vienna, Brussels, Riga and Zaragoza
(more LoD2 buildings of kinds already covered, or no plain file download),
the Ingolstadt road network (CC BY-NC-SA; the OGC 3.0 examples carry a
real-world transportation excerpt).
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
WFS_DIR = PROJECT / "example_data" / "wfs"
WFS_LOG = WFS_DIR / "requests.tsv"
UA = {"User-Agent": "xeibe-corpus (test data collection)"}
MAX_BYTES = 200_000_000  # a guard: nothing selected here is larger

OGC_ENC = "opengeospatial/CityGML3.0-GML-Encoding"
OGC_ENC_SHA = "18e56593eeab0c6cccfabb5166f36f59ea79009e"  # 2026-09-21
INGOLSTADT = "savenow/lod3-road-space-models"
INGOLSTADT_SHA = "19478a01c705223a8cc27a7f657ffdbd9718cb26"  # 2026-10-24
SAMPLYCITY = "muratkendir/samplycity"
SAMPLYCITY_SHA = "2e01dceb48b47036bab499b1d4454d0e655a25f7"  # 2026-05-19
PLATEAU_NAGAOKA = ("https://assets.cms.plateau.reearth.io/assets/74/5ad8c3-35da-465a-8991-677b05db31a8/"
                   "15202_nagaoka-shi_city_2024_citygml_1_op")
KIT_LICENCE = ("KIT examples, 'for unrestricted use'; cite 'Institute for Automation and Applied Computer "
               "Science (IAI) / Karlsruhe Institute of Technology (KIT)' "
               "(https://www.citygmlwiki.org/index.php?title=KIT_CityGML_Examples)")

# source → where it is described, its licence and country.
SOURCES = {
    "ogc-citygml3-examples": {
        "portal": "github.com", "country": "int",
        "title": "OGC CityGML 3.0 GML encoding, resources/examples",
        "dataset": f"https://github.com/{OGC_ENC}/tree/{OGC_ENC_SHA}/resources/examples",
        "licence": "not stated (no LICENSE in the repository; OGC standards working group material, "
                   "linked from https://www.ogc.org/standards/citygml/); corpus only until clarified",
    },
    "kit-examples": {
        "portal": "citygmlwiki.org", "country": "de",
        "title": "KIT IAI CityGML examples: FZK-Haus, Modellbahnbrücke, Energy ADE samples",
        "dataset": "https://www.citygmlwiki.org/index.php?title=KIT_CityGML_Examples",
        "licence": KIT_LICENCE,
    },
    "samplycity": {
        "portal": "github.com", "country": "int",
        "title": "SamplyCity: small CityGML 3.0 samples per module",
        "dataset": f"https://github.com/{SAMPLYCITY}",
        "licence": "not stated (no LICENSE in the repository); corpus only",
    },
    "ingolstadt-lod3": {
        "portal": "github.com", "country": "de",
        "title": "TUM LoD3 road space models of Ingolstadt: LoD3 buildings (CityGML 2.0 and 3.0)",
        "dataset": f"https://github.com/{INGOLSTADT}",
        "licence": "CC BY-SA 4.0 (models/building/lod3/LICENSE; README)",
    },
    "nrw-lod2": {
        "portal": "opengeodata.nrw.de", "country": "de",
        "title": "Geobasis NRW 3D-Gebäudemodell LoD2 (CityGML 1.0, AdV profile), 1 km tile",
        "dataset": "https://www.opengeodata.nrw.de/produkte/geobasis/3dg/lod2_gml/lod2_gml/",
        "licence": "Datenlizenz Deutschland – Zero – Version 2.0 (dl-de/zero-2-0)",
    },
    "hamburg-wind": {
        "portal": "transparenz.hamburg.de", "country": "de",
        "title": "3D-Windenergieanlagen Hamburg (CityGML)",
        "dataset": "https://suche.transparenz.hamburg.de/dataset/3d-windenergieanlagen-hamburg1",
        "licence": "Datenlizenz Deutschland – Namensnennung – Version 2.0 (dl-de/by-2-0), "
                   "'Freie und Hansestadt Hamburg, Landesbetrieb Geoinformation und Vermessung (LGV)'",
    },
    "helsinki": {
        "portal": "hri.fi", "country": "fi",
        "title": "Helsinki 3D city model, CityGML, Kalasatama area (2019-03-26)",
        "dataset": "https://hri.fi/data/en_GB/dataset/helsingin-3d-kaupunkimalli",
        "licence": "CC BY 4.0 (hri.fi dataset helsingin-3d-kaupunkimalli)",
    },
    "estonia-lod2": {
        "portal": "geoportaal.maaruum.ee", "country": "ee",
        "title": "Maa- ja Ruumiamet, Eesti 3D hoonete LoD2 andmekogum, Loksa linn",
        "dataset": "https://geoportaal.maaruum.ee/est/Ruumiandmed/Geo3D/Laadi-3D-andmed-alla-p833.html",
        "licence": "Maa- ja Ruumiamet open data licence, https://geoportaal.maaruum.ee/avaandmete-litsents "
                   "(not reviewed: the page did not load as text)",
    },
    "luxembourg-bridges": {
        "portal": "data.public.lu", "country": "lu",
        "title": "Modèles 3D des ponts, LoD3, CityGML (ACT 2019)",
        "dataset": "https://data.public.lu/en/datasets/modeles-3d-des-ponts/",
        "licence": "CC0 1.0 (data.public.lu)",
    },
    "montreal": {
        "portal": "donnees.montreal.ca", "country": "ca",
        "title": "Ville de Montréal: textured LoD2 buildings (Plateau Mont-Royal 2013 tile) and terrain TIN 2015",
        "dataset": "https://donnees.montreal.ca/dataset/maquette-numerique-plateau-mont-royal-batiments-lod2-avec-textures",
        "licence": "CC BY 4.0 (donnees.montreal.ca, license_id cc-by)",
    },
    "plateau": {
        "portal": "plateau.mlit.go.jp", "country": "jp",
        "title": "MLIT Project PLATEAU 3D city models (CityGML 2.0 + i-UR ADE), single mesh files",
        "dataset": "https://www.mlit.go.jp/plateau/open-data/ (files listed by "
                   "https://api.plateauview.mlit.go.jp/datacatalog/citygml/m:<mesh>)",
        "licence": "公共データ利用規約 PDL1.0 under the PLATEAU site policy "
                   "(https://www.mlit.go.jp/plateau/site-policy/), which grants use under CC BY 4.0; "
                   "copyright of the city models is the municipality's (here 長岡市 / 港区); "
                   "cite the source and note any processing",
    },
}


def gh_raw(repo: str, sha: str, path: str) -> str:
    return f"https://raw.githubusercontent.com/{repo}/{sha}/{urllib.parse.quote(path)}"


# (source, url, path under example_data/downloads/, why)
FILES: list[tuple[str, str, str, str]] = [
    ("kit-examples", "https://www.citygmlwiki.org/images/c/c2/FZK-Haus-LoD-all-KIT-IAI-KHH-B36-V1.zip",
     "citygmlwiki.org/www.citygmlwiki.org/FZK-Haus-LoD-all-KIT-IAI-KHH-B36-V1.zip",
     "CityGML 2.0 reference house in LoD0-LoD4 (openings, interior rooms in LoD4)"),
    ("kit-examples", "https://www.citygmlwiki.org/images/5/5f/Modellbahnbruecke-LoD3-V03.zip",
     "citygmlwiki.org/www.citygmlwiki.org/Modellbahnbruecke-LoD3-V03.zip",
     "Bridge module: brid:Bridge with BridgeConstructionElement, LoD3"),
    ("kit-examples", "https://www.citygmlwiki.org/images/c/cf/Modellbahnbruecke-LoD2-V03.zip",
     "citygmlwiki.org/www.citygmlwiki.org/Modellbahnbruecke-LoD2-V03.zip",
     "Bridge module, LoD2"),
    ("kit-examples", "https://www.citygmlwiki.org/upload/EnergyADE%201.0/Sample%20Data%20KIT/FZKHouseLoD2/FZKHouseLoD2-ADE.gml",
     "citygmlwiki.org/www.citygmlwiki.org/EnergyADE/FZKHouseLoD2-ADE.gml",
     "Energy ADE 1.0 on a LoD2 building (ADE properties and features inside core features)"),
    ("kit-examples", "https://www.citygmlwiki.org/upload/EnergyADE%201.0/Sample%20Data%20KIT/FZKHouseLoD3/FZKHouseLoD3-ADE.gml",
     "citygmlwiki.org/www.citygmlwiki.org/EnergyADE/FZKHouseLoD3-ADE.gml",
     "Energy ADE 1.0 on a LoD3 building (the wiki's Bau445LoD3-ADE.gml link is 404)"),
    ("samplycity", f"https://codeload.github.com/{SAMPLYCITY}/zip/{SAMPLYCITY_SHA}",
     f"github.com/{SAMPLYCITY.replace('/', '_')}_{SAMPLYCITY_SHA[:12]}.zip",
     "CityGML 3.0, one tiny file per module and LoD (building, transportation, relief, vegetation, point cloud)"),
    ("ingolstadt-lod3", gh_raw(INGOLSTADT, INGOLSTADT_SHA, "models/building/lod3/combined/citygml/lod3_building_models__v3.gml"),
     "github.com/savenow_lod3-road-space-models/lod3_building_models__v3.gml",
     "Real-world CityGML 3.0 LoD3 buildings (windows, doors, building installations), 60 MB"),
    ("ingolstadt-lod3", gh_raw(INGOLSTADT, INGOLSTADT_SHA, "models/building/lod3/individual/citygml/4018106/4018106.xml"),
     "github.com/savenow_lod3-road-space-models/4018106.xml",
     "One LoD3 building in CityGML 2.0 with texture references (textures not fetched)"),
    ("nrw-lod2", "https://www.opengeodata.nrw.de/produkte/geobasis/3dg/lod2_gml/lod2_gml/LoD2_32_449_5720_1_NW.gml",
     "opengeodata.nrw.de/www.opengeodata.nrw.de/LoD2_32_449_5720_1_NW.gml",
     "German AdV CityGML 1.0 profile: core: prefix, urn:adv:crs:ETRS89_UTM32*DE_DHHN2016_NH; "
     "the tile of median size (1.7 MB) of 35,022"),
    ("hamburg-wind", "https://daten-hamburg.de/opendata/3d_objekte/Windenergieanlagen_Hamburg_2025_01_23.zip",
     "transparenz.hamburg.de/daten-hamburg.de/Windenergieanlagen_Hamburg_2025_01_23.zip",
     "Not buildings: wind turbines as CityGML objects (5.6 MB)"),
    ("helsinki", "https://3d.hel.ninja/data/citygml/Helsinki3D_CityGML_Kalasatama_20190326.zip",
     "hri.fi/3d.hel.ninja/Helsinki3D_CityGML_Kalasatama_20190326.zip",
     "CityGML 2.0, EPSG:3879 (a CRS whose axes are northing first), several modules (23.5 MB)"),
    ("estonia-lod2", "https://geoportaal.maaruum.ee/index.php?lang_id=1&plugin_act=otsing&andmetyyp=hooned_lod2"
     "&dl=1&f=hooned_lod2-Loksa_linn-citygml.zip&page_id=833",
     "geoportaal.maaruum.ee/geoportaal.maaruum.ee/hooned_lod2-Loksa_linn-citygml.zip",
     "Estonia, EPSG:3301 (northing first), smallest-town LoD2 (Loksa, 0.4 MB)"),
    ("luxembourg-bridges", "https://download.data.public.lu/resources/modeles-3d-des-ponts/20260716-115610/act2019-lod3-bridges-citygml.zip",
     "data.public.lu/download.data.public.lu/act2019-lod3-bridges-citygml.zip",
     "Bridge module from a national producer, LoD3, all of Luxembourg (29 MB)"),
    ("montreal", "https://donnees.montreal.ca/dataset/08a528e3-5bff-4bd8-b28d-85e584d5cc1d/resource/"
     "baf7090f-4289-471e-9803-de5542205b6a/download/tin-2015-hampstead.zip",
     "donnees.montreal.ca/donnees.montreal.ca/tin-2015-hampstead.zip",
     "Relief: dem:TINRelief from RhinoCity, with wrong module namespaces (citygml/base/2.0, textures/2.0); "
     "smallest TIN (3.4 MB, 77 MB unzipped)"),
    ("montreal", "https://donnees.montreal.ca/dataset/58dd9b17-8242-4013-bf9d-0c8d3d93f081/resource/"
     "8d6efe82-2e5a-48a2-93d6-b8cae665f381/download/so072013.zip",
     "donnees.montreal.ca/donnees.montreal.ca/so072013.zip",
     "Textured LoD2 buildings (appearances with image files); smallest 2013 tile (35 MB)"),
    # PLATEAU: one small file per feature type, Nagaoka (15202, 2024, spec 4.1), the city with
    # the most types; its bridges are in other meshes, so one from Minato (2025, spec 5.0).
    *[("plateau", f"{PLATEAU_NAGAOKA}/udx/{t}/{name}",
       f"plateau.mlit.go.jp/assets.cms.plateau.reearth.io/15202_nagaoka/{name}", why)
      for t, name, why in [
          ("bldg", "56381648_bldg_6697_op.gml", "Buildings LoD0-LoD2 with i-UR ADE (uro:) attributes, city centre mesh"),
          ("dem", "563806_dem_6697_00_op.gml", "Relief TIN (dem:TINRelief, gml:TriangulatedSurface), the smallest dem file"),
          ("tran", "56381610_tran_6697_op.gml", "Transportation: tran:Road, LoD1"),
          ("frn", "56381610_frn_6697_op.gml", "CityFurniture, LoD2"),
          ("veg", "56381600_veg_6697_op.gml", "Vegetation: PlantCover / SolitaryVegetationObject"),
          ("trk", "56381610_trk_6697_op.gml", "uro:Track (ADE feature type in the transportation family)"),
          ("area", "563806_area_6697_op.gml", "urf/area: ADE zone features"),
          ("urf", "563806_urf_6697_07_op.gml", "Urban planning zones (urf: i-UR urban function), MultiSurface"),
          ("lsld", "563816_lsld_6697_op.gml", "Landslide hazard areas (ADE)"),
          ("fld", "natl/shinanogawa_shinanogawa-okouzubunsuiro/56381608_fld_6697_l1_op.gml",
           "Flood inundation (fld): WaterBody with ADE attributes"),
      ]],
    ("plateau", "https://assets.cms.plateau.reearth.io/assets/cc/89fe2c-8d03-47a7-bee6-8f75edcc326e/"
     "15202_nagaoka-shi_city_2024_citygml_1_op_schemas.zip",
     "plateau.mlit.go.jp/assets.cms.plateau.reearth.io/15202_nagaoka/15202_nagaoka-shi_city_2024_citygml_1_op_schemas.zip",
     "The i-UR ADE schemas the files above use"),
    ("plateau", "https://assets.cms.plateau.reearth.io/assets/c9/1f2aad-f305-4b3b-b1c0-6f6751031eaa/"
     "15202_nagaoka-shi_city_2024_citygml_1_op_codelists.zip",
     "plateau.mlit.go.jp/assets.cms.plateau.reearth.io/15202_nagaoka/15202_nagaoka-shi_city_2024_citygml_1_op_codelists.zip",
     "Code lists the files above reference"),
    ("plateau", "https://assets.cms.plateau.reearth.io/assets/ea/d75459-6d62-4a1f-8081-317603bd5f8d/"
     "13103_minato-ku_pref_2025_citygml_1_op/udx/brid/53394517_brid_6697_op.gml",
     "plateau.mlit.go.jp/assets.cms.plateau.reearth.io/13103_minato/53394517_brid_6697_op.gml",
     "Bridges LoD2, PLATEAU spec 5.0 (2025)"),
]

# Espoo's Tekla WFS serves CityGML 2.0 per module and LoD; srsName is the legacy
# URL form .../epsg.xml#3879 with easting first. (type name, MAXFEATURES)
ESPOO_WFS = "https://kartat.espoo.fi/teklaogcweb/wfs.ashx"
ESPOO_LICENCE = "CC BY 4.0 (avoindata.suomi.fi / hri.fi dataset espoon-3d-kaupunkimalli)"
ESPOO_TYPES = [
    ("bldg:building_lod1", 3), ("bldg:building_lod2", 3), ("bldg:building_lod3", 3),
    ("tran:road_lod2", 3), ("luse:landuse_lod1", 3), ("wtr:waterbody_lod2", 2),
    ("dem:relieffeature_lod2", 1), ("veg:solitaryvegetationobject_lod2", 3),
    ("veg:plantcover_lod2", 3), ("frn:cityfurniture_lod2", 3), ("gen:fence_lod2", 3),
]


def ogc_examples() -> list[tuple[str, str, str, str]]:
    """Every file under resources/examples at the pinned commit, except the
    Enterprise Architect models (.eap, 40 MB each)."""
    api = f"https://api.github.com/repos/{OGC_ENC}/git/trees/{OGC_ENC_SHA}?recursive=1"
    with urllib.request.urlopen(urllib.request.Request(api, headers=UA), timeout=60) as response:
        tree = json.load(response)["tree"]
    out = []
    for entry in tree:
        path = entry["path"]
        if entry["type"] != "blob" or not path.startswith("resources/examples/") or path.endswith(".eap"):
            continue
        local = path.removeprefix("resources/examples/").replace(" ", "_")
        out.append(("ogc-citygml3-examples", gh_raw(OGC_ENC, OGC_ENC_SHA, path),
                    f"github.com/opengeospatial_CityGML3.0-GML-Encoding/{local}",
                    "OGC's own CityGML 3.0 examples (Building, Dynamizer, Versioning, XLinks, ADEs, Transportation)"))
    return out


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
    files = FILES + (ogc_examples() if not only or "ogc-citygml3-examples" in only else [])
    for source, url, rel_dl, why in files:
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
    if not only or "espoo-wfs" in only:
        espoo()


def espoo() -> None:
    """GetFeature (WFS 1.1.0) for each CityGML type, in fetch_wfs_samples.py's layout."""
    base = WFS_DIR / "kartat.espoo.fi" / "teklaogcweb" / "wfs.ashx"
    for typename, count in ESPOO_TYPES:
        path = base / typename.replace(":", "_") / "getfeature-1.1.0.xml"
        if path.exists():
            continue
        query = urllib.parse.urlencode({"SERVICE": "WFS", "REQUEST": "GetFeature", "VERSION": "1.1.0",
                                        "TYPENAME": typename, "MAXFEATURES": count})
        url = f"{ESPOO_WFS}?{query}"
        print(f"get  {url}", file=sys.stderr)
        try:
            size, _ = fetch(url, path)
            status = "ok"
            print(f"ok   {path.relative_to(PROJECT)} ({size / 1e6:.2f} MB)")
        except (OSError, RuntimeError) as error:
            status = f"error: {error}"
            print(f"fail {url}: {error}", file=sys.stderr)
        with WFS_LOG.open("a") as log:
            log.write(f"{time.strftime('%Y-%m-%dT%H:%M:%S')}\t{status}\t{path.relative_to(WFS_DIR)}\t{url}\n")


def listing() -> None:
    for source, url, rel, why in FILES:
        print(f"{source:20} {rel}\n{'':20} {why}")
    print(f"{'ogc-citygml3-examples':20} every file under {OGC_ENC}@{OGC_ENC_SHA[:12]}/resources/examples (no .eap)")
    for typename, count in ESPOO_TYPES:
        print(f"{'espoo-wfs':20} {typename} ×{count}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    dl = sub.add_parser("download")
    dl.add_argument("--only", nargs="*", default=[], help=f"sources: {', '.join(SOURCES)}, espoo-wfs")
    sub.add_parser("list")
    args = parser.parse_args()
    if args.command == "download":
        download(set(args.only))
    else:
        listing()


if __name__ == "__main__":
    main()
