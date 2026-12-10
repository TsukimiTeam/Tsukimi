"""Assemble Windows candidate graph, upstream license texts and archive membership without network."""

import argparse
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tomllib
from urllib.parse import quote
from zipfile import ZipFile

from release_inventory import capture


ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-msvc"
EXES = {"desktop": "tsukimi-desktop.exe", "daemon": "tsukimi-daemon.exe", "server": "tsukimi-server.exe", "cli": "tsukimi.exe"}
LICENSE = re.compile(r"^(?:LICEN[CS]E|COPYING|COPYRIGHT|NOTICE|UNLICENSE)(?:[._-].*|$)|^(?:APACHE|MIT)-LICENSE$", re.I)
VC_REDIST = re.compile(r"^(?:msvcp|vcruntime|concrt|vcomp)\d", re.I)
FORMAT = "tsukimi-windows-x64-candidate-v1"
WEBVIEW_SDK_VERSION = "1.0.3800.47"
WEBVIEW_SDK_ARCHIVE = f"microsoft.web.webview2.{WEBVIEW_SDK_VERSION}.nupkg"
WEBVIEW_SDK_SHA256 = "56c9f26bdd07916a2d1949fb58a5c7e434dfa1173577dca879206050c4e718db"
WEBVIEW_LOADER_SHA256 = "89c6b872783b8f6c3cedbff618adb42082d455c615453ae10cfc753f1e8f25d8"
UPSTREAM_LICENSES = {
    ("selectors", "0.41.0"): ("mpl-2.0.txt", "66a3107d5ad6a058aab753eaac2047ccb2ed0e39465dd0fe5844da3e300d5172",
                               "https://raw.githubusercontent.com/spdx/license-list-data/v3.28.0/text/MPL-2.0.txt"),
    ("webview2-com", "0.39.1"): ("wv-com.txt", "0dcf41516e608bbcb6cdc5229feb7b86fe4a643b85e7df251133c93408fdac73",
                                  "https://raw.githubusercontent.com/wravery/webview2-rs/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE"),
    ("webview2-com-sys", "0.39.1"): ("wv-com.txt", "0dcf41516e608bbcb6cdc5229feb7b86fe4a643b85e7df251133c93408fdac73",
                                      "https://raw.githubusercontent.com/wravery/webview2-rs/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE"),
    ("webview2-com-macros", "0.8.1"): ("wv-macros.txt", "0dcf41516e608bbcb6cdc5229feb7b86fe4a643b85e7df251133c93408fdac73",
                                       "https://raw.githubusercontent.com/wravery/webview2-rs/dffa41a8a46d3f5565eefbff2de57d38d399f158/LICENSE"),
}

sys.path.insert(0, str(ROOT / "apps/desktop/scripts"))
from package_windows import checked_payloads
from stage_windows_nsis import TOOL_PINS, read_pinned

sys.path.insert(0, str(ROOT / "tests/phase01"))
from headless_deps import pe_imports


def require(condition, message):
    if not condition:
        raise ValueError(message)


def write_json(path, payload):
    with path.open("x", encoding="utf8", newline="\n") as stream:
        json.dump(payload, stream, ensure_ascii=False, indent=2, sort_keys=True)
        stream.write("\n")


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def regular(path, limit=256 << 20, *, single_link=True):
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode) and not getattr(info, "st_file_attributes", 0) & 0x400
            and (not single_link or info.st_nlink == 1) and 0 < info.st_size <= limit, f"Unsafe file: {path.name}")
    with path.open("rb") as stream:
        opened = os.fstat(stream.fileno())
        require((opened.st_dev, opened.st_ino, opened.st_size) == (info.st_dev, info.st_ino, info.st_size), "Input file changed")
        content = stream.read(limit + 1)
    require(len(content) == info.st_size, "Input size changed")
    return content

def package_ref(kind, name, version):
    return f"pkg:{kind}/{quote(name, safe='/')}@{quote(version, safe='')}"


