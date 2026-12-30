#!/usr/bin/env python3
"""fetch_fixtures.py - fetch the licensed corpus this lane is checked against.

The corpus is fetched, never vendored: nothing here is copied into the
repository, and `fixtures/` is ignored by git. What the repository keeps is
`fixtures/LICENSES.md`, which says where every file came from, under which
licence, with which attribution string, on which date, and with which
sha256. A reader of this repository can therefore run the fetch themselves
and check that they got the same bytes.

The declared set is small on purpose: four downloads, well under a
megabyte. Sources that are large, blocked, or not licence-clean are
*probed* (HEAD) and their outcome is recorded, so that the report can say
why a dataset is not in the corpus rather than quietly leaving it out.

Licence evidence is fetched too, and the licence line is quoted into the
manifest, so that the licence claim in LICENSES.md is not taken on trust
from this script.

Usage
    python3 tools/fetch_fixtures.py             fetch the corpus, write the manifest
    python3 tools/fetch_fixtures.py --offline   check what is already on disk

Stdlib only.  No cargo, no git remotes, no publishing.
"""

import argparse
import datetime
import hashlib
import io
import json
import os
import re
import sys
import urllib.error
import urllib.request
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
LANE = os.path.dirname(HERE)
FIXTURES = os.path.join(LANE, "fixtures")

USER_AGENT = "bvh-canon-lane/0.1 (research fetch)"
TIMEOUT = 60

# The declared corpus. Four downloads, well inside the declared budget of
# eight files and two megabytes.
CORPUS = [
    {
        "id": "accad_swagger",
        "url": "https://accad.osu.edu/sites/accad.osu.edu/files/swagger_BVH.ZIP",
        "kind": "zip",
        "member": "swagger.bvh",
        "dest": "accad_swagger.bvh",
        "license": "Creative Commons Attribution 3.0 Unported (CC BY 3.0)",
        "license_url": "https://accad.osu.edu/research/motion-lab/mocap-system-and-data",
        "attribution": (
            "Open Motion Project by ACCAD/The Ohio State University, licensed under a "
            "Creative Commons Attribution 3.0 Unported License."
        ),
        "note": "Motion capture from the ACCAD Open Motion Project.",
    },
    {
        "id": "accad_quickwalk",
        "url": "https://accad.osu.edu/sites/accad.osu.edu/files/quickwalk_BVH.ZIP",
        "kind": "zip",
        "member": "eric1.bvh",
        "dest": "accad_quickwalk.bvh",
        "license": "Creative Commons Attribution 3.0 Unported (CC BY 3.0)",
        "license_url": "https://accad.osu.edu/research/motion-lab/mocap-system-and-data",
        "attribution": (
            "Open Motion Project by ACCAD/The Ohio State University, licensed under a "
            "Creative Commons Attribution 3.0 Unported License."
        ),
        "note": "A second ACCAD capture, with a different frame rate and channel layout.",
    },
    {
        "id": "bvh_anim_test_simple",
        "url": "https://raw.githubusercontent.com/burtonageo/bvh_anim/master/data/test_simple.bvh",
        "kind": "file",
        "dest": "bvh_anim_test_simple.bvh",
        "license": "MIT",
        "license_url": "https://api.github.com/repos/burtonageo/bvh_anim",
        "attribution": (
            "test_simple.bvh from the bvh_anim repository by George Burton, MIT licensed."
        ),
        "note": "A synthetic fixture authored in the repository that carries it.",
    },
    {
        "id": "polysmelt_scale_channels",
        "url": (
            "https://raw.githubusercontent.com/Azazel-Labs/polysmelt/main/tests/corpus/"
            "bvh/scale_channels/scale_channels.bvh"
        ),
        "kind": "file",
        "dest": "polysmelt_scale_channels.bvh",
        "license": "MIT No Attribution",
        "license_url": "https://raw.githubusercontent.com/Azazel-Labs/polysmelt/main/LICENSE",
        "attribution": (
            "scale_channels.bvh from the polysmelt repository by Azazel Labs LLC, "
            "MIT No Attribution."
        ),
        "note": "The only corpus file with more than three channels on a joint.",
    },
]

# Sources that are checked but not downloaded, each with the reason.
PROBES = [
    {
        "id": "100style",
        "url": "https://zenodo.org/api/records/8127870/files/100STYLE.zip/content",
        "reason": "licence-clean (CC BY 4.0) but 1.47 GB, outside the declared corpus budget",
    },
    {
        "id": "sfu_nus",
        "url": "https://mocap.cs.sfu.ca/nusmocap/0005_Walking001.bvh",
        "reason": "free for research only; not a redistribution grant",
    },
    {
        "id": "threejs_pirouette",
        "url": "https://raw.githubusercontent.com/mrdoob/three.js/dev/examples/models/bvh/pirouette.bvh",
        "reason": "CMU-derived example; the licence chain of the example asset is incomplete",
    },
    {
        "id": "cmu_live",
        "url": "https://mocap.cs.cmu.edu/",
        "reason": "the live host did not answer on the fetch date",
    },
]

