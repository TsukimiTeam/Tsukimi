"""Exercise production local IPC, Rust owner, and verified Guoba support callbacks without accounts or Guoba Web."""

import argparse
from contextlib import closing
import importlib.util
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import sqlite3
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("phase03", ROOT / "tests/phase03/e2e.py")
PHASE03 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PHASE03)
check, outcome, owned, ready, Client, Local, task, wait_for = [getattr(PHASE03, name) for name in
    ("check", "outcome", "owned", "ready", "Client", "Local", "task", "wait_for")]
digest = PHASE03.PREVIOUS.digest


def load(path):
    return json.loads(path.read_text("utf8"))


def verify_receipt_failure(root, local, api, plugin, state, current):
    note = "phase08 receipt fault fixture"
    with closing(sqlite3.connect(root / "state/manager.sqlite", timeout=5)) as database:
        database.execute("CREATE TRIGGER phase08_guoba_receipt_fault BEFORE INSERT ON audit "
                         "WHEN NEW.action='instance.guobaSaved' BEGIN SELECT RAISE(ABORT,'private fixture fault'); END")
        database.commit()
        try:
            queued = local.request("POST", api + "/save", {"pluginId": plugin, "changes": {"note": note},
                                   "revision": current["revision"], "confirmed": True, "confirmedSensitive": False}, status=202)
            task_id = queued["taskId"]
            terminal = wait_for(lambda: (item if (item := local.request("GET", "tasks/" + task_id))["state"] in ("failed", "succeeded") else None))
            observed = (terminal.get("error") or {}).get("code")
            saved = load(state)["note"] == note
            result = database.execute("SELECT result FROM tasks WHERE id=?", (task_id,)).fetchone()
            outcome("native_guoba_receipt_fault", callback_written=saved, task_error=observed,
                    receipt_rolled_back=result == (None,))
            check(saved and result == (None,), "Receipt fault did not leave the plugin save without a manager receipt")
            check(terminal["state"] == "failed" and observed == "GUOBA_SAVE_UNCERTAIN"
                  and not terminal["error"]["retryable"], "Post-callback persistence failure did not require readback")
            retried = local.request("POST", f"tasks/{task_id}/retry", {}, status=409)
            check(retried["code"] == "CONFIG_REVIEW_REQUIRED" and load(state)["note"] == note,
                  "Owner permitted replay without a new configuration review")
        finally:
            database.execute("DROP TRIGGER phase08_guoba_receipt_fault")
            database.commit()
    readback = local.request("POST", api + "/read", {"pluginId": plugin})
    check(readback["values"]["note"] == note, "The uncertain save was not observable through normal readback")
    outcome("native_guoba_receipt_readback", readback=True, retry_requires_new_review=True)


def copy_regular_tree(source, target):
    for current, directories, files in os.walk(source, followlinks=False):
        directories[:] = [directory for directory in directories if directory not in ("node_modules", "data", "logs", ".git")]
        for entry in [*directories, *files]:
            item = Path(current) / entry
            check(not item.is_symlink() and not item.lstat().st_file_attributes & 0x400, "Unexpected reparse point in fixture source")
    shutil.copytree(source, target, ignore=shutil.ignore_patterns("node_modules", "data", "logs", ".git"))


def prepare(args, base):
    upstream = args.upstream / "trss"
    project = base / "月见 Guoba 原生配置"
    PHASE03.copy_source(upstream, project)
    for filename, expected in load(ROOT / "packages/manager-bridge/framework-pins.json")["trss"]["files"].items():
        check(digest(project / filename) == expected, "Framework source differs from approved pin")
    (project / "config/config").mkdir(exist_ok=True)
    for name in ("oicq", "md5", "node-fetch"):
        copy_regular_tree(upstream / "lib/modules" / name, project / "node_modules" / name)
    pins = load(ROOT / "manifests/plugins/guoba-compat.json")
    selected = next(pin for pin in pins["sources"] if pin["id"] == "guoba-upstream")
    source = args.upstream / selected["alias"]
    upstream_support = source / pins["supportEntry"]
    check(digest(upstream_support) == selected["sha256"], "Unreviewed Guoba support file")
    guoba = project / "plugins" / selected["pluginId"]
    copy_regular_tree(source, guoba)
    shutil.copyfile(ROOT / "tests/phase05/fixtures/guoba-host.mjs", project / "phase05-guoba-host.mjs")
    fixture = project / "plugins/fixture-config"
    fixture.mkdir()
    (fixture / "index.js").write_text("export default class Fixture {}\n", encoding="utf8")
    support = fixture / pins["supportEntry"]
    shutil.copyfile(ROOT / "tests/phase05/fixtures/guoba-support.mjs", support)
    state = fixture / "state.json"
    initial = {"enabled": True, "base": {"engine": "online"}, "note": "original", "caption": "ok-native",
               "settings": {"password": secrets.token_urlsafe(30)}, "keepUnknown": True}
    state.write_text(json.dumps(initial), encoding="utf8")
    return project, guoba, upstream_support, selected, support, state, initial