class Inventory:
    def __init__(self):
        self.components = {}
        self.edges = {}
        self.licenses = {}
        self.bytes_by_digest = {}

    def component(self, ref, name, kind="library", version=None, license_id=None, scope=None, sha=None):
        node = self.components.setdefault(ref, {"bom-ref": ref, "type": kind, "name": name, "properties": []})
        self.edges.setdefault(ref, set())
        if ref.startswith("pkg:"):
            node["purl"] = ref
        if version:
            node["version"] = version
        if license_id:
            node["licenses"] = [{"expression": license_id}]
        if sha:
            node["hashes"] = [{"alg": "SHA-256", "content": sha}]
        if scope:
            item = {"name": "tsukimi:scope", "value": scope}
            if item not in node["properties"]:
                node["properties"].append(item)
        return ref

    def licensing(self, ref, declaration, entries):
        record = self.licenses.setdefault(ref, {"declared": declaration, "texts": []})
        for name, data in entries:
            digest = sha256(data)
            self.bytes_by_digest.setdefault(digest, data)
            caption = {"name": name, "sha256": digest}
            if caption not in record["texts"]:
                record["texts"].append(caption)


def license_entries(root, declared_file=None):
    files = {item for item in root.iterdir() if LICENSE.fullmatch(item.name) and item.is_file()}
    license_directory = root / "LICENSES"
    if license_directory.is_dir():
        require(license_directory.resolve(strict=True) == license_directory, "Linked license directory")
        files.update(item for item in license_directory.iterdir() if item.is_file())
    if declared_file:
        candidate = (root / declared_file).resolve(strict=True)
        require(candidate.is_relative_to(root), "License path escapes its package")
        files.add(candidate)
    for item in sorted(files):
        require(item.resolve(strict=True).is_relative_to(root), "License path escapes its package")
        yield item.relative_to(root).as_posix(), regular(item, 2 << 20, single_link=False)


def cargo_license_entries(package, directory, upstream):
    entries = list(license_entries(directory, package["license_file"]))
    item = UPSTREAM_LICENSES.get((package["name"], package["version"]))
    if not entries and item and upstream:
        name, expected, source = item
        data = regular(upstream / name, 64 << 10)
        require(sha256(data) == expected, f"Unverified upstream license: {name}")
        entries.append((source, data))
    return entries


def webview_loader(inventory, binding_ref, package, directory, upstream):
    require(package["version"] == "0.39.1" and upstream, "Unreviewed WebView2 loader or missing SDK archive")
    loader = regular(directory / "x64/WebView2LoaderStatic.lib", 16 << 20, single_link=False)
    require(sha256(loader) == WEBVIEW_LOADER_SHA256, "WebView2 loader does not match reviewed Microsoft SDK")
    archive = regular(upstream / WEBVIEW_SDK_ARCHIVE, 64 << 20)
    require(sha256(archive) == WEBVIEW_SDK_SHA256, "Unverified Microsoft WebView2 SDK archive")
    with ZipFile(BytesIO(archive)) as sdk:
        require(sdk.read("build/native/x64/WebView2LoaderStatic.lib") == loader, "SDK loader bytes differ from the Rust binding")
        original_license = sdk.read("LICENSE.txt")
    ref = inventory.component("native:webview2-loader", "Microsoft Edge WebView2 SDK loader", version=WEBVIEW_SDK_VERSION,
                              license_id="BSD-3-Clause", scope="statically linked SDK loader; browser runtime is separate", sha=WEBVIEW_LOADER_SHA256)
    inventory.licensing(ref, "BSD-3-Clause", [(f"{WEBVIEW_SDK_ARCHIVE}:LICENSE.txt", original_license)])
    inventory.edges[binding_ref].add(ref)