# Licence evidence: fetched so that the licence line is quoted, not assumed.
EVIDENCE = [
    {
        "id": "accad_licence",
        "url": "https://accad.osu.edu/research/motion-lab/mocap-system-and-data",
        "look_for": "is licensed under a Creative Commons Attribution",
    },
    {
        "id": "polysmelt_licence",
        "url": "https://raw.githubusercontent.com/Azazel-Labs/polysmelt/main/LICENSE",
        "look_for": "MIT No Attribution",
    },
    {
        "id": "bvh_anim_licence",
        "url": "https://raw.githubusercontent.com/burtonageo/bvh_anim/master/Cargo.toml",
        "look_for": "license",
    },
]

BUDGET_FILES = 8
BUDGET_BYTES = 2 * 1024 * 1024


def now():
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d")


def request(url, method="GET"):
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT}, method=method)
    try:
        with urllib.request.urlopen(req, timeout=TIMEOUT) as response:
            return response, response.read()
    except urllib.error.HTTPError as error:
        return error, error.read()
    except Exception as error:  # noqa: BLE001 - the outcome is the record
        return error, b""


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def probe(url):
    """Check a URL without downloading its body."""
    response, _ = request(url, method="HEAD")
    outcome = {
        "url": url,
        "status": getattr(response, "status", None) or getattr(response, "code", None),
        "checked": now(),
    }
    headers = getattr(response, "headers", {})
    if headers:
        outcome["content_length"] = headers.get("Content-Length")
        outcome["content_type"] = headers.get("Content-Type")
    if outcome["status"] is None:
        outcome["error"] = str(response)
    return outcome


def fetch_entry(entry, report):
    """Fetch one corpus entry and write it into fixtures/."""
    record = {
        "id": entry["id"],
        "url": entry["url"],
        "license": entry["license"],
        "license_url": entry["license_url"],
        "attribution": entry["attribution"],
        "note": entry["note"],
        "fetched": now(),
    }
    response, body = request(entry["url"])
    record["status"] = getattr(response, "status", None) or getattr(response, "code", None)
    headers = getattr(response, "headers", {})
    if headers:
        record["content_type"] = headers.get("Content-Type")
        record["content_length"] = headers.get("Content-Length")
    if record["status"] != 200:
        record["available"] = False
        record["error"] = "HTTP %s" % record["status"]
        return record

    record["artifact_sha256"] = sha256(body)
    record["artifact_bytes"] = len(body)
    record["artifact_url"] = getattr(response, "url", entry["url"])

    if entry["kind"] == "zip":
        with zipfile.ZipFile(io.BytesIO(body)) as archive:
            member = entry["member"]
            names = archive.namelist()
            if member not in names:
                record["available"] = False
                record["error"] = "member %r not in %s" % (member, names)
                return record
            payload = archive.read(member)
            record["member"] = member
    else:
        payload = body

    dest = os.path.join(FIXTURES, entry["dest"])
    with open(dest, "wb") as handle:
        handle.write(payload)
    record["dest"] = entry["dest"]
    record["sha256"] = sha256(payload)
    record["bytes"] = len(payload)
    record["available"] = True
    return record


def fetch_evidence(entry, report):
    """Fetch a licence page and quote the licence line out of it."""
    record = {"id": entry["id"], "url": entry["url"], "checked": now()}
    response, body = request(entry["url"])
    record["status"] = getattr(response, "status", None) or getattr(response, "code", None)
    text = body.decode("utf-8", "replace")
    plain = re.sub(r"<[^>]*>", " ", text)
    plain = re.sub(r"\s+", " ", plain)
    quote = ""
    at = plain.find(entry["look_for"])
    if at >= 0:
        quote = plain[max(0, at - 120):at + 220].strip()
    record["quote"] = quote[:400]
    record["found"] = bool(quote)
    return record


