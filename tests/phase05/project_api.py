"""Exercise production project tasks on Windows IPC, without starting a framework or plugin."""

import argparse
import base64
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import secrets
import shutil
import stat
import subprocess
import tempfile
import time


ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("phase03_acceptance", ROOT / "tests/phase03/e2e.py")
PHASE03 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PHASE03)
Client, Local = PHASE03.Client, PHASE03.Local
check, outcome, owned, ready = PHASE03.check, PHASE03.outcome, PHASE03.owned, PHASE03.ready
terminal, digest = PHASE03.PREVIOUS.terminal, PHASE03.PREVIOUS.digest
INTEGRITY = "41Cifkg6e8TylSpdtTpeLVMqvSBEVzTttHvERD741+pnZ8ANv0004MRL43QKPDlK9cGvNp6NZWZUBlbGXYxxng=="
MODE = {"mode": "offline"}
PLUGIN_PACKAGE = "plugins/independent"
CONFIRMED = {"confirmed": True}


def load(path):
    return json.loads(path.read_text("utf8"))


def manifest(path, name, marker):
    path.mkdir(parents=True, exist_ok=True)
    check(not any(char in str(marker) for char in '"%!\r\n'), "Unexpected characters in the private script marker path")
    write_marker = f'echo unauthorized > "{marker}"'
    (path / "package.json").write_text(json.dumps({
        "name": name, "version": "1.0.0", "packageManager": "pnpm@10.32.1",
        "engines": {"node": ">=24 <25"}, "dependencies": {"is-number": "7.0.0"},
        "scripts": {"preinstall": write_marker, "postinstall": write_marker},
    }), encoding="utf8")


def lock(path, packages):
    importers = "".join(f"  {package}:\n    dependencies:\n      is-number:\n        specifier: 7.0.0\n"
                        "        version: 7.0.0\n" for package in packages)
    (path / "pnpm-lock.yaml").write_text(
        "lockfileVersion: '9.0'\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\n"
        f"importers:\n{importers}packages:\n  is-number@7.0.0:\n    resolution: {{integrity: sha512-{INTEGRITY}}}\n"
        "snapshots:\n  is-number@7.0.0: {}\n", encoding="utf8")


def make_projects(base, source):
    check(load(source / "source-pins.json") == load(ROOT / "docs/evidence/phase-00/framework-source-pins.json"),
          "The source cache pins differ from the recorded upstream pins")
    trss = source / "trss"
    pins = load(ROOT / "packages/manager-bridge/framework-pins.json")["trss"]
    for relative, sha256 in pins["files"].items():
        check(digest(trss / relative) == sha256, "The recorded TRSS loader source changed")
    check(load(trss / "package.json")["name"] == "trss-yunzai", "Not the selected framework source")

    root, workspace, plugin = base / "依赖 root", base / "依赖 workspace", base / "真实插件 source"
    marker = base / "forbidden-lifecycle-marker.txt"
    for project in (root, workspace):
        manifest(project, "trss-yunzai", marker)
        shutil.copyfile(trss / "app.js", project / "app.js")
    lock(root, ["."])
    manifest(workspace / "members/widget", "phase05-workspace-widget", marker)
    (workspace / "pnpm-workspace.yaml").write_text("packages:\n  - 'members/*'\n", encoding="utf8")
    lock(workspace, [".", "members/widget"])
    manifest(workspace / PLUGIN_PACKAGE, "phase05-independent-package", marker)
    lock(workspace / PLUGIN_PACKAGE, ["."])
    outcome("dependency_projects", actual_source_commit=pins["commit"], dependency_metadata_fixture=True,
            framework_processes_started=False)
    return root, workspace, plugin, marker