def selected_cargo_edges(text, packages, roots):
    """Use cargo tree's selected features, not metadata's optional resolve superset."""
    by_version = {}
    for ident, package in packages.items():
        by_version.setdefault((package['name'], package['version']), []).append(ident)
    stack, edges, found = [], {}, set()
    for line in text.splitlines():
        if not line.strip():
            continue
        match = re.fullmatch(r'(\d+)([A-Za-z0-9_-]+) v([^ ]+)(?: .*)?', line)
        require(match is not None, 'Unexpected cargo tree output')
        depth, name, version = int(match[1]), match[2], match[3]
        candidates = by_version.get((name, version), [])
        require(len(candidates) == 1, 'Ambiguous Cargo package identity; review source before packaging')
        ident = candidates[0]
        require(depth <= len(stack), 'Invalid Cargo dependency depth')
        stack = stack[:depth]
        if depth == 0:
            require(ident in roots, 'Unexpected Cargo build root')
            found.add(ident)
        else:
            edges.setdefault(stack[-1], set()).add(ident)
        edges.setdefault(ident, set())
        stack.append(ident)
    require(found == set(roots), 'Cargo tree did not describe every selected image')
    return edges


def cargo_graph(inventory, manifest, roles, upstream=None):
    graph = capture(["cargo", "metadata", "--offline", "--locked", "--format-version", "1",
                     "--manifest-path", manifest, "--filter-platform", TARGET])
    packages = {item["id"]: item for item in graph["packages"]}
    roots = {}
    for role, name in roles.items():
        root, = [entry for entry in graph['workspace_members'] if packages[entry]['name'] == name]
        roots[role] = root
    # Match the actual simultaneous build roots. metadata also exposes optional edges
    # enabled only by build/dev contexts, even after --filter-platform.
    command = [shutil.which('cargo'), 'tree', '--offline', '--locked',
               '--manifest-path', manifest, '--target', TARGET, '--edges', 'normal',
               '--prefix', 'depth', '--format', '{p}']
    for name in roles.values():
        command.extend(['-p', name])
    selected = subprocess.check_output(command, cwd=ROOT, encoding='utf8', timeout=120)
    edges = selected_cargo_edges(selected, packages, roots.values())
    refs = {}
    for role, name in roles.items():
        root = roots[role]
        todo, seen = [root], set()
        while todo:
            ident = todo.pop()
            if ident in seen:
                continue
            seen.add(ident)
            package = packages[ident]
            ref = package_ref("cargo", package["name"], package["version"])
            refs[ident] = ref
            external = package["source"] is not None
            inventory.component(ref, package["name"], "application" if ident == root else "library",
                                package["version"], package["license"], f"{role}:cargo-normal-closure")
            if external and ref not in inventory.licenses:
                directory = Path(package["manifest_path"]).parent.resolve(strict=True)
                inventory.licensing(ref, package["license"], cargo_license_entries(package, directory, upstream))
                if package["name"] == "webview2-com-sys":
                    webview_loader(inventory, ref, package, directory, upstream)
            todo.extend(edges[ident])
        for ident in seen:
            inventory.edges[refs[ident]].update(refs[dependency] for dependency in edges[ident])
        inventory.edges[f"image:{role}"].add(refs[root])
    return refs


