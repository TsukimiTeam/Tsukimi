"""Run real reviewed plugins via production APIs in fresh, account-free framework trials."""

import argparse
import hashlib
import tempfile
import shutil
from pathlib import Path

import framework_defaults as harness

PLANET = "https://github.com/wq154/planet-plugin"
PLANET_PINS = ("1889eaf3c96cb886fb91c064a2d663e6ac528135", "cbc89caf859843489a5fe988c1fdec60cd809890")
JS = "https://gitee.com/oldcitynight/yunzai-js-plugins/raw/master/%E9%97%AE%E5%80%99%E5%9B%9E%E5%A4%8D.js"
JS_COMMIT = "513f7b4583fadfa13a8d93a1bdb2ff7348073fdf"
JS_SHA256 = "7d53a182f9122fa590085409fcdbef07255db190ac7effe37801851598291237"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def task(client, route, request, timeout=420):
    accepted = client.request("POST", route, request, status=202)
    finished, stages = harness.INSTANCE.PREVIOUS.terminal(client, accepted["taskId"], timeout=timeout)
    harness.check(finished["state"] == "succeeded", f"{route}: {finished['error']}; stages={stages}")
    return finished


def change(client, instance, plugin, action, commit=None, snapshot=None):
    request = {"marketId": plugin, "action": action, "installDependencies": True,
               "trustedOnly": False, "confirmed": True, "confirmedUnknownCompatibility": True}
    if action in ("install", "update"):
        request["versionKind"] = "commit" if commit else "latest"
        if commit:
            request["version"] = commit
    if snapshot:
        request["snapshotId"] = snapshot
    plan = task(client, f"instances/{instance}/market-plugins/plan", request, timeout=420)["result"]
    result = task(client, f"instances/{instance}/market-plugins/apply",
                          {"planId": plan["planId"], "confirmed": True}, timeout=420)["result"]
    harness.check(result["scriptsExecuted"] is False and result["dataRetained"] is True
                  and result["requiresRestart"] is True, "Receipt misrepresented scripts, data or load state")
    harness.outcome("market_plugin_change", instance=instance, plugin=plugin, action=action,
                    commit=result.get("commit"), sha256=result.get("sha256"), source_plan=plan["planId"],
                    state=result["state"], dependency_status=result["dependencyStatus"])
    return result


def runtime_loaded(client, instance, plugin_ids):
    def inspect():
        inventory = harness.task(client, f"instances/{instance}/plugins/scan", {"confirmed": True})["result"]
        managed = {row["id"]: row for row in inventory["items"] if row["id"] in plugin_ids and row["state"] == "enabled"}
        return managed if len(managed) == len(plugin_ids) and all(row["runtimeState"] == "loaded" for row in managed.values()) else None
    return harness.wait_for(inspect, timeout=75)