def import_instance(local, project, runtime_ids):
    inspected = PHASE03.task(local, "instances/import", {**CONFIRMED, "name": project.name,
                            "projectPath": str(project), "gitRuntimeId": runtime_ids["git"]})["result"]
    check(inspected["inspection"]["provider"] == "trss", "Registration did not recognize the selected source")
    route = "instances/" + inspected["instanceId"]
    local.request("PUT", route + "/bindings", {"bindings": [
        {"provider": provider, "runtimeId": runtime_ids[provider]} for provider in ("node", "pnpm", "git")
    ]})
    return route


def submit(local, route, body, kind, error=None, key=None):
    accepted = local.request("POST", route, body, status=202, key=key)
    check(set(accepted) == {"taskId"}, "Project mutation failed to return only an asynchronous task identifier")
    current, stages = terminal(local, accepted["taskId"], timeout=90)
    check(current["id"] == accepted["taskId"] and current["kind"] == "instance." + kind,
          "Project task identity or kind changed")
    if error:
        check(current["state"] == "failed" and current["result"] is None and current["error"]["code"] == error,
              f"{kind} did not fail with {error}: state={current['state']}; error={current['error']}")
        outcome("project_task_error", kind=kind, code=error)
    else:
        check(current["state"] == "succeeded" and current["error"] is None and current["result"] is not None,
              f"{kind} did not succeed: state={current['state']}; error={current['error']}; stages={stages}")
    return current


def capture(captures, name, value):
    captures.setdefault(name, []).append(value)
    return value


def dependency_plan(local, route, path, scope, packages, runtime_ids, captures, body):
    current = submit(local, route + "/dependencies/plan", body, "dependencyPlan")
    result = capture(captures, "DependencyChangePlan", current["result"])
    review = result["review"]
    lifecycle = [f"{package}:{script}" for package in packages for script in ("preinstall", "postinstall")]
    check(result["planId"] == current["id"] and result["expiresAt"] > current["createdAt"], "Wrong stored review identity")
    check(result["runtimeIds"] == {item: runtime_ids[item] for item in ("node", "pnpm")}, "Wrong runtime bindings")
    check(review["scope"] == scope and review["packages"] == packages and review["registryPackages"] == 1,
          "Plan reviewed a different dependency scope")
    check(review["mode"] == body["mode"] and review["packagePath"] == body.get("packagePath"), "Plan changed requested mode or path")
    check(review["lockfileSha256"] == digest(path / "pnpm-lock.yaml") and sorted(review["lifecycleScripts"]) == sorted(lifecycle),
          "Review omitted the actual lock digest or script names")
    check(review["packageManager"] == "pnpm@10.32.1" and review["nodeVersion"] == "24.14.1", "Plan changed package pins")
    return current


def approval(plan):
    return {**CONFIRMED, "planId": plan["id"]}


def dependency_apply(local, route, plan, installed_path, captures, reused=False, key=None):
    current = submit(local, route + "/dependencies/apply", approval(plan), "dependencyApply", key=key)
    result = capture(captures, "DependencyInstallReceipt", current["result"])
    review = plan["result"]["review"]
    check(result == {"planRevision": review["revision"], "lockfileSha256": review["lockfileSha256"],
                     "installedPaths": [installed_path], "scriptsExecuted": False, "reused": reused},
          "Install receipt did not match the approved plan and actual scope")
    return current


def node_probe(base, node, path, modules):
    probe = base / "require-check.cjs"
    if not probe.exists():
        probe.write_text('const { createRequire } = require("node:module");\n'
                         'const resolve = createRequire(process.argv[2]);\n'
                         'const isNumber = resolve("is-number");\n'
                         'console.log(JSON.stringify({ path: resolve.resolve("is-number"), node: process.version,\n'
                         '  result: [isNumber("42"), isNumber("NaN")] }));\n', encoding="utf8")
    environment = {key: os.environ[key] for key in ("SystemRoot", "WINDIR", "TEMP", "TMP") if key in os.environ}
    result = subprocess.run([node, probe, path / "package.json"], cwd=path, env=environment,
                            stdin=subprocess.DEVNULL, capture_output=True, text=True, encoding="utf8", timeout=12, check=True)
    observed = json.loads(result.stdout)
    check(observed["node"] == "v24.14.1" and observed["result"] == [True, False]
          and Path(observed["path"]).samefile(modules / "is-number/index.js"), "Managed Node loaded an unexpected module")
    check(load(modules / "is-number/package.json")["version"] == "7.0.0", "Installed package did not match frozen version")