def install_inputs(web, root, cache):
    catalog = web.request("GET", "runtimes/catalog")["items"]
    inbox = root / "inbox"
    inbox.mkdir(exist_ok=True)
    installed = {}
    for manifest in (item for item in catalog if item["provider"] in ("node", "git")):
        archive = PHASE03.PREVIOUS.find_archive(cache, manifest)
        filename = manifest["integrity"]["sha256"] + ".archive"
        shutil.copyfile(archive, inbox / filename)
        imported = task(web, "runtimes/import", {"manifestId": manifest["id"], "fileName": filename, "confirmed": True})
        installed[manifest["provider"]] = imported["result"]["runtimeIds"][0]
        outcome("actual_runtime", provider=manifest["provider"], version=manifest["version"])
    return installed


def verify_host(node, project):
    environment = {name: os.environ[name] for name in ("SystemRoot", "WINDIR") if name in os.environ}
    environment.update({"PATH": str(node.parent), "TEMP": str(project), "TMP": str(project), "HOME": str(project),
                        "USERPROFILE": str(project), "APPDATA": str(project), "LOCALAPPDATA": str(project), "PM2_HOME": str(project / "pm2")})
    with subprocess.Popen([node, "phase05-guoba-host.mjs", "--check"], cwd=project, env=environment, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NO_WINDOW) as child:
        try:
            output, _ = child.communicate(timeout=30)
        except subprocess.TimeoutExpired:
            child.kill()
            output, _ = child.communicate(timeout=6)
    text = output.decode("utf8", errors="replace").replace(str(project.parent), "<private-test>")
    logs = [path.name for path in (project / "logs").glob("*")]
    check(child.returncode == 0 and "phase05-guoba-host-ready" in text,
          f"The isolated no-Bridge module host did not start: exit={child.returncode}, logs={logs}, output={text[-1800:]}")
    outcome("native_guoba_module_host", host_bootstrap=True, no_bridge_env=True, managed_node=True)


def verify_profile(local, route, project):
    profile_route = route + "/config/profile"
    profile = local.request("GET", profile_route)
    adapter = project / "lib/config/config.js"
    default_path = project / "config/default_config/bot.yaml"
    override_path = project / "config/config/bot.yaml"
    defaults = default_path.read_bytes()
    check(profile["framework"] == "trss" and profile["adapterSha256"] == digest(adapter) and profile["editMode"] == "text",
          "Owner did not select the exact pinned TRSS profile")
    before = next(field for field in profile["fields"] if field["key"] == "log_level")
    check(not override_path.exists() and before["path"] == "config/config/bot.yaml" and
          before["source"] == "default" and before["value"] == before["default"] == "info" and before["valid"] is True,
          "Actual TRSS default was not read before an override existed")
    override_path.write_text("log_level: warn\n", encoding="utf8")
    edited = local.request("GET", profile_route)
    after = next(field for field in edited["fields"] if field["key"] == "log_level")
    check(after["source"] == "override" and after["value"] == "warn" and after["default"] == "info"
          and after["valid"] is True and default_path.read_bytes() == defaults, "The reviewed profile did not prefer the actual override")
    original = adapter.read_bytes()
    try:
        adapter.write_bytes(original + b"\n")
        error = local.request("GET", profile_route, status=422)
        check(error["code"] == "CONFIG_PROFILE_UNSUPPORTED", "A modified configuration implementation was treated as the pinned profile")
    finally:
        adapter.write_bytes(original)
    outcome("native_trss_config_profile", actual_fields=len(profile["fields"]), default=before["value"], override=after["value"],
            default_file_unchanged=True, modified_adapter_rejected=True, without_bridge=True)


