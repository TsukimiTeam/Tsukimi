"""Build an offline, scope-tagged dependency inventory from the installed lock graphs."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
from urllib.parse import quote


ROOT = Path(__file__).resolve().parents[1]


def capture(command):
    executable = shutil.which(command[0])
    if executable is None:
        raise SystemExit(f"Missing build tool: {command[0]}")
    return json.loads(subprocess.check_output([executable, *command[1:]], cwd=ROOT, encoding="utf8"))


def cargo_packages(manifest, platform):
    graph = capture(["cargo", "+stable", "metadata", "--offline", "--locked", "--format-version", "1",
                     "--manifest-path", manifest, "--filter-platform", platform])
    packages = {item["id"]: item for item in graph["packages"]}
    nodes = {item["id"]: item["dependencies"] for item in graph["resolve"]["nodes"]}
    seen = set()
    pending = list(graph["workspace_members"])
    while pending:
        package_id = pending.pop()
        if package_id in seen:
            continue
        seen.add(package_id)
        pending.extend(nodes[package_id])
        package = packages[package_id]
        if package["source"] is not None:
            yield package["name"], package["version"], package["license"]


def frontend_packages():
    command = "pnpm.cmd" if os.name == "nt" and shutil.which("pnpm.cmd") else "pnpm"
    grouped = capture([command, "--filter", "@tsukimi/frontend", "licenses", "list", "--prod", "--json"])
    for packages in grouped.values():
        for package in packages:
            for version in package["versions"]:
                yield package["name"], version, package.get("license")


def inventory(platform):
    entries = {}

    def add(ecosystem, packages, scope):
        for name, version, license_text in packages:
            ref = f"pkg:{ecosystem}/{quote(name, safe='/')}@{quote(version, safe='')}"
            component = entries.setdefault(ref, {"type": "library", "bom-ref": ref, "purl": ref,
                                                  "name": name, "version": version, "properties": []})
            origin = {"name": "tsukimi:inventory:scope", "value": scope}
            if origin not in component["properties"]:
                component["properties"].append(origin)
            if license_text and license_text not in ("UNKNOWN", "UNLICENSED"):
                choice = {"expression": license_text} if ecosystem == "cargo" else {"license": {"name": license_text}}
                known = component.setdefault("licenses", [])
                if choice not in known:
                    known.append(choice)

    add("cargo", cargo_packages("Cargo.toml", platform), "cargo-workspace-build-graph")
    add("cargo", cargo_packages("apps/desktop/Cargo.toml", platform), "cargo-desktop-build-graph")
    add("npm", frontend_packages(), "frontend-production-dependencies")
    return {
        "bomFormat": "CycloneDX", "specVersion": "1.6", "version": 1,
        "metadata": {"component": {"type": "application", "bom-ref": "tsukimi", "name": "Tsukimi"},
                     "properties": [{"name": "tsukimi:inventory:target", "value": platform}]},
        "components": [entries[ref] for ref in sorted(entries)],
        "compositions": [{"aggregate": "incomplete", "assemblies": ["tsukimi"]}],
    }


def write_candidate_notice(path, bom):
    with path.open("x", encoding="utf8", newline="\n") as output:
        output.write("Tsukimi third-party dependency attribution — internal review only\n")
        output.write("Lock-graph metadata, not an approved distribution NOTICE. Verify original license texts and obligations before distribution.\n\n")
        for component in bom["components"]:
            scopes = ", ".join(item["value"] for item in component["properties"])
            licenses = "; ".join(item.get("expression") or item["license"]["name"] for item in component.get("licenses", []))
            output.write(f"{component['purl']} | {licenses or 'REVIEW REQUIRED'} | {scopes}\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--platform", required=True)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--notice", type=Path)
    args = parser.parse_args()
    bom = inventory(args.platform)
    with args.output.open("x", encoding="utf8", newline="\n") as output:
        json.dump(bom, output, indent=2, ensure_ascii=False)
        output.write("\n")
    if args.notice:
        write_candidate_notice(args.notice, bom)
    missing = sum("licenses" not in component for component in bom["components"])
    print(f"{len(bom['components'])} dependency components; {missing} without declared license metadata")