def plugin_flow(local, web, source, project, runtime_ids, captures):
    PHASE03.copy_source(source / "trss", project)
    route = import_instance(local, project, runtime_ids)
    catalog = capture(captures, "PluginCatalog", web.request("GET", "plugins/catalog"))
    reviewed = next(item for item in catalog["items"] if item["id"] == "planet-plugin")
    source_pin = next(pin for pin in reviewed["versions"] if pin["commit"] == "cbc89caf859843489a5fe988c1fdec60cd809890")
    request = {"pluginId": reviewed["id"], "action": "install", "commit": source_pin["commit"]}
    previous = capture(captures, "PluginInventory", submit(local, route + "/plugins/scan", CONFIRMED, "pluginScan")["result"])
    check(not any(item["id"] == reviewed["id"] for item in previous["items"]), "The source already contains planet-plugin")
    plan = submit(local, route + "/plugins/plan", request, "pluginPlan")
    result = capture(captures, "PluginChangePlan", plan["result"])
    check(result["review"]["source"] == source_pin and result["runtimeIds"] == {"git": runtime_ids["git"]},
          "Plugin plan changed the catalog pin or Git binding")
    check(not (project / "plugins/planet-plugin").exists(), "Planning installed plugin code")
    installed = capture(captures, "PluginChangeReceipt", submit(local, route + "/plugins/apply", approval(plan), "pluginApply")["result"])
    check(installed["state"] == "enabled" and installed["commit"] == source_pin["commit"] and installed["scriptsExecuted"] is False,
          "Install receipt did not match the reviewed source")
    inventory = capture(captures, "PluginInventory", submit(local, route + "/plugins/scan", CONFIRMED, "pluginScan")["result"])
    actual = next(item for item in inventory["items"] if item["id"] == reviewed["id"])
    check(actual["commit"] == source_pin["commit"] and actual["managed"] and actual["dirty"] is False,
          "Verified plugin source is missing or dirty")
    check(actual["runtimeState"] == "not_observed" and not inventory["bridgeFresh"],
          f"Plugin disk presence must not imply runtime loading: {actual['runtimeState']}; fresh={inventory['bridgeFresh']}")
    test_data = project / actual["path"] / "phase05-private-data.txt"
    test_data.write_text("private test data", encoding="utf8")
    for action, state in (("disable", "disabled"), ("enable", "enabled"), ("uninstall", "uninstalled")):
        current = submit(local, route + "/plugins/plan", {"pluginId": reviewed["id"], "action": action}, "pluginPlan")
        capture(captures, "PluginChangePlan", current["result"])
        receipt = capture(captures, "PluginChangeReceipt", submit(local, route + "/plugins/apply", approval(current), "pluginApply")["result"])
        check(receipt["state"] == state and receipt["scriptsExecuted"] is False
              and (project / receipt["path"] / test_data.name).read_text("utf8") == "private test data",
              "The plugin changed without preserving data")
    check(receipt["dataRetained"] and not (project / "plugins/planet-plugin").exists(), "Uninstall removed data or left a loader candidate")
    outcome("reviewed_plugin_api", commit=source_pin["commit"], install_disable_enable_uninstall=True,
            scripts_executed=False, data_retained=True, runtime_state=actual["runtimeState"])