def run(args, base):
    project, guoba, upstream_support, pin, support, state, initial = prepare(args, base)
    root = base / "私有 Daemon"
    fixture = "fixture-config"
    pending_secret = secrets.token_urlsafe(30)
    check(pending_secret != initial["settings"]["password"], "Fixture requires a changed confidential value")
    with owned(args.server, ["--data-dir", root, "--port", "0"], base / "server.log") as owner:
        web = Client(ready(owner, base / "server.log", timeout=60))
        web.request("POST", "auth/setup", {"token": (root / "bootstrap.secret").read_text().strip(), "password": secrets.token_urlsafe(26)})
        runtimes = install_inputs(web, root, args.cache)
        nodes = list((root / "runtimes/node").rglob("node.exe"))
        check(len(nodes) == 1, "Expected one owned managed Node executable")
        local = Local(root)
        imported = task(local, "instances/import", {"name": "Phase 05 Guoba production", "projectPath": str(project),
            "gitRuntimeId": runtimes["git"], "confirmed": True})["result"]
        instance = imported["instanceId"]
        route = f"instances/{instance}"
        api = route + "/config/guoba"
        verify_profile(local, route, project)
        verify_host(nodes[0], project)
        granted = {"pluginId": pin["pluginId"], "sha256": pin["sha256"], "enabled": True, "allowSecrets": False,
                   "confirmed": True, "confirmedSensitive": False}
        fixture_grant = {**granted, "pluginId": fixture, "sha256": digest(support)}
        wrong = local.request("PUT", api + "/grants", {**granted, "sha256": "0" * 64}, status=409)
        check(wrong["code"] == "GUOBA_SOURCE_CHANGED", "Owner accepted the wrong support digest")
        web.request("PUT", api + "/grants", granted, status=403, key=secrets.token_hex(16))
        local.request("PUT", api + "/grants", granted)
        local.request("PUT", api + "/grants", {**fixture_grant, "allowSecrets": True}, status=403)
        local.request("PUT", api + "/grants", {**fixture_grant, "allowSecrets": True, "confirmedSensitive": True})
        check(len(local.request("GET", api + "/grants")["items"]) == 2, "Owner did not persist both approved pins")
        local.request("POST", api + "/read", {"pluginId": pin["pluginId"]}, status=503)
        enabled = local.request("PUT", route + "/bridge", {"revision": 0, "action": "install", "confirmed": True, "advancedMonitoring": False})
        check(enabled["artifactSha256"] == digest(ROOT / "packages/manager-bridge/artifact/index.js"), "Production embedded Bridge differs from checked artifact")
        local.request("PUT", route + "/bindings", {"bindings": [{"provider": name, "runtimeId": identifier}
            for name, identifier in runtimes.items()]})
        configuration = local.request("GET", route + "/configuration")
        configuration["entrypoint"] = "phase05-guoba-host.mjs"
        configuration["restart"]["stopTimeoutMs"] = 2000
        local.request("PUT", route + "/configuration", {"configuration": configuration, "confirmed": True})
        launched = task(local, route + "/start", {"confirmed": True})["result"]

        def negotiated():
            view = local.request("GET", route + "/bridge")["runtime"]
            if view and view["state"] == "revoked":
                raise TimeoutError("The isolated Node session exited before Bridge negotiation")
            return view if view and view["fresh"] and "guoba.config" in view["capabilities"] else None

        try:
            view = wait_for(negotiated, timeout=35)
        except TimeoutError:
            status = local.request("GET", route + "/bridge")
            history = local.request("GET", route + "/bridge/history?limit=20")["items"]
            process = local.request("GET", route + "/process")
            log, _ = PHASE03.logs(local, instance)
            outcome("native_guoba_connection_failed", last_bridge_error=status["lastErrorCode"],
                    runtime_state=(status["runtime"] or {}).get("state"), observed_capabilities=(status["runtime"] or {}).get("capabilities"),
                    host_ready="phase05-guoba-host-ready" in log, child_exit_code=process["exitCode"], child_exit_reason=process["reason"],
                    child_log_chars=len(log),
                    bridge_history=[item["kind"] for item in history], child_error_classes=sorted(set(re.findall(r"\b(?:ERR_[A-Z0-9_]+|SyntaxError|TypeError|ReferenceError)\b", log))),
                    missing_module_names=sorted(set(re.findall(r"Cannot find (?:package|module) '([@a-zA-Z0-9_/-]{1,100})'", log))),
                    verbatim_path_error="EISDIR" in log)
            raise
        check(view["sessionId"] == launched["sessionId"] and not view["snapshot"]["accounts"], "Guoba attached to the wrong session or invented an account")
        check(local.request("PUT", api + "/grants", granted, status=409)["code"] == "INSTANCE_ACTIVE", "Changed a grant on a running instance")
        web.request("POST", api + "/read", {"pluginId": pin["pluginId"]}, status=403, key=secrets.token_hex(16))

        def call(method, plugin_id, status=200, **body):
            return local.request("POST", api + "/" + method, {"pluginId": plugin_id, **body}, status=status)

        plugin_id = pin["pluginId"]
        schema = call("schema", plugin_id)
        check(schema["plugin"]["id"] == plugin_id and len(schema["fields"]) == 11 and schema["writable"], "Production did not project the pinned Guoba schema")
        before = call("read", plugin_id)
        field = "base.loginInGroup"
        new_value = not before["values"][field]
        check(type(before["values"][field]) is bool, "Actual Guoba did not return its configured boolean")
        changes = {field: new_value}
        check(call("validate", plugin_id, changes=changes)["valid"], "Production could not validate the actual plugin field")
        receipt = task(local, api + "/save", {"pluginId": plugin_id, "changes": changes, "revision": before["revision"],
                                              "confirmed": True, "confirmedSensitive": False})
        check(receipt["result"] == {"status": "saved", "restart": "unknown"}, "Owner did not persist the normalized actual save receipt")
        check(call("read", plugin_id)["values"][field] is new_value, "Actual Guoba readback was not updated")
        check(re.search(rf"loginInGroup:\s*{str(new_value).lower()}\b", (guoba / "config/application.yaml").read_text("utf8")),
              "Plugin callback did not persist to actual private YAML")
        check(digest(upstream_support) == pin["sha256"], "Approved source cache changed")
        outcome("native_guoba_actual_plugin", production_owner=True, plugin_version=pin["version"], plugin_fields=11,
                prior_value=before["values"][field], saved_value=new_value, file_read_back=True, grant_pin=True, web_denied=True, no_account=True)

        first = call("read", fixture)
        check("settings.password" in first["masked"] and "settings.password" not in first["values"], "Sensitive data escaped the production projection")
        resolved = call("resolve", fixture, field="base.engine", target="options", changes={"enabled": False})
        check(resolved["value"] == [{"label": "Available", "value": "local", "disabled": False}], "Production did not execute the bounded async resolver")
        invalid = call("validate", fixture, changes={"caption": "unsafe"})
        check(invalid == {"valid": False, "issues": [{"field": "caption", "code": "validator"}]}, "Production did not relay the private validator result safely")
        change = {"pluginId": fixture, "changes": {"settings.password": pending_secret}, "revision": first["revision"], "confirmed": True}
        rejected = local.request("POST", api + "/save", {**change, "confirmedSensitive": False}, status=202)
        rejected_task = wait_for(lambda: (item if (item := local.request("GET", "tasks/" + rejected["taskId"]))["state"] == "failed" else None))
        check(rejected_task["error"]["code"] == "GUOBA_INVALID", "Unconfirmed secret write failed for an unrelated reason")
        check(load(state) == initial, "Unconfirmed secret write changed plugin state")
        outcome("native_guoba_denied_secret", rejected_task=rejected_task["state"], state_preserved=True)
        result = task(local, api + "/save", {**change, "confirmedSensitive": True})
        check(result["result"] == {"status": "saved", "restart": "unknown"}, "Confirmed secret save did not get normalized receipt")
        check(load(state)["settings"]["password"] == pending_secret and load(state)["keepUnknown"] is True, "Confirmed write did not preserve existing unrelated data")
        current = call("read", fixture)
        check(pending_secret not in json.dumps(current), "Production read exposed the new secret")
        verify_receipt_failure(root, local, api, fixture, state, current)
        support.write_bytes(support.read_bytes() + b"\n")
        check(call("schema", fixture, status=409)["code"] == "GUOBA_SOURCE_CHANGED", "Edited runtime support remained callable")
        task(local, route + "/stop", {"confirmed": True})
        check(call("read", plugin_id, status=503)["code"] == "GUOBA_OFFLINE", "Stopped configuration did not degrade to offline")
        local.request("POST", "owner/shutdown", {"confirmed": True})
        check(owner.wait(timeout=20) == 0, "Production owner did not shut down")

    check((root / "state/manager.sqlite").is_file(), "Owner SQLite store was not created")
    for target in [*(root / "state").glob("manager.sqlite*"), base / "server.log"]:
        if target.is_file():
            content = target.read_bytes()
            check(pending_secret.encode() not in content and initial["settings"]["password"].encode() not in content,
                  "Plaintext secret leaked into manager storage or logs")
    outcome("native_guoba_fixture", dynamic=True, failed_validation_redacted=True, confirmed_secret_persisted=True, manager_secret_absent=True,
            tampered_source_rejected=True, offline=True)
    capture = json.dumps({"BridgeStatus": [view]}, ensure_ascii=True, indent=2) + "\n"
    sensitive = (str(base), str(base.parent), pending_secret, initial["settings"]["password"])
    check(len(capture) <= 128 * 1024 and all(json.dumps(value, ensure_ascii=True)[1:-1].lower() not in capture.lower()
                                              for value in sensitive), "Private data must not enter the capability capture")
    outcome("native_guoba_bridge_capabilities", capabilities=view["capabilities"], current_session=True)
    return capture


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upstream", required=True, type=Path)
    parser.add_argument("--cache", required=True, type=Path)
    parser.add_argument("--server", type=Path, default=ROOT / "target/debug/tsukimi-server.exe")
    parser.add_argument("--bridge-capture", type=Path, help="New JSON capture in this repository's Phase 08 evidence directory")
    args = parser.parse_args()
    for field in ("upstream", "cache", "server"):
        setattr(args, field, getattr(args, field).resolve(strict=True))
    temporary = Path(tempfile.gettempdir()).resolve(strict=True)
    check(args.upstream.parent == temporary and re.fullmatch(r"tsukimi-(?:phase00-recheck-)?frameworks-[a-zA-Z0-9-]+", args.upstream.name),
          "Use the audited Phase 00 temporary cache, not an existing project")
    check(load(args.upstream / "source-pins.json") == load(ROOT / "docs/evidence/phase-00/framework-source-pins.json"), "Source lock differs from audited pins")
    check(load(args.upstream / "package-lock.json") == load(ROOT / "tests/phase00/frameworks/probe-deps/package-lock.json"), "Dependency cache lock differs")
    if args.bridge_capture is not None:
        check(args.bridge_capture.suffix == ".json" and args.bridge_capture.parent.resolve(strict=True) == ROOT / "docs/evidence/phase-08"
              and not args.bridge_capture.exists(), "Bridge evidence requires a new Phase 08 JSON file")
    base = Path(tempfile.mkdtemp(prefix="t5n-", dir=args.upstream))
    identity = base.stat()
    try:
        binary = base / args.server.name
        shutil.copyfile(args.server, binary)
        args.server = binary
        outcome("owner_binary_snapshot", sha256=digest(binary), private_copy=True)
        captured = run(args, base)
    finally:
        for attempt in range(30):
            check(base.parent == args.upstream and base.name.startswith("t5n-") and base.resolve(strict=True) == base
                  and not base.lstat().st_file_attributes & 0x400 and os.path.samestat(identity, base.stat()), "Unexpected cleanup target")
            try:
                shutil.rmtree(base)
                outcome("cleanup", only_private_tree_removed=True, retries=attempt)
                break
            except PermissionError:
                if attempt == 29:
                    raise
                time.sleep(0.2)
    if args.bridge_capture is not None:
        with args.bridge_capture.open("x", encoding="utf8") as output:
            output.write(captured)


if __name__ == "__main__":
    main()
