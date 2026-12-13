#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["lxml>=5"]
# ///
"""Extract a small sample (a few features) from a large GML/WFS document.

    scripts/corpus/extract_sample.py SRC [--member ZIP_ENTRY] OUT
        [--rule 'contains=Arc,Circle;count=2'] [--rule 'per_layer=1'] [--rule 'layer=AD_PunktAdresowy;count=3']
        [--max-scan-mb 0]

Streams SRC (optionally an entry inside a zip) and keeps:
  * the root element with all its attributes and namespace declarations,
  * the chain of container elements down to the feature members
    (e.g. NAS: AX_Bestandsdatenauszug/enthaelt/wfs:FeatureCollection; IndoorGML:
    IndoorFeatures/primalSpaceFeatures/PrimalSpaceFeatures, whose cellSpaceMember,
    stateMember, ... are taken as feature members, each kind under its own parent),
  * non-member siblings along that chain (e.g. gml:boundedBy, NAS metadata),
  * the features selected by the rules, in document order.

Rules (each keeps up to `count` features; a feature is kept if any rule with
quota left matches it):
  contains=Name1,Name2   feature contains an element with one of these local names
  layer=LocalName        feature element local name
  id=Id1,Id2             feature gml:id is one of these (e.g. a feature and the one it references)
  per_layer=N            N features for every feature type encountered
  max_bytes=N            feature serialized in at most N bytes (skip huge ones)
  count=N                quota (default 1)

--trim Name=N keeps only the first N child elements of every element with that
local name inside the kept features (e.g. trianglePatches=12 for a TIN of
thousands of triangles); each trim is recorded as a change.

Changes made to the document are returned/printed as a list (numberReturned etc.).
"""
import argparse
import copy
import json
import re
import sys
import zipfile
from pathlib import Path

from lxml import etree

GML_NS = {"http://www.opengis.net/gml", "http://www.opengis.net/gml/3.2"}
MEMBER_ONE = {"featureMember", "member"}  # one feature per element (gml / wfs 2.0)
MEMBER_MANY = {"featureMembers"}


def local(tag) -> str:
    return tag.rsplit("}", 1)[-1] if isinstance(tag, str) else ""


def ns(tag) -> str:
    return tag[1:].split("}", 1)[0] if isinstance(tag, str) and tag.startswith("{") else ""


def is_member_container(el) -> str | None:
    n = ns(el.tag)
    if n in GML_NS or n.startswith("http://www.opengis.net/wfs"):
        if local(el.tag) in MEMBER_ONE:
            return "one"
        if local(el.tag) in MEMBER_MANY:
            return "many"
    # CityGML 1.0-3.0: core:CityModel/core:cityObjectMember (the core namespace is
    # http://www.opengis.net/citygml/{1.0,2.0,3.0}; some producers misspell it)
    if n.startswith("http://www.opengis.net/citygml") and local(el.tag) == "cityObjectMember":
        return "one"
    # IndoorGML 1.0-1.1: the document is one feature (IndoorFeatures); its rooms,
    # boundaries, nodes and edges are in these members, several levels down.
    if n.startswith("http://www.opengis.net/indoorgml") and local(el.tag) in INDOORGML_MEMBERS:
        return "one"
    return None


INDOORGML_MEMBERS = {"cellSpaceMember", "cellSpaceBoundaryMember", "stateMember", "transitionMember",
                     "interLayerConnectionMember"}


def gml_id(el) -> str | None:
    return el.get("{http://www.opengis.net/gml/3.2}id") or el.get("{http://www.opengis.net/gml}id")


class Rule:
    def __init__(self, spec: str):
        self.contains, self.layer, self.per_layer, self.count, self.max_bytes = None, None, None, 1, None
        self.ids = None
        for part in filter(None, spec.split(";")):
            k, _, v = part.partition("=")
            k = k.strip()
            if k == "contains":
                self.contains = set(v.split(","))
            elif k == "layer":
                self.layer = v
            elif k == "id":
                self.ids = set(v.split(","))
                self.count = len(self.ids)
            elif k == "per_layer":
                self.per_layer = int(v)
            elif k == "count":
                self.count = int(v)
            elif k == "max_bytes":
                self.max_bytes = int(v)
            else:
                raise ValueError(f"unknown rule key {k!r}")
        self.taken = 0
        self.taken_per_layer: dict[str, int] = {}

    def wants(self, feature) -> bool:
        name = local(feature.tag)
        if self.layer and name != self.layer:
            return False
        if self.ids is not None and gml_id(feature) not in self.ids:
            return False
        if self.per_layer is not None:
            return self.taken_per_layer.get(name, 0) < self.per_layer and self._contains_ok(feature)
        return self.taken < self.count and self._contains_ok(feature)

    def _contains_ok(self, feature) -> bool:
        if self.max_bytes is not None and len(etree.tostring(feature)) > self.max_bytes:
            return False
        if not self.contains:
            return True
        return any(local(e.tag) in self.contains for e in feature.iter())

    def take(self, feature) -> None:
        self.taken += 1
        name = local(feature.tag)
        self.taken_per_layer[name] = self.taken_per_layer.get(name, 0) + 1

    def done(self) -> bool:
        return self.per_layer is None and self.taken >= self.count