def archive_bytes(archive):
    check(archive.is_file() and archive.stat().st_size == 3730, "Offline input must be the reviewed 3,730-byte npm archive")
    with archive.open("rb") as stream:
        content = stream.read(3731)
    expected = base64.b64decode(INTEGRITY, validate=True)
    check(len(content) == 3730 and hashlib.sha512(content).digest() == expected, "Offline archive does not match the published npm pin")
    return content


def seed_cache(root, content):
    cache = root / "cache/project-dependencies/archives"
    check(cache.is_dir(), "Offline miss did not initialize the production private cache")
    with (cache / (hashlib.sha512(content).hexdigest() + ".tgz")).open("xb") as destination:
        destination.write(content)


def run(args, base, captures):
    data = base / "私有 owner"
    root, workspace, plugin, marker = make_projects(base, args.framework_sources)
    members, independent = workspace / "members/widget", workspace / PLUGIN_PACKAGE
    reviewed = {path: digest(path) for project in (root, workspace, members, independent)
                for name in ("package.json", "pnpm-lock.yaml", "pnpm-workspace.yaml", "app.js") if (path := project / name).is_file()}
    first_log = base / "server.log"
    with owned(args.server, ["--data-dir", data, "--port", "0"], first_log) as owner:
        web = Client(ready(owner, first_log, timeout=60))
        local = Local(data)
        credential = secrets.token_urlsafe(26)
        web.request("POST", "auth/setup", {"token": (data / "bootstrap.secret").read_text().strip(), "password": credential})
        runtime_ids = PHASE03.install_runtimes(web, data, args.cache)
        installed_node = web.request("GET", "runtimes/" + runtime_ids["node"])
        catalog = web.request("GET", "runtimes/catalog")["items"]
        node_manifest = next(item for item in catalog if item["provider"] == "node")
        node_path = (data / installed_node["location"] / node_manifest["entrypoints"]["node"]).resolve(strict=True)
        check(data in node_path.parents, "Managed Node was resolved outside the private data root")
        root_api = import_instance(local, root, runtime_ids)
        workspace_api = import_instance(local, workspace, runtime_ids)

        local_caps = {item["id"]: item for item in local.request("GET", "capabilities")["items"]}
        web_caps = {item["id"]: item for item in web.request("GET", "capabilities")["items"]}
        for capability in ("dependencies.plan", "dependencies.apply", "plugins.scan", "plugins.lifecycle"):
            check(local_caps[capability]["status"] == "available" and web_caps[capability]["status"] == "unsupported",
                  "Local capability was missing or erroneously advertised to Web")
        for route, body in (("dependencies/plan", MODE), ("dependencies/apply", CONFIRMED),
                            ("plugins/scan", CONFIRMED), ("plugins/plan", {}), ("plugins/apply", CONFIRMED)):
            denial = web.request("POST", root_api + "/" + route, body, status=403, key=secrets.token_hex(16))
            check(denial["code"] == "LOCAL_AUTHORIZATION_REQUIRED", f"Unexpected Web authorization error: {denial['code']}")
        local.request("POST", root_api + "/dependencies/plan", {**MODE, "packagePath": "../escape"}, status=400)
        submit(local, workspace_api + "/dependencies/plan", {**MODE, "packagePath": "members/widget"},
               "dependencyPlan", "DEPENDENCY_SCOPE_UNSUPPORTED")

        offline = dependency_plan(local, root_api, root, "root", ["."], runtime_ids, captures, MODE)
        local.request("POST", root_api + "/dependencies/apply", {**approval(offline), "confirmed": False}, status=400)
        check(local.request("POST", workspace_api + "/dependencies/apply", approval(offline), status=409)["code"] == "PROJECT_PLAN_UNAVAILABLE",
              "Another instance accepted the reviewed plan")
        check(web.request("GET", "tasks/" + offline["id"], status=403)["code"] == "LOCAL_AUTHORIZATION_REQUIRED",
              "Web could read a private project task")
        submit(local, root_api + "/dependencies/apply", approval(offline), "dependencyApply", "DEPENDENCY_OFFLINE_MISS")
        check(not (root / "node_modules").exists(), "Offline miss modified project modules")

        package_file = root / "package.json"
        original = package_file.read_bytes()
        package_file.write_bytes(original + b"\n")
        submit(local, root_api + "/dependencies/apply", approval(offline), "dependencyApply", "DEPENDENCY_PLAN_CHANGED")
        package_file.write_bytes(original)

        if args.official_registry:
            reviewed_root = dependency_plan(local, root_api, root, "root", ["."], runtime_ids, captures, {"mode": "officialRegistry"})
        else:
            seed_cache(data, args.archive_snapshot)
            reviewed_root = offline
        root_receipt = dependency_apply(local, root_api, reviewed_root, "node_modules", captures)
        node_probe(base, node_path, root, root / "node_modules")
        outcome("frozen_root_api", mode=reviewed_root["result"]["review"]["mode"], package="is-number@7.0.0", executable="Node 24.14.1")

        workspace_plan = dependency_plan(local, workspace_api, workspace, "workspace", [".", "members/widget"], runtime_ids, captures, MODE)
        dependency_apply(local, workspace_api, workspace_plan, "node_modules", captures)
        check(not (members / "node_modules").exists(), "Workspace published unexpected member modules")
        node_probe(base, node_path, members, workspace / "node_modules")
        outcome("frozen_workspace_api", package="is-number@7.0.0", resolved_from_member=True, mode="offline")
        independent_plan = dependency_plan(local, workspace_api, independent, "plugin", [PLUGIN_PACKAGE], runtime_ids,
                                           captures, {**MODE, "packagePath": PLUGIN_PACKAGE})
        if args.plugin_github:
            plugin_flow(local, web, args.framework_sources, plugin, runtime_ids, captures)
        web_tasks = web.request("GET", "tasks?limit=50")["items"]
        check(not any(item["kind"].startswith("instance.") for item in web_tasks), "Web task listing leaked project tasks")
        outcome("local_project_authorization", web_mutations_denied=5, private_task_denied=True, capabilities_filtered=True)
        local.request("POST", "owner/shutdown", CONFIRMED)
        check(owner.wait(timeout=25) == 0, "First owner did not shut down normally")

    restart_log = base / "server-restart.log"
    with owned(args.server, ["--data-dir", data, "--port", "0"], restart_log) as new_owner:
        start = time.monotonic()
        ready(new_owner, restart_log, timeout=90)
        restart_seconds = round(time.monotonic() - start, 3)
        local = Local(data)
        check(local.request("GET", "tasks/" + root_receipt["id"]) == root_receipt, "Completed task receipt changed on owner reopen")
        check(local.request("GET", "tasks/" + independent_plan["id"]) == independent_plan, "Unexpired plan was lost on owner reopen")
        applied = dependency_apply(local, workspace_api, independent_plan, "plugins/independent/node_modules", captures, key="independent-apply")
        replay = local.request("POST", workspace_api + "/dependencies/apply", approval(independent_plan), status=202, key="independent-apply")
        check(replay["taskId"] == applied["id"], "Same request idempotency key submitted duplicate project work")
        dependency_apply(local, workspace_api, independent_plan, "plugins/independent/node_modules", captures, reused=True)
        node_probe(base, node_path, independent, independent / "node_modules")
        outcome("frozen_independent_api", package="is-number@7.0.0", mode="offline", persisted_plan=True,
                completed_receipt_unchanged=True, same_key_replay=True, new_task_reused=True,
                restart_ready_seconds=restart_seconds)
        sentinel = independent / "node_modules/phase05-private-user-data.txt"
        sentinel.write_text("not replaced", encoding="utf8")
        submit(local, workspace_api + "/dependencies/apply", approval(independent_plan), "dependencyApply", "DEPENDENCY_MODULES_EXIST")
        check(sentinel.read_text("utf8") == "not replaced", "A changed user directory was replaced on replay")
        check(all(digest(path) == old for path, old in reviewed.items()), "Project metadata or framework bytes changed")
        check(not marker.exists(), "A lifecycle script executed in the project or staging directory")
        check(not list((data / "cache/project-dependencies").glob("dep-*")), "A dependency task leaked its staging directory")
        outcome("frozen_publication_guards", scripts_executed=False, locks_and_metadata_unchanged=True,
                modified_modules_preserved=True, staging_cleaned=True)
        local.request("POST", "owner/shutdown", CONFIRMED)
        check(new_owner.wait(timeout=25) == 0, "Reopened owner did not shut down normally")