def frontend(inventory, filename, version):
    record = json.loads(regular(filename, 4 << 20))
    require(record["format"] == 1, "Unexpected Vite output receipt")
    ref = inventory.component("asset:frontend", "Embedded Vue frontend", "application", version)
    known = {}
    for package in record["packages"]:
        directory = Path(package["root"]).resolve(strict=True)
        require(directory.is_relative_to(ROOT) and "node_modules" in directory.parts, "Frontend dependency is not from the workspace install")
        manifest = json.loads(regular(directory / "package.json", 2 << 20, single_link=False))
        name, package_version = package["name"], package["version"]
        require((name, package_version) == (manifest["name"], manifest["version"]), "Frontend receipt no longer matches installed package")
        declaration = manifest.get("license")
        library = inventory.component(package_ref("npm", name, package_version), name, version=package_version,
                                      license_id=declaration, scope="vite:rendered-module-or-css")
        inventory.licensing(library, declaration, license_entries(directory))
        known[f"{name}@{package_version}"] = library
    dist = ROOT / "apps/frontend/dist"
    by_name = {entry["name"]: entry for entry in record["assets"]}
    require(len(by_name) == len(record["assets"]), "Duplicate build output receipt")
    seen = set()
    for path in sorted(dist.rglob("*")):
        if path.is_dir():
            continue
        name = path.relative_to(dist).as_posix()
        require(re.fullmatch(r"(?:assets/)?[A-Za-z0-9_.-]+", name), "Unexpected frontend output path")
        digest = sha256(regular(path))
        if name in by_name:
            require(digest == by_name[name]["sha256"], "Frontend asset differs from build receipt")
            seen.add(name)
        else:
            public = dist.parent / "public" / name
            require(name == "index.html" or (public.is_file() and digest == sha256(regular(public))), "Unaccounted frontend output")
        asset = inventory.component(f"web:{name}", name, "file", sha=digest, scope="embedded")
        inventory.edges[ref].add(asset)
        inventory.edges[asset].update(known[key] for key in by_name.get(name, {}).get("packages", []))
    require(seen == set(by_name), "Missing frontend outputs")
    inventory.edges[ref].update(known[key] for key in record["stylePackages"])
    for role in ("desktop", "server"):
        inventory.edges.setdefault(f"image:{role}", set()).add(ref)


def native_components(inventory, arguments):
    registry = tomllib.loads((ROOT / "Cargo.lock").read_text("utf8"))
    sqlite_release, = [item["version"] for item in registry["package"] if item["name"] == "libsqlite3-sys"]
    wrapper_ref = package_ref("cargo", "libsqlite3-sys", sqlite_release)
    sqlite = inventory.component("native:sqlite", "SQLite amalgamation", version=arguments.sqlite_version, scope="statically linked C source")
    inventory.edges[wrapper_ref].add(sqlite)
    header = regular(arguments.sqlite_header, 2 << 20, single_link=False)
    dedication = header.split(b"*" * 73, 1)[0]
    require(b"The author disclaims copyright to this source code" in dedication
            and 0 < len(dedication) < 4096, "Expected the bundled SQLite dedication")
    inventory.licensing(sqlite, "Public domain (SQLite dedication)", [("sqlite3.h: dedication", dedication)])
    if arguments.system_vc_runtime:
        crt = inventory.component("os:msvc-crt", "Microsoft Visual C++ Redistributable x64", scope="separate Microsoft runtime prerequisite; not distributed")
        inventory.components[crt]["externalReferences"] = [{"type": "distribution", "url": "https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist"}]
    else:
        crt = inventory.component("native:msvc-crt", "Microsoft Visual C++ static CRT", version=arguments.msvc_version, scope="static CRT build profile")
        inventory.licensing(crt, "Microsoft Visual Studio redistribution terms; approval required", [])
    imports = {}
    for role, name in EXES.items():
        image = arguments.images / name
        dlls = sorted({item.lower() for item in pe_imports(image)})
        require(dlls and any(VC_REDIST.search(item) for item in dlls) == arguments.system_vc_runtime,
                f"PE imports do not match the selected CRT profile: {name}")
        require(b"TSUKIMI_R3_TEST_FEED" not in regular(image), f"Trial channel is not a candidate input: {name}")
        imports[role] = dlls
        inventory.edges[f"image:{role}"].add(crt)
        for dll in dlls:
            ref = inventory.component(f"os:{dll.lower()}", dll, scope="Windows inbox import; not distributed")
            inventory.edges[f"image:{role}"].add(ref)
    webview = inventory.component("os:webview2", "Microsoft Edge WebView2 Evergreen Runtime", scope="separate runtime prerequisite; not distributed")
    inventory.edges["image:desktop"].add(webview)
    for manifest in json.loads((ROOT / "manifests/runtimes/reviewed-manifests.json").read_text("utf8"))["manifests"]:
        ref = inventory.component(f"download:{manifest['id']}", manifest["provider"], version=manifest["version"],
                                  sha=manifest["integrity"]["sha256"], scope="separate signed-catalog download; not distributed")
        inventory.components[ref]["scope"] = "excluded"
        inventory.components[ref]["externalReferences"] = [{"type": "distribution", "url": manifest["source"]}]
    return imports