def write_licenses(manifest):
    """Write fixtures/LICENSES.md."""
    lines = []
    lines.append("# Corpus licences")
    lines.append("")
    lines.append(
        "The corpus is fetched, not vendored. Every file listed below was "
        "downloaded by tools/fetch_fixtures.py from the URL below it, and the "
        "sha256 is the hash of the bytes as they were fetched."
    )
    lines.append("")
    lines.append("Fetch date of this record: %s" % manifest["fetched"])
    lines.append("")
    lines.append("## Fetched files")
    lines.append("")
    lines.append("| file | source URL | licence | attribution | sha256 | bytes |")
    lines.append("|---|---|---|---|---|---|")
    for entry in manifest["corpus"]:
        if not entry.get("available"):
            continue
        lines.append(
            "| %s | %s | %s | %s | %s | %d |"
            % (
                entry["dest"],
                entry["url"],
                entry["license"],
                entry["attribution"],
                entry["sha256"],
                entry["bytes"],
            )
        )
    lines.append("")
    lines.append("## Licence evidence")
    lines.append("")
    for entry in manifest["evidence"]:
        lines.append("- %s - %s - HTTP %s" % (entry["id"], entry["url"], entry.get("status")))
        if entry.get("found"):
            lines.append("  - quoted: %s" % entry.get("quote", ""))
    lines.append("")
    lines.append("## Sources checked and not used")
    lines.append("")
    lines.append("| source | URL | HTTP | why it is not in the corpus |")
    lines.append("|---|---|---|---|")
    for entry in manifest["probes"]:
        lines.append(
            "| %s | %s | %s | %s |"
            % (entry["id"], entry["url"], entry.get("status"), entry["reason"])
        )
    lines.append("")
    lines.append("## Hand-written synthetic files")
    lines.append("")
    lines.append(
        "fixtures/synthetic/ holds files written for this lane. They are ours, "
        "carry no third-party licence, and exist to cover the cases the "
        "fetched corpus does not: a joint with more than three channels, a "
        "hierarchy eight joints deep, a second unit scale, a joint without a "
        "channel declaration, a keyword in the wrong case, a channel name "
        "outside the table, a truncated file, a control byte, and a name that "
        "is not ASCII."
    )
    lines.append("")
    with open(os.path.join(FIXTURES, "LICENSES.md"), "w", encoding="utf-8") as handle:
        handle.write("\n".join(lines))


def main(argv=None):
    parser = argparse.ArgumentParser(description="fetch the licensed corpus")
    parser.add_argument("--offline", action="store_true", help="check what is on disk")
    args = parser.parse_args(argv)

    os.makedirs(FIXTURES, exist_ok=True)

    if args.offline:
        manifest_path = os.path.join(FIXTURES, "MANIFEST.json")
        if not os.path.exists(manifest_path):
            print("no manifest; run without --offline first")
            return 1
        with open(manifest_path, encoding="utf-8") as handle:
            manifest = json.load(handle)
        bad = 0
        for entry in manifest["corpus"]:
            if not entry.get("available"):
                continue
            path = os.path.join(FIXTURES, entry["dest"])
            if not os.path.exists(path):
                print("missing %s" % entry["dest"])
                bad += 1
                continue
            with open(path, "rb") as handle:
                digest = sha256(handle.read())
            if digest != entry["sha256"]:
                print("changed %s" % entry["dest"])
                bad += 1
        print("checked %d files, %d problems" % (len(manifest["corpus"]), bad))
        return 1 if bad else 0

    corpus = []
    for entry in CORPUS:
        corpus.append(fetch_entry(entry, corpus))
    evidence = []
    for entry in EVIDENCE:
        evidence.append(fetch_evidence(entry, evidence))
    probes = []
    for entry in PROBES:
        record = dict(entry)
        record.update(probe(entry["url"]))
        probes.append(record)

    downloaded = [e for e in corpus if e.get("available")]
    total_bytes = sum(e["artifact_bytes"] for e in downloaded)
    if len(downloaded) > BUDGET_FILES or total_bytes > BUDGET_BYTES:
        print(
            "budget exceeded: %d files, %d bytes (limit %d files, %d bytes)"
            % (len(downloaded), total_bytes, BUDGET_FILES, BUDGET_BYTES)
        )
        return 1

    manifest = {
        "fetched": now(),
        "budget": {"files": BUDGET_FILES, "bytes": BUDGET_BYTES},
        "downloaded_files": len(downloaded),
        "downloaded_bytes": total_bytes,
        "corpus": corpus,
        "evidence": evidence,
        "probes": probes,
    }
    with open(os.path.join(FIXTURES, "MANIFEST.json"), "w", encoding="utf-8") as handle:
        json.dump(manifest, handle, indent=2, sort_keys=True)
        handle.write("\n")
    write_licenses(manifest)

    for entry in corpus:
        if entry.get("available"):
            print("ok    %-28s %9d bytes  %s" % (entry["dest"], entry["bytes"], entry["sha256"][:16]))
        else:
            print("FAIL  %-28s %s" % (entry["dest"], entry.get("error")))
    for entry in probes:
        print("probe %-28s HTTP %s  %s" % (entry["id"], entry.get("status"), entry["reason"]))
    print(
        "downloaded %d files, %d bytes of a %d file / %d byte budget"
        % (len(downloaded), total_bytes, BUDGET_FILES, BUDGET_BYTES)
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
