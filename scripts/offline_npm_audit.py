"""Compare pnpm v9 registry pins with the public npm OSV dump; no network or extraction."""

import argparse
import hashlib
import json
from pathlib import Path
import re
from zipfile import ZipFile


VERSION = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?")


def semantic(text):
    found = VERSION.fullmatch(text)
    if not found:
        raise ValueError(f"Not a SemVer release: {text}")
    pre = found[4]
    order = ((2, ""),) if pre is None else tuple((0, int(part)) if part.isdecimal() else (1, part) for part in pre.split("."))
    return (*[int(value) for value in found.groups()[:3]], order)


def registry_pins(lockfile):
    lines = lockfile.read_text("utf8").splitlines()
    if not lines[0].startswith("lockfileVersion: '9."):
        raise ValueError("A pnpm v9 lockfile is required")
    start, end = lines.index("packages:"), lines.index("snapshots:")
    result = {}
    for line in lines[start + 1:end]:
        if not line.startswith("  ") or line.startswith("   "):
            continue
        name, version = line.strip().removesuffix(":").strip("\"'").rsplit("@", 1)
        semantic(version)
        result.setdefault(name, set()).add(version)
    if not result:
        raise ValueError("No npm pins found")
    return result


def interval_matches(version, events):
    lower = None
    active = False
    target = semantic(version)
    hit = False
    for event in events:
        field, value = next(iter(event.items()))
        if len(event) != 1:
            raise ValueError("Invalid OSV range event")
        if field == "introduced" and not active:
            active, lower = True, None if value == "0" else semantic(value)
        elif field in {"fixed", "last_affected", "limit"} and active:
            upper = semantic(value)
            hit |= (lower is None or target >= lower) and (target < upper or field == "last_affected" and target == upper)
            active = False
        else:
            raise ValueError("Unsupported or unsorted OSV range event")
    return hit or active and (lower is None or target >= lower)


def audit(lockfile, database):
    pins = registry_pins(lockfile)
    matches, unclassified = {}, set()
    reviewed = 0
    with ZipFile(database) as dump:
        entries = dump.infolist()
        if not 1 <= len(entries) <= 500_000 or sum(entry.file_size for entry in entries) > 1024 ** 3:
            raise ValueError("Unexpected OSV archive entry count")
        for entry in entries:
            if not entry.filename.endswith(".json") or entry.is_dir():
                continue
            if entry.file_size > 2 * 1024 * 1024:
                raise ValueError("OSV record exceeds its read limit")
            advisory = json.loads(dump.read(entry))
            if advisory.get("withdrawn"):
                continue
            reviewed += 1
            for impacted in advisory.get("affected", []):
                package = impacted.get("package", {})
                name = package.get("name")
                if package.get("ecosystem") != "npm" or name not in pins:
                    continue
                explicit = set(impacted.get("versions", []))
                ranges = impacted.get("ranges", [])
                for version in pins[name]:
                    key = (name, version, advisory["id"])
                    vulnerable = version in explicit
                    for interval in ranges:
                        try:
                            if interval["type"] not in {"SEMVER", "ECOSYSTEM"}:
                                raise ValueError("Unsupported OSV range type")
                            vulnerable |= interval_matches(version, interval["events"])
                        except (ValueError, KeyError, TypeError):
                            unclassified.add(key)
                    if vulnerable:
                        matches[key] = {"name": name, "version": version, "id": advisory["id"],
                                        "aliases": advisory.get("aliases", []), "summary": advisory.get("summary", ""),
                                        "severity": advisory.get("severity", []),
                                        "fixes": sorted({event["fixed"] for interval in ranges for event in interval.get("events", []) if "fixed" in event})}

    with database.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    return {"databaseSha256": digest, "reviewedAdvisories": reviewed, "lockedVersions": sum(map(len, pins.values())),
            "matches": [matches[key] for key in sorted(matches)], "unclassified": [list(key) for key in sorted(unclassified - matches.keys())]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lockfile", type=Path, required=True)
    parser.add_argument("--database", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--fail-on-findings", action="store_true")
    options = parser.parse_args()
    report = audit(options.lockfile, options.database)
    with options.output.open("x", encoding="utf8", newline="\n") as output:
        json.dump(report, output, ensure_ascii=False, indent=2)
        output.write("\n")
    print(f"{report['lockedVersions']} locked versions; {report['reviewedAdvisories']} advisories; {len(report['matches'])} matches; {len(report['unclassified'])} need manual range review")
    if options.fail_on_findings and (report["matches"] or report["unclassified"]):
        raise SystemExit(2)