def collect(arguments):
    inventory = Inventory()
    version = tomllib.loads((ROOT / "Cargo.toml").read_text("utf8"))["workspace"]["package"]["version"]
    for role, name in EXES.items():
        data = regular(arguments.images / name)
        inventory.component(f"image:{role}", name, "file", version, scope="Windows x64 candidate", sha=sha256(data))
    cargo_graph(inventory, "Cargo.toml", {"daemon": "tsukimi-daemon", "server": "tsukimi-server", "cli": "tsukimi-cli"}, arguments.upstream_licenses)
    cargo_graph(inventory, "apps/desktop/Cargo.toml", {"desktop": "tsukimi-desktop"}, arguments.upstream_licenses)
    frontend(inventory, arguments.web_index, version)
    imports = native_components(inventory, arguments)
    for name, ref, declaration in [("nsis-3.13.zip", "tool:nsis", "zlib/libpng, bzip2 and CPL-1.0 with exception; see COPYING"),
                                   ("nsis_tauri_utils.zip", "tool:nsis-tauri-utils", "MIT OR Apache-2.0")]:
        archive = read_pinned(arguments.tools, name)
        inventory.component(ref, name, sha=TOOL_PINS[name], scope="installer stub or installer module")
        with ZipFile(BytesIO(archive)) as source:
            entries = [(entry.filename, source.read(entry)) for entry in source.infolist()
                       if LICENSE.fullmatch(Path(entry.filename).name) and entry.file_size <= 2 << 20 and not entry.is_dir()]
        require(entries, "Installer tooling is missing original license materials")
        inventory.licensing(ref, declaration, entries)
    arguments.output.mkdir(exist_ok=False)
    write_json(arguments.output / "components.json", {"format": FORMAT, "version": version, "components": inventory.components,
               "dependencies": {key: sorted(value) for key, value in inventory.edges.items()}, "directPeImports": imports})
    write_json(arguments.output / "license-manifest.json", inventory.licenses)
    with (arguments.output / "NOTICE.txt").open("x", encoding="utf8", newline="\n") as notice:
        notice.write("Tsukimi Windows x64 — Third-Party Notices\n\nRelease readiness is recorded separately from this component inventory.\n")
        notice.write("The inventory covers the paired Windows app, standalone Server and CLI, embedded UI and installer materials.\n")
        notice.write("The exact upstream files follow in THIRD-PARTY-LICENSES.txt. No component grants rights to Tsukimi itself.\n")
        notice.write("Downloadable runtimes, WebView2 and user projects are not in this package.\n\n")
        notice.write("MPL-2.0 source for selectors 0.41.0: https://crates.io/crates/selectors/0.41.0\n\n")
        for ref, record in sorted(inventory.licenses.items()):
            notice.write(f"{ref} | {record['declared'] or 'UNRESOLVED'}\n")
            notice.writelines(f"  {text['sha256']}  {text['name']}\n" for text in record["texts"])
    with (arguments.output / "THIRD-PARTY-LICENSES.txt").open("xb") as output:
        for digest, data in sorted(inventory.bytes_by_digest.items()):
            output.write(f"\n===== SHA-256 {digest} =====\n".encode())
            output.write(data)
            output.write(b"\n")
    missing = sorted(ref for ref, record in inventory.licenses.items() if not record["texts"])
    print(json.dumps({"components": len(inventory.components), "licenseMaterials": len(inventory.bytes_by_digest), "missingOriginalText": missing}))
    require(not missing, "Original third-party license texts are missing; complete the inventory before packaging")