def run(args, base):
    root = base / "private owner"
    with harness.isolated_owner(args.server, root, base / "owner.log") as (_, client):
        inbox = root / "cache/downloads"
        inbox.mkdir(parents=True)
        harness.check(digest(args.sqlite_archive) == harness.SQLITE_DIGEST, "Unreviewed SQLite prebuild")
        shutil.copyfile(args.sqlite_archive, inbox / f"{harness.SQLITE_DIGEST}.blob")
        tools = harness.import_runtimes(client, root, args.cache)
        planet = client.request("PUT", "plugins/market/personal", {"name": "planet-plugin", "url": PLANET,
                                "javascript": False, "description": "Reviewed R1 pins, actual R2 runtime trial", "categories": ["game"], "confirmed": True})["id"]
        javascript = client.request("PUT", "plugins/market/personal", {"name": "问候回复", "url": JS,
                                    "javascript": True, "description": "Reviewed static chat module, no account provided", "categories": ["javascript"], "confirmed": True})["id"]
        for framework in args.frameworks:
            project = base / (framework + " new project")
            instance = harness.create(client, framework, project, tools, 900)
            first = change(client, instance, planet, "install", PLANET_PINS[0])
            harness.check((project / first["path"] / "index.js").is_file(), "Git plugin source not present")
            second = change(client, instance, planet, "update", PLANET_PINS[1])
            restored = change(client, instance, planet, "rollback", snapshot=second["snapshotId"])
            harness.check(restored["commit"] == PLANET_PINS[0], "Rollback did not restore actual Git HEAD")
            script = change(client, instance, javascript, "install", JS_COMMIT)
            script_path = project / script["path"]
            harness.check(script["commit"] == JS_COMMIT and script_path.is_file() and digest(script_path) == script["sha256"] == JS_SHA256, "Single JS differs from the exact source reviewed before the trial; do not start the framework")
            harness.start(client, root, framework, instance)
            if framework == "miao":
                harness.exercise_miao(client, root, project, instance)
            loaded = runtime_loaded(client, instance, {planet, javascript})
            harness.outcome("r2_default_framework_plugins_loaded", framework=framework, installed=sorted(loaded),
                            default_entry=True, actual_bridge=True, no_real_account=True)
            harness.task(client, f"instances/{instance}/stop", {"confirmed": True})
            for plugin in (planet, javascript):
                change(client, instance, plugin, "disable")
            harness.start(client, root, framework, instance,
                          expected_phase="initialized_without_account" if framework == "miao" else "initialized")
            inventory = harness.task(client, f"instances/{instance}/plugins/scan", {"confirmed": True})["result"]
            disabled = [row for row in inventory["items"] if row["id"] in {planet, javascript} and row["state"] == "disabled"]
            harness.check(len(disabled) == 2 and all(row["state"] == "disabled" and row["runtimeState"] != "loaded" for row in disabled), "Disabled code was still observed by the real loader")
            harness.check(not any(row["id"] in {planet, javascript} and row["state"] == "enabled" for row in inventory["items"]), "An enabled copy of the disabled plugin remained in the loader directory")
            harness.task(client, f"instances/{instance}/stop", {"confirmed": True})
            for plugin in (planet, javascript):
                change(client, instance, plugin, "enable")
            harness.check(digest(script_path) == JS_SHA256, "Enabled JavaScript changed after review; do not start the framework")
            harness.start(client, root, framework, instance,
                          expected_phase="initialized_without_account" if framework == "miao" else "initialized")
            runtime_loaded(client, instance, {planet, javascript})
            harness.task(client, f"instances/{instance}/stop", {"confirmed": True})
            user_data = project / first["path"] / "r2-user-config.json"
            user_data.write_bytes(b'{"retained":"private trial"}\r\n')
            script_path.write_bytes(script_path.read_bytes() + b"\nexport const r2LocalUserEdit = true;\n")
            guard = client.request("POST", f"instances/{instance}/market-plugins/plan", {"marketId": javascript,
                                   "action": "update", "versionKind": "latest", "installDependencies": False,
                                   "trustedOnly": False, "confirmed": True, "confirmedUnknownCompatibility": True}, status=202)
            refused, _ = harness.INSTANCE.PREVIOUS.terminal(client, guard["taskId"], timeout=420)
            harness.check(refused["state"] == "failed" and refused["error"]["code"] == "PLUGIN_DIRTY", "Local modifications were not protected")
            archived = change(client, instance, planet, "uninstall")
            script_saved = digest(script_path)
            removed = change(client, instance, javascript, "uninstall")
            harness.check((project / archived["path"] / user_data.name).read_bytes() == b'{"retained":"private trial"}\r\n'
                          and digest(project / removed["path"]) == script_saved, "Uninstall lost user data or local edits")
            harness.outcome("r2_data_protection", framework=framework, modified_source_protected=True,
                            config_bytes_retained=True, actual_rdb=(root / "databases" / instance / "data/dump.rdb").is_file())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, required=True)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--sqlite-archive", type=Path, required=True)
    parser.add_argument("--temp-parent", type=Path, required=True)
    parser.add_argument("--frameworks", choices=("miao", "trss"), nargs="+", default=["miao", "trss"])
    args = parser.parse_args()
    for option in ("server", "cache", "sqlite_archive", "temp_parent"):
        setattr(args, option, getattr(args, option).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix="月见 R2 plugin trial ", dir=args.temp_parent) as temporary:
        base = Path(temporary).resolve(strict=True)
        harness.check(base.parent == args.temp_parent, "Trial did not resolve within the named test parent")
        run(args, base)