def cleanup(base, parent, identity):
    def readonly(function, filename, error):
        candidate = Path(filename)
        entry = candidate.lstat()
        check(base in candidate.resolve(strict=True).parents and not entry.st_file_attributes & 0x400,
              "Cleanup target escaped private directory")
        if not isinstance(error, PermissionError) or not stat.S_ISREG(entry.st_mode):
            raise error
        candidate.chmod(stat.S_IREAD | stat.S_IWRITE)
        function(filename)

    for attempt in range(40):
        check(base.parent == parent and base.name.startswith("月见 p05-") and base.resolve(strict=True) == base
              and not base.lstat().st_file_attributes & 0x400 and os.path.samestat(base.stat(), identity),
              "Unexpected private cleanup identity")
        try:
            shutil.rmtree(base, onexc=readonly)
            outcome("cleanup", only_private_test_tree_removed=not base.exists(), retries=attempt)
            return
        except PermissionError:
            if attempt == 39:
                raise
            time.sleep(0.3)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, required=True, help="Read-only audited Windows runtime archive cache")
    parser.add_argument("--framework-sources", type=Path, required=True, help="Read-only audited Phase 00 framework cache")
    parser.add_argument("--server", type=Path, default=ROOT / "target/debug/tsukimi-server.exe")
    parser.add_argument("--capture", type=Path, required=True, help="New JSON capture under this repository's Phase 05 or Phase 08 evidence directory")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--official-registry", action="store_true", help="Authorize one dependency archive from registry.npmjs.org")
    mode.add_argument("--offline-archive", type=Path, help="Seed only the private test cache with an audited npm tarball")
    parser.add_argument("--plugin-github", action="store_true", help="Authorize checkout from the reviewed planet-plugin GitHub repository")
    args = parser.parse_args()
    check(os.name == "nt", "This acceptance script validates the Windows production transport and publication")
    for field in ("cache", "framework_sources", "server", "offline_archive"):
        if (value := getattr(args, field)) is not None:
            setattr(args, field, value.resolve(strict=True))
    if args.offline_archive:
        args.archive_snapshot = archive_bytes(args.offline_archive)
    evidence = ROOT / "docs/evidence"
    check(args.capture.suffix == ".json" and args.capture.parent.resolve(strict=True) in {evidence / "phase-05", evidence / "phase-08"}
          and not args.capture.exists(), "Evidence path must be a new JSON file in a Phase 05 or Phase 08 evidence directory")
    parent = Path(tempfile.gettempdir()).resolve(strict=True)
    base = Path(tempfile.mkdtemp(prefix="月见 p05-", dir=parent)).resolve(strict=True)
    identity = base.stat()
    captures = {}
    try:
        run(args, base, captures)
    finally:
        cleanup(base, parent, identity)
    text = json.dumps(captures, ensure_ascii=True, indent=2) + "\n"
    check(str(base).lower().replace("\\", "\\\\") not in text.lower() and str(parent).lower().replace("\\", "\\\\") not in text.lower(),
          "Refusing to archive a local filesystem path")
    with args.capture.open("x", encoding="utf8") as output:
        output.write(text)
    outcome("capture", file=args.capture.name, actual_responses=sum(map(len, captures.values())), authentication_material_added=False)


if __name__ == "__main__":
    main()