def shallow(el):
    """Copy an element without children (keeps attributes, nsmap and text)."""
    new = etree.Element(el.tag, attrib=dict(el.attrib), nsmap=el.nsmap)
    new.text = el.text
    return new


def trim_children(feature, trim: dict[str, int], changes: list[str]) -> None:
    """Keep the first N child elements of every element named in `trim`."""
    for el in list(feature.iter()):
        keep = trim.get(local(el.tag))
        if keep is None:
            continue
        children = [c for c in el if isinstance(c.tag, str)]
        if len(children) > keep:
            for c in children[keep:]:
                el.remove(c)
            changes.append(f"{local(feature.tag)} {feature.get('{http://www.opengis.net/gml}id') or feature.get('{http://www.opengis.net/gml/3.2}id') or ''}: "
                           f"kept the first {keep} of {len(children)} children of {local(el.tag)}".replace("  ", " "))


def prune_appearances(root, kept_features, changes: list[str]) -> None:
    """CityGML global appearances (CityModel-level appearanceMember) address surfaces
    of every feature in the file; keep only the targets inside the kept features."""
    ids = {v for f in kept_features for e in f.iter() if isinstance(e.tag, str)
           for k, v in e.attrib.items() if local(k) == "id"}
    dropped = kept = 0
    for member in [c for c in root.iter() if isinstance(c.tag, str) and local(c.tag) == "appearanceMember"
                   and ns(c.tag).startswith("http://www.opengis.net/citygml")]:
        for data in [d for d in member.iter() if isinstance(d.tag, str) and local(d.tag) == "surfaceDataMember"]:
            for target in [t for t in data.iter() if isinstance(t.tag, str) and local(t.tag) == "target"]:
                ref = (target.get("uri") or target.text or "").strip().lstrip("#")
                if ref in ids:
                    kept += 1
                    continue
                dropped += 1
                node = target
                # CityGML 3.0 wraps each target in a TextureAssociation
                if local(node.getparent().tag) == "TextureAssociation":
                    node = node.getparent().getparent()
                node.getparent().remove(node)
            if not any(isinstance(t.tag, str) and local(t.tag) == "target" for t in data.iter()):
                data.getparent().remove(data)
        if not any(isinstance(d.tag, str) and local(d.tag) == "surfaceDataMember" for d in member.iter()):
            member.getparent().remove(member)
    if dropped:
        changes.append(f"global appearances: kept the {kept} texture/material targets that point into the kept "
                       f"features, removed {dropped} others and the surface data and appearances left without targets")


class _Head:
    """A file wrapper that remembers the first bytes read (for the XML declaration)."""

    def __init__(self, fh):
        self._fh, self.head = fh, b""

    def read(self, n=-1):
        data = self._fh.read(n)
        if len(self.head) < 512:
            self.head += data[:512 - len(self.head)]
        return data

    def tell(self):
        return self._fh.tell()