def finish(arguments):
    report = json.loads(regular(arguments.evidence / "components.json", 8 << 20))
    require(report["format"] == FORMAT, "Wrong candidate inventory format")
    version = report["version"]
    components, graph = report["components"], report["dependencies"]
    def add_file(ref, name, data):
        components[ref] = {"bom-ref": ref, "name": name, "type": "file", "hashes": [{"alg": "SHA-256", "content": sha256(data)}]}
        graph[ref] = []

    expected = {EXES[role]: (f"image:{role}", components[f"image:{role}"]["hashes"][0]["content"]) for role in ("desktop", "daemon")}
    require(bool(arguments.installer) == bool(arguments.expanded), "Installer and extracted evidence must be supplied together")
    archives = [("portable", arguments.portable)]
    if arguments.installer:
        archives.append(("nsis", arguments.installer))
    else:
        for ref in ("tool:nsis", "tool:nsis-tauri-utils"):
            components[ref]["scope"] = "excluded"
    for kind, archive in archives:
        ref = f"archive:{kind}"
        add_file(ref, archive.name, regular(archive))
        found = set()
        if kind == "portable":
            files = checked_payloads(archive).items()
        else:
            directory = arguments.expanded.resolve(strict=True)
            files = [(path.relative_to(directory).as_posix(), regular(path)) for path in sorted(directory.rglob("*")) if not path.is_dir()]
            require(1 <= len(files) <= 64, "Unexpected NSIS member count")
            graph[ref].extend(["tool:nsis", "tool:nsis-tauri-utils"])
        for name, content in files:
            leaf = Path(name).name
            if leaf in expected:
                peg, digest = expected[leaf]
                require(leaf not in found and sha256(content) == digest, f"Unexpected {kind} binary payload")
                graph[ref].append(peg)
                found.add(leaf)
            else:
                peg = f"payload:{kind}:{name}"
                add_file(peg, name, content)
                graph[ref].append(peg)
        require(found == set(expected), f"Missing {kind} binary payload")
        for license_name in ("NOTICE.txt", "THIRD-PARTY-LICENSES.txt"):
            digest = sha256(regular(arguments.evidence / license_name))
            require(any(components[node]["name"] == license_name and components[node]["hashes"][0]["content"] == digest
                        for node in graph[ref]), f"Missing verified {kind} licensing resource")
    root = "tsukimi:windows-x64"
    graph[root] = [f"archive:{kind}" for kind, _ in archives] + ["image:server", "image:cli"]
    installer_evidence = "built-and-checked" if arguments.installer else "not-built"
    write_json(arguments.output, {"bomFormat": "CycloneDX", "specVersion": "1.6", "version": 1,
               "metadata": {"component": {"bom-ref": root, "type": "application", "name": "Tsukimi", "version": version},
                            "properties": [{"name": "tsukimi:build-target", "value": TARGET},
                                           {"name": "tsukimi:installer-evidence", "value": installer_evidence},
                                           {"name": "tsukimi:evidence", "value": "Cargo normal closure, emitted frontend modules and archive members; system runtime is external"}]},
               "components": [components[key] for key in sorted(components)],
               "dependencies": [{"ref": key, "dependsOn": sorted(set(value))} for key, value in sorted(graph.items())]})
    print(json.dumps({"components": len(components), "dependencyRows": len(graph), "containsInstallerPayload": bool(arguments.installer)}))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    prepare = commands.add_parser("collect")
    for option in ("images", "web-index", "tools", "output"):
        prepare.add_argument(f"--{option}", type=Path, required=True)
    prepare.add_argument("--sqlite-version", required=True)
    prepare.add_argument("--sqlite-header", required=True, type=Path)
    prepare.add_argument("--upstream-licenses", type=Path)
    prepare.add_argument("--msvc-version", required=True)
    prepare.add_argument("--system-vc-runtime", action="store_true")
    verify = commands.add_parser("verify-frontend")
    verify.add_argument("--web-index", type=Path, required=True)
    complete = commands.add_parser("finish")
    for option in ("evidence", "portable", "output"):
        complete.add_argument(f"--{option}", type=Path, required=True)
    complete.add_argument("--installer", type=Path)
    complete.add_argument("--expanded", type=Path)
    args = parser.parse_args()
    if args.action == "verify-frontend":
        frontend(Inventory(), args.web_index, None)
        print("Verified frontend byte inventory")
    else:
        (collect if args.action == "collect" else finish)(args)