def extract(fh, rules: list[Rule], max_bytes: int = 0, trim: dict[str, int] | None = None) -> tuple[bytes, dict]:
    """Keep the whole document except feature members; re-insert selected features.

    Non-member content (headers, boundedBy, NAS metadata) is small and kept as is.
    Each feature is inspected when it ends, then removed from the tree.
    """
    info = {"features_seen": 0, "features_kept": 0, "layers_seen": {}, "encoding": None, "changes": []}
    # (member parent element, child index of its first member container); one per parent:
    # IndoorGML's members sit under several (PrimalSpaceFeatures, nodes, edges, ...)
    inserts = []
    selected = []             # (member parent, kind, container element (one) or None (many), feature copy)
    fh = _Head(fh)
    ctx = etree.iterparse(fh, events=("start", "end"), huge_tree=True, resolve_entities=False,
                          no_network=True, load_dtd=False)
    root = None
    for event, el in ctx:
        if event == "start":
            if root is None:
                root = el
            if is_member_container(el):
                parent = el.getparent()
                if not any(p is parent for p, _ in inserts):
                    inserts.append((parent, parent.index(el)))
            continue
        parent = el.getparent()
        kind = is_member_container(parent) if parent is not None else None
        if kind and isinstance(el.tag, str):
            info["features_seen"] += 1
            name = local(el.tag)
            info["layers_seen"][name] = info["layers_seen"].get(name, 0) + 1
            matching = [r for r in rules if r.wants(el)]
            if matching:
                for r in matching:
                    r.take(el)
                container = shallow(parent) if kind == "one" else parent
                feature = copy.deepcopy(el)
                if trim:
                    trim_children(feature, trim, info["changes"])
                selected.append((parent.getparent(), kind, container, feature))
                info["features_kept"] += 1
            # Safe pattern for iterparse: clear the finished element, delete only
            # *previous* siblings (the parser may still attach text to this one).
            el.clear(keep_tail=False)
            while el.getprevious() is not None and kind == "many":
                parent.remove(el.getprevious())
        elif is_member_container(el) == "one" and parent is not None:
            el.clear(keep_tail=False)
            prev = el.getprevious()
            while prev is not None and is_member_container(prev) == "one":
                parent.remove(prev)
                prev = el.getprevious()
        if rules and all(r.done() for r in rules):
            info["changes"].append("stopped scanning once all rules were satisfied (rest of document dropped)")
            break
        if max_bytes and fh.tell() > max_bytes:
            info["changes"].append(f"stopped scanning after {max_bytes} bytes (rest of document dropped)")
            break
    if not selected:
        raise SystemExit("no features selected")
    # The XML declaration's encoding as written: lxml's docinfo.encoding is unset when
    # the scan stops before the end of the document (with lxml 6).
    declared = re.match(rb'<\?xml[^>]*?encoding\s*=\s*["\']([^"\']+)', fh.head.lstrip(b"\xef\xbb\xbf"))
    info["encoding"] = declared.group(1).decode("ascii") if declared else root.getroottree().docinfo.encoding
    for member_parent, index in inserts:
        for child in list(member_parent):
            kind = is_member_container(child)
            if kind == "one":
                member_parent.remove(child)
            elif kind == "many":
                for feature in list(child):
                    child.remove(feature)
        for parent, kind, container, feature in selected:
            if parent is not member_parent:
                continue
            if kind == "one":
                container.append(feature)
                member_parent.insert(index, container)
                index += 1
            else:
                container.append(feature)
    member_parent = inserts[0][0]

    prune_appearances(root, [f for _, _, _, f in selected], info["changes"])

    # fix counts on the collection(s) and drop server paging links
    kept = info["features_kept"]
    node = member_parent
    while node is not None:
        for attr in ("numberReturned", "numberOfFeatures"):
            if node.get(attr) is not None and node.get(attr) != str(kept):
                info["changes"].append(f"{local(node.tag)}@{attr}: {node.get(attr)} -> {kept}")
                node.set(attr, str(kept))
        for attr in ("next", "previous"):
            if node.get(attr) is not None:
                info["changes"].append(f"{local(node.tag)}@{attr} removed")
                del node.attrib[attr]
        node = node.getparent()
    xml = etree.tostring(root, xml_declaration=True, encoding="UTF-8")
    if info["encoding"] and info["encoding"].upper() not in ("UTF-8", "UTF8"):
        info["changes"].append(f"re-encoded from {info['encoding']} to UTF-8")
    info["changes"].append(f"kept {kept} of {info['features_seen']} features scanned")
    return xml, info


def open_source(src: Path, member: str | None):
    if member:
        z = zipfile.ZipFile(src)
        return z.open(member)
    return src.open("rb")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("src", type=Path)
    ap.add_argument("out", type=Path)
    ap.add_argument("--member")
    ap.add_argument("--rule", action="append", default=[])
    ap.add_argument("--max-scan-mb", type=float, default=0)
    ap.add_argument("--trim", action="append", default=[], metavar="NAME=N")
    args = ap.parse_args()
    rules = [Rule(r) for r in (args.rule or ["count=3"])]
    trim = {k: int(v) for k, _, v in (t.partition("=") for t in args.trim)}
    with open_source(args.src, args.member) as fh:
        xml, info = extract(fh, rules, int(args.max_scan_mb * 1e6), trim)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes(xml)
    print(json.dumps(info, ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
