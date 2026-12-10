"""Exercise reviewed default Yunzai entrypoints via the production Windows owner, without account credentials."""

import argparse
import contextlib
from concurrent.futures import ThreadPoolExecutor
import ctypes
from ctypes import wintypes
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
SQLITE_DIGEST = "e0bbbb6e43b45378e6d6e2c5cc096e61e4c8932dbc2d2c9c08b8e3aaa80c9adf"
MIAO_LOCK = "b1bada921dcca9e4a99c8db13aa8fe9eb94c7ebcb77f840fae935829aab6bb76"
MIAO_COMMIT = "de0971381cc168038e740559be28cf354acf6985"
MIAO_ADDON = Path("node_modules/.pnpm/sqlite3@6.0.1/node_modules/sqlite3/build/Release/node_sqlite3.node")
MIAO_ADDON_DIGEST = "5e1d1275e126c3fc584bcf5752fbf747bff89454bfcf8bc76c982b24e7815057"
SPEC = importlib.util.spec_from_file_location("instance_acceptance", ROOT / "tests/phase03/e2e.py")
INSTANCE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(INSTANCE)
check, outcome, Local, task, wait_for, logs = [getattr(INSTANCE, name) for name in ("check", "outcome", "Local", "task", "wait_for", "logs")]


@contextlib.contextmanager
def isolated_owner(server, root, log):
    env = dict(os.environ, PATH=str(Path(os.environ["SystemRoot"]) / "System32"),
               NODE_OPTIONS="--invalid-phase10-parent-option", NODE_PATH=str(root / "not-a-module-dir"),
               app_type="internal", PM2_HOME=str(root / "unexpected-parent-pm2"))
    with log.open("xb") as output:
        with subprocess.Popen([server, "--data-dir", root, "--port", "0"], stdin=subprocess.DEVNULL,
                              stdout=output, stderr=subprocess.STDOUT, env=env,
                              creationflags=subprocess.CREATE_NO_WINDOW) as owner:
            try:
                INSTANCE.ready(owner, log, timeout=60)
                yield owner, Local(root)
            finally:
                if owner.poll() is None:
                    try:
                        Local(root).request("POST", "owner/shutdown", {"confirmed": True})
                        owner.wait(timeout=40)
                    finally:
                        if owner.poll() is None:
                            owner.kill()


def image_path(pid):
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.OpenProcess.argtypes = (wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.QueryFullProcessImageNameW.argtypes = (wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD))
    kernel.QueryFullProcessImageNameW.restype = wintypes.BOOL
    kernel.CloseHandle.argtypes = (wintypes.HANDLE,)
    handle = kernel.OpenProcess(0x1000, False, pid)
    if not handle:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        name = ctypes.create_unicode_buffer(32768)
        size = wintypes.DWORD(len(name))
        if not kernel.QueryFullProcessImageNameW(handle, 0, name, ctypes.byref(size)):
            raise ctypes.WinError(ctypes.get_last_error())
        return Path(name.value).resolve(strict=True)
    finally:
        kernel.CloseHandle(handle)


def import_runtimes(client, root, cache, providers=("node", "git", "pnpm", "redis_windows", "browser")):
    catalog = client.request("GET", "runtimes/catalog")["items"]
    selected = sorted((entry for entry in catalog if entry["provider"] in providers),
                      key=lambda entry: (entry["provider"] != "node", entry["provider"]))
    check(len(selected) == len(providers), "Native runtime catalog did not select the reviewed archives")
    inbox = root / "inbox"
    inbox.mkdir(exist_ok=True)
    runtimes = {}
    for manifest in selected:
        archive = INSTANCE.PREVIOUS.find_archive(cache, manifest)
        name = manifest["integrity"]["sha256"] + ".archive"
        shutil.copyfile(archive, inbox / name)
        receipt = task(client, "runtimes/import", {"manifestId": manifest["id"], "fileName": name, "confirmed": True})["result"]
        runtimes[manifest["provider"]] = receipt["runtimeIds"][0]
        outcome("reviewed_runtime_import", provider=manifest["provider"], version=manifest["version"])
    return runtimes


def create(client, provider, project, runtimes, timeout):
    request = {"name": provider, "framework": provider, "projectPath": str(project), "confirmed": True,
               **{name + "RuntimeId": runtimes[name] for name in ("node", "git", "pnpm")},
               "prepareDependencies": True, "prepareNativeAddons": provider == "miao", "bridgeRequested": True, "installBridge": True,
               "managedLaunch": {"databaseRuntimeId": runtimes["redis_windows"], "browserRuntimeId": runtimes["browser"]}}
    plan = task(client, "instances/plan", request)["result"]
    check(plan["review"]["managedLaunch"]["browserRuntimeId"] == runtimes["browser"], "Review omitted the browser binding")
    accepted = client.request("POST", "instances/install", {"planId": plan["planId"], "confirmed": True}, status=202)
    done, stages = INSTANCE.PREVIOUS.terminal(client, accepted["taskId"], timeout=timeout)
    check(done["state"] == "succeeded", f"{provider} install failed: {done['error']}; stages={stages}")
    result = done["result"]
    check(result["complete"] is False and result["startStatus"] == "configured_for_manual_start", "Installation incorrectly claimed a running framework")
    instance = result["instanceId"]
    config = client.request("GET", f"instances/{instance}/configuration")
    check(config["entrypoint"] is None and not config["arguments"] and config["database"]["mode"] == "managed", "Plan did not configure the real default entry and private database")
    outcome("reviewed_framework_install", provider=provider, commit=result["inspection"]["git"]["commit"],
            dependency_status=result["dependenciesStatus"], sqlite=result.get("nativeAddon", {}).get("sqliteVersion"), bridge=result["bridgeConfiguration"]["enabled"])
    return instance


def import_prepared_miao(client, root, source, project, runtimes):
    check(source.name == "Miao 月见" and source.parent.name.startswith("t3f-"), "Expected a dedicated retained framework acceptance trial")
    check(INSTANCE.PREVIOUS.digest(source / "pnpm-lock.yaml") == MIAO_LOCK, "Retained Miao lock differs from the reviewed lock")
    check(INSTANCE.PREVIOUS.digest(source / MIAO_ADDON) == MIAO_ADDON_DIGEST, "Retained SQLite addon differs from the reviewed binary")

    def excluded(directory, names):
        result = []
        for name in names:
            candidate = Path(directory, name)
            if name == "node_modules" or name == "tsukimi-dependency-home" or (Path(directory) == source and name in {"data", "temp", "logs"}) or candidate == source / "config/config":
                result.append(name)
                continue
            check(not candidate.lstat().st_file_attributes & 0x400, "Retained source contains a reparse point")
        return result

    shutil.copytree(source, project, ignore=excluded)
    home = project / ".git/tsukimi-dependency-home"
    home.mkdir()
    node, = root.glob("runtimes/node/24.14.1/*/*/node.exe")
    pnpm, = root.glob("runtimes/pnpm/10.32.1/*/*/bin/pnpm.cjs")
    system = os.environ["SystemRoot"]
    env = {"SystemRoot": system, "WINDIR": system, "PATH": str(node.parent),
           "npm_config_registry": "https://registry.npmjs.org/", "npm_config_strict_ssl": "true",
           "npm_config_manage_package_manager_versions": "false", "PUPPETEER_SKIP_DOWNLOAD": "true",
           **{key: str(home) for key in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "PNPM_HOME", "XDG_CACHE_HOME")}}
    with (root.parent / "miao-private-pnpm.log").open("xb") as output:
        subprocess.run([node, pnpm, "install", "--frozen-lockfile", "--ignore-scripts", "--ignore-pnpmfile",
                        "--store-dir", home / "store"], cwd=project, env=env, stdout=output,
                       stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, timeout=360, check=True,
                       creationflags=subprocess.CREATE_NO_WINDOW)
    check(INSTANCE.PREVIOUS.digest(project / "pnpm-lock.yaml") == MIAO_LOCK, "Frozen install changed the copied lock")
    (project / MIAO_ADDON).parent.mkdir(parents=True, exist_ok=True)
    with (project / MIAO_ADDON).open("xb") as output, (source / MIAO_ADDON).open("rb") as binary:
        shutil.copyfileobj(binary, output)
    report = task(client, "instances/import", {"name": "Miao imported trial", "projectPath": str(project),
                  "gitRuntimeId": runtimes["git"], "confirmed": True})["result"]
    check(report["inspection"]["git"]["commit"] == MIAO_COMMIT and "miao-plugin" in report["inspection"]["plugins"], "Actual fixed project was not recognized")
    instance = report["instanceId"]
    client.request("PUT", f"instances/{instance}/bindings", {"bindings": [{"provider": name, "runtimeId": runtime} for name, runtime in runtimes.items()]})
    config = client.request("GET", f"instances/{instance}/configuration")
    config["database"]["mode"] = "managed"
    client.request("PUT", f"instances/{instance}/configuration", {"configuration": config, "confirmed": True})
    bridge = client.request("PUT", f"instances/{instance}/bridge", {"revision": 0, "action": "install", "confirmed": True, "advancedMonitoring": False})
    check(bridge["enabled"], "Bridge was not really registered for the imported project")
    outcome("retained_pinned_miao_import", commit=MIAO_COMMIT, frozen_dependencies=True, original_untouched=True,
            online_git_install_test=False, bridge_enabled=True)
    return instance


def start(client, root, provider, instance, expected_phase=None):
    before = client.request("GET", f"instances/{instance}/process")
    accepted = client.request("POST", f"instances/{instance}/start", {"confirmed": True}, status=202)
    done, stages = INSTANCE.PREVIOUS.terminal(client, accepted["taskId"], timeout=160)
    if done["state"] != "succeeded":
        transcript, _ = logs(client, instance)
        outcome("framework_start_failed", provider=provider, error=done["error"], stages=stages, log_tail=transcript[-3200:])
        raise AssertionError(f"{provider} default entry failed")
    process = client.request("GET", f"instances/{instance}/process")
    check(process["sessionId"] != before["sessionId"] and process["state"] == "running", "The new session was not observed running")
    wanted = expected_phase or ("awaiting_account" if provider == "miao" else "initialized")
    check(process.get("frameworkPhase") == wanted, f"Unexpected {provider} initialized phase: {process.get('frameworkPhase')}")
    node = image_path(process["process"]["pid"])
    redis = image_path(process["databaseProcess"]["pid"])
    check(root in node.parents and node.name.lower() == "node.exe", "Actual Node image is not managed")
    check(root in redis.parents and redis.name.lower() == "redis-server.exe", "Actual Redis image is not managed")
    db = client.request("GET", f"instances/{instance}/database/redis/status")
    check(db["state"] == "online" and db["ownership"] == "managed" and db["info"]["port"] == process["databasePort"]
          and db["info"]["clients"]["connected"] >= 2,
          f"Actual authenticated Redis status was {db['state']}")
    transcript, _ = logs(client, instance)
    credential = (root / "databases" / instance / "credential").read_text("ascii")
    check(credential not in transcript, "The management terminal contains the Redis secret")
    outcome("real_default_entry", provider=provider, phase=wanted, managed_node=str(node.relative_to(root)),
            managed_redis=str(redis.relative_to(root)), database_port=process["databasePort"], no_real_account=True)
    return process


def exercise_miao(client, root, project, instance, runtime_faults=False):
    prefix = f"instances/{instance}"
    wait_for(lambda: "请输入机器人QQ号" in logs(client, instance)[0], timeout=30)
    observation = client.request("GET", f"{prefix}/bridge")["runtime"] or {}
    snapshot = observation.get("snapshot") or {}
    check(snapshot.get("ready") is not True and not snapshot.get("accounts"), "Pre-login Miao falsely reported readiness or accounts")
    outcome("miao_actual_account_prompt", real_qq_required=True, skipped_login=False,
            bridge_state=observation.get("state"), account_count=0)
    task(client, f"{prefix}/stop", {"confirmed": True})
    check((root / "databases" / instance / "data/dump.rdb").is_file(), "Miao pre-login stop lost the private RDB")
    support = project / "plugins/miao-plugin/guoba.support.js"
    client.request("PUT", f"{prefix}/config/guoba/grants", {"pluginId": "miao-plugin",
                   "sha256": INSTANCE.PREVIOUS.digest(support), "enabled": True, "allowSecrets": False,
                   "confirmed": True, "confirmedSensitive": False})
    bot = project / "config/config/bot.yaml"
    previous = bot.read_text("utf8") if bot.is_file() else ""
    updated, changed = re.subn(r"(?m)^skip_login:[^\r\n]*", "skip_login: true", previous, count=1)
    bot.write_text(updated if changed else previous + "\nskip_login: true\n", "utf8")
    probe = project / "plugins/example/phase10-miao-renderer.js"
    probe.parent.mkdir(exist_ok=True)
    with probe.open("xb") as output:
        output.write((ROOT / "tests/phase10/miao_renderer_probe.js").read_bytes())
    if runtime_faults:
        from r1_desktop_install import block_one_browser_launch
        (project / "data/r1-browser-fault").touch(exist_ok=False)
        with ThreadPoolExecutor(max_workers=1) as pool:
            browser_failure = pool.submit(block_one_browser_launch, sys.modules[__name__], root, project)
            process = start(client, root, "miao", instance, expected_phase="initialized_without_account")
            try:
                browser_failure.result()
            except Exception:
                transcript, _ = logs(client, instance)
                outcome("miao_browser_fault_probe_failed", log_tail=transcript[-4200:])
                raise
        check("Managed Chromium failed to launch" in logs(client, instance)[0], "Framework never observed a failed Chromium launch")
    else:
        process = start(client, root, "miao", instance, expected_phase="initialized_without_account")
    screenshot = project / "data/phase10-miao-renderer.png"
    browser_pid = project / "data/phase10-miao-renderer.pid"
    try:
        wait_for(lambda: screenshot.is_file() and browser_pid.is_file(), timeout=45)
    except TimeoutError:
        transcript, _ = logs(client, instance)
        outcome("miao_actual_renderer_failed", log_tail=transcript[-4000:])
        raise
    renderer = image_path(int(browser_pid.read_text("ascii")))
    png = screenshot.read_bytes()
    check(root / "runtimes/browser" in renderer.parents and renderer.name.lower() == "chrome-headless-shell.exe"
          and png.startswith(b"\x89PNG\r\n\x1a\n") and len(png) > 1000, "Miao renderer did not use the private browser and produce a real PNG")
    outcome("miao_actual_renderer", png_bytes=len(png), png_sha256=INSTANCE.PREVIOUS.digest(screenshot), image=str(renderer.relative_to(root)))

    def loaded():
        runtime = client.request("GET", f"{prefix}/bridge")["runtime"] or {}
        snapshot = runtime.get("snapshot") or {}
        return runtime if runtime.get("fresh") and snapshot.get("plugins") else None

    bridge = wait_for(loaded, timeout=40)
    names = [plugin["name"] for plugin in bridge["snapshot"]["plugins"] if plugin["status"] == "loaded"]
    check(bridge["sessionId"] == process["sessionId"], "Bridge did not belong to the active Node session")
    if runtime_faults:
        outcome("real_miao_loader", loaded=names)
        check(any(name.split("/")[0] == "miao-plugin" for name in names), "Companion was not in the real loader priority list")
    check(not bridge["snapshot"]["accounts"], "Miao skip-login placeholder must not be reported as a real account")
    form = client.request("POST", f"{prefix}/config/guoba/schema", {"pluginId": "miao-plugin"})
    check(bool(form["fields"]), "The actual miao-plugin returned no Guoba fields")

    def read_config():
        return client.request("POST", f"{prefix}/config/guoba/read", {"pluginId": "miao-plugin"})

    def save_rank(current, value):
        receipt = task(client, f"{prefix}/config/guoba/save", {"pluginId": "miao-plugin", "changes": {"rankNumber": value},
                       "revision": current["revision"], "confirmed": True, "confirmedSensitive": False})["result"]
        check(receipt["status"] == "saved", "The real Guoba callback did not report a save")
        observed = read_config()
        check(observed["values"]["rankNumber"] == value, "The actual plugin did not read back the saved configuration")
        return observed

    original = read_config()
    rank = original["values"]["rankNumber"]
    check(type(rank) is int, "The real Guoba form did not expose rankNumber as a number")
    save_rank(save_rank(original, 12 if rank != 12 else 14), rank)
    outcome("miao_initialized_without_account", plugin_count=len(bridge["snapshot"]["plugins"]),
            guoba_fields=len(form["fields"]), guoba_roundtrip_restored=True,
            actual_bridge_session=bridge["sessionId"] == process["sessionId"], account_count=0)
    if runtime_faults:
        status = client.request("GET", f"{prefix}/process")
        check(status["state"] == "running" and all(status[key] == process[key] for key in ("sessionId", "process", "databaseProcess")),
              "Chromium failure changed the owned framework or database session")
        outcome("actual_browser_launch_failure", image_temporarily_unavailable=True, framework_still_running=True,
                same_renderer_recovered=True, png_bytes=len(png))
        task(client, f"{prefix}/restart", {"confirmed": True})

        def restarted():
            observed = client.request("GET", f"{prefix}/process")
            if observed["state"] == "running" and observed.get("frameworkPhase") == "initialized_without_account" and observed["sessionId"] != process["sessionId"]:
                return observed

        replacement = wait_for(restarted, timeout=90)
        refreshed = wait_for(lambda: state if (state := loaded()) and state["sessionId"] == replacement["sessionId"] else None, timeout=45)
        check(replacement["process"] != process["process"] and refreshed["sessionId"] != process["sessionId"] and read_config()["values"]["rankNumber"] == rank,
              "Manual restart did not establish a new real session or retain the restored Guoba value")
        outcome("actual_miao_manual_restart", new_node=True, new_bridge_session=True, guoba_restored=True)
        return replacement
    return process


def exercise_trss(client, root, project, instance, initial):
    prefix = f"instances/{instance}"
    wait_for(lambda: "标准输入(stdin) 已连接" in logs(client, instance)[0], timeout=45)

    def bridge_ready():
        runtime = client.request("GET", f"{prefix}/bridge")["runtime"]
        return runtime if runtime and runtime["fresh"] and runtime.get("snapshot", {}).get("ready") is True else None

    bridge = wait_for(bridge_ready, timeout=50)
    snapshot = bridge["snapshot"]
    check(snapshot["plugins"] and not any(account["state"] == "online" for account in snapshot["accounts"]), "Bridge did not distinguish loaded plugins from account presence")
    outcome("true_trss_bridge", ready=snapshot["ready"], plugin_count=len(snapshot["plugins"]), account_count=len(snapshot["accounts"]))
    INSTANCE.input_line(client, instance, "#phase10-screenshot")
    screenshot = project / "data/phase10-renderer.png"
    browser_pid_file = project / "data/phase10-renderer.pid"
    wait_for(lambda: screenshot.is_file() and browser_pid_file.is_file(), timeout=55)
    browser = image_path(int(browser_pid_file.read_text("ascii")))
    png = screenshot.read_bytes()
    check(png.startswith(b"\x89PNG\r\n\x1a\n") and len(png) > 1000
          and root / "runtimes/browser" in browser.parents and browser.name.lower() == "chrome-headless-shell.exe",
          "Framework renderer did not use the reviewed managed binary and produce a PNG")
    outcome("trss_actual_renderer", png_bytes=len(png), png_sha256=INSTANCE.PREVIOUS.digest(screenshot), image=str(browser.relative_to(root)))
    client.request("POST", f"{prefix}/start", {"confirmed": True}, status=409)
    INSTANCE.input_line(client, instance, "#重启")

    def restarted():
        process = client.request("GET", f"{prefix}/process")
        return process if process["sessionId"] != initial["sessionId"] and process["state"] == "running" else None

    process = wait_for(restarted, timeout=90)
    check(process["process"] != initial["process"], "TRSS restarted without a new owned Node process")
    history = client.request("GET", f"{prefix}/run-history?limit=50")["items"]
    check(any(item["classification"] == "framework_restart_intent" and item["exitCode"] == 0 for item in history), "Actual TRSS external restart was not classified")
    check(not any(item["classification"] == "automatic_recovery" for item in history), "A normal framework restart was counted as crash recovery")
    outcome("true_trss_external_restart", exit_code=0, new_session=True, log_retained="标准输入(stdin) 已连接" in logs(client, instance)[0])
    return process


def exercise_recovery(client, root, instance, process):
    prefix = f"instances/{instance}"

    def stdin_seen(session):
        cursor = 0
        while True:
            page = client.request("GET", f"{prefix}/logs?after={cursor}&limit=64")
            if any(item["sessionId"] == session and "标准输入(stdin) 已连接" in item["text"] for item in page["items"]):
                return True
            cursor = page["cursor"]
            if not page["hasMore"]:
                return False

    def state():
        return client.request("GET", f"{prefix}/process")

    wait_for(lambda: stdin_seen(process["sessionId"]), timeout=45)
    INSTANCE.input_line(client, instance, "#phase10-crash")

    def recovered():
        observed = state()
        return observed if observed["sessionId"] != process["sessionId"] and observed.get("frameworkPhase") == "initialized" else None

    replacement = wait_for(recovered, timeout=95)
    check(replacement["process"] != process["process"] and replacement["databaseProcess"] != process["databaseProcess"], "Crash recovery reused a dead process identity")
    wait_for(lambda: stdin_seen(replacement["sessionId"]), timeout=45)
    INSTANCE.input_line(client, instance, "#phase10-crash")
    wait_for(lambda: state()["reason"] == "crash_loop", timeout=45)
    result = state()
    check(result["state"] == "failed" and result["desiredState"] == "stopped", "The crash loop exceeded its configured restart budget")
    history = client.request("GET", f"{prefix}/run-history?limit=50")["items"]
    classified = [item["classification"] for item in history]
    check(classified.count("automatic_recovery") == 1 and classified.count("framework_restart_intent") == 1
          and sum(item["exitCode"] == 17 for item in history) >= 2, "Framework restart and crash recovery were not accurately separated")
    outcome("real_trss_crash_budget", abnormal_exit_code=17, recoveries=1, normal_external_restarts=1, final_state=result["state"])
    return start(client, root, "trss", instance)


def gui_roundtrip(executable, root, instances, client):
    sys.path.insert(0, str(ROOT / "apps/desktop/tests"))
    from smoke import invoke_menu, ready_window, until, window_visible

    identities = {instance: client.request("GET", f"instances/{instance}/process") for instance in instances.values()}
    generation = json.loads((root / "discovery.json").read_text("utf8"))["ownerGeneration"]
    for _ in range(2):
        with subprocess.Popen([executable, "--data-dir", root], cwd=executable.parent, stdin=subprocess.DEVNULL,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW) as gui:
            try:
                window = until(lambda: (handle if (handle := ready_window(gui)) and window_visible(handle) else None),
                               "The real WebView2 did not connect to the existing owner", 40)
                invoke_menu(window, "Exit GUI, keep daemon")
                check(gui.wait(timeout=15) == 0, "The native GUI did not exit independently")
                check(json.loads((root / "discovery.json").read_text("utf8"))["ownerGeneration"] == generation, "GUI changed the owner generation")
                for instance, original in identities.items():
                    current = client.request("GET", f"instances/{instance}/process")
                    check(all(current[key] == original[key] for key in ("sessionId", "process", "databaseProcess")), "GUI exit or re-open replaced a framework or Redis process")
            finally:
                if gui.poll() is None:
                    gui.kill()
    outcome("framework_gui_reopen", frameworks=sorted(instances), genuine_webview=True, same_owner=True, same_node_and_redis=True)


def run(args, base):
    root = base / "私有 后台"
    with isolated_owner(args.server, root, base / "server.log") as (owner, local):
        if args.sqlite_archive is not None:
            check(args.sqlite_archive.stat().st_size == 1049180 and INSTANCE.PREVIOUS.digest(args.sqlite_archive) == SQLITE_DIGEST,
                  "Only the fixed official SQLite prebuild is accepted in the isolated download cache")
            cache = root / "cache/downloads"
            cache.mkdir(parents=True, exist_ok=True)
            with args.sqlite_archive.open("rb") as source, (cache / f"{SQLITE_DIGEST}.blob").open("xb") as target:
                shutil.copyfileobj(source, target)
            outcome("verified_sqlite_cache", bytes=1049180, sha256=SQLITE_DIGEST)
        runtimes = import_runtimes(local, root, args.cache)
        if args.r1_desktop:
            platform = local.request("GET", "runtimes/platform")
            outcome("runtime_detection", fields=sorted(platform), providers=sorted(runtimes))
        sessions = {}
        instances = {}
        for provider in args.frameworks:
            project = base / (provider + " 中文 项目")
            if args.r1_desktop and provider == "miao":
                from r1_desktop_install import create_from_gui
                instance = create_from_gui(sys.modules[__name__], args.desktop, root, project, local, args.install_timeout)
            else:
                instance = (import_prepared_miao(local, root, args.prepared_miao, project, runtimes)
                        if provider == "miao" and args.prepared_miao is not None
                        else create(local, provider, project, runtimes, args.install_timeout))
            instances[provider] = instance
            before = INSTANCE.PREVIOUS.digest(project / "app.js")
            if provider == "trss":
                probe = project / "plugins/example/phase10-renderer.js"
                with probe.open("xb") as output:
                    output.write((ROOT / "tests/phase10/trss_renderer_probe.js").read_bytes())
                if args.exercise_recovery:
                    configuration = local.request("GET", f"instances/{instance}/configuration")
                    configuration["restart"].update(enabled=True, maxAttempts=2, windowSeconds=600, baseDelayMs=500, maxDelayMs=1000)
                    local.request("PUT", f"instances/{instance}/configuration", {"configuration": configuration, "confirmed": True})
            if args.r1_runtime_faults and provider == "miao":
                from r1_desktop_install import database_port_conflict
                database_port_conflict(sys.modules[__name__], local, instance)
            sessions[provider] = start(local, root, provider, instance)
            if provider == "miao":
                sessions[provider] = exercise_miao(local, root, project, instance, args.r1_runtime_faults)
            check(INSTANCE.PREVIOUS.digest(project / "app.js") == before, "Default launch modified the framework entry")
            redis_yaml = project / "config/config/redis.yaml"
            check(not redis_yaml.exists() or (root / "databases" / instance / "credential").read_bytes() not in redis_yaml.read_bytes(), "Redis runtime credential was written into project config")
        check(len(set(process["databasePort"] for process in sessions.values())) == len(sessions), "Live instance database ports overlap")
        if "trss" in sessions:
            sessions["trss"] = exercise_trss(local, root, base / "trss 中文 项目", instances["trss"], sessions["trss"])
            if args.exercise_recovery:
                sessions["trss"] = exercise_recovery(local, root, instances["trss"], sessions["trss"])
        if args.desktop is not None:
            gui_roundtrip(args.desktop, root, instances, local)
        for provider, instance in instances.items():
            task(local, f"instances/{instance}/stop", {"confirmed": True})
            check(local.request("GET", f"instances/{instance}/process")["state"] == "stopped", "The actual instance did not stop")
            check((root / "databases" / instance / "data/dump.rdb").is_file(), "The private Redis did not save an RDB")
            outcome("real_instance_stopped", provider=provider, private_rdb_saved=True)
        local.request("POST", "owner/shutdown", {"confirmed": True})
        check(owner.wait(timeout=30) == 0, "Graceful owner shutdown failed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, required=True)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--temp-parent", type=Path, required=True)
    parser.add_argument("--sqlite-archive", type=Path)
    parser.add_argument("--prepared-miao", type=Path, help="Import a new copy of the reviewed retained test project; does not test online Git checkout")
    parser.add_argument("--exercise-recovery", action="store_true", help="Exercise the fixed TRSS entrywise crash and recovery budget")
    parser.add_argument("--desktop", type=Path, help="Open and reattach the production Windows desktop GUI to these instances")
    parser.add_argument("--r1-desktop", action="store_true", help="Create Miao using real WebView2 controls and retry an interrupted companion download")
    parser.add_argument("--r1-runtime-faults", action="store_true", help="Exercise a real Redis port conflict, Chromium launch failure and managed Miao restart")
    parser.add_argument("--install-timeout", type=int, default=900)
    parser.add_argument("--frameworks", choices=("trss", "miao"), nargs="+", default=["trss", "miao"])
    args = parser.parse_args()
    if args.r1_runtime_faults and (args.prepared_miao is not None or "miao" not in args.frameworks):
        parser.error("R1 runtime fault testing requires a fresh Miao checkout")
    if args.r1_desktop and (args.desktop is None or args.prepared_miao is not None or args.frameworks[0] != "miao"):
        parser.error("R1 GUI requires --desktop, Miao first and no imported project")
    if not 60 <= args.install_timeout <= 6000:
        parser.error("--install-timeout must be between 60 and 6000 seconds")
    args.server = args.server.resolve(strict=True)
    args.cache = args.cache.resolve(strict=True)
    if args.prepared_miao is not None:
        args.prepared_miao = args.prepared_miao.resolve(strict=True)
    if args.desktop is not None:
        args.desktop = args.desktop.resolve(strict=True)
    parent = args.temp_parent.resolve(strict=True)
    base = Path(tempfile.mkdtemp(prefix="月见 phase10-defaults ", dir=parent)).resolve(strict=True)

    def remove_readonly(function, name, error):
        candidate = Path(name)
        check(base in candidate.resolve(strict=True).parents and not candidate.is_symlink(), "Cleanup target is not an owned ordinary file")
        if not isinstance(error, PermissionError) or not candidate.is_file():
            raise error
        candidate.chmod(stat.S_IWRITE)
        function(name)

    try:
        run(args, base)
    finally:
        for attempt in range(30):
            check(base.parent == parent and base.name.startswith("月见 phase10-defaults ") and base.resolve(strict=True) == base and not base.is_symlink(), "Refusing unexpected cleanup target")
            try:
                shutil.rmtree(base, onexc=remove_readonly)
                outcome("cleanup", only_private_test_tree_removed=True, retries=attempt)
                break
            except PermissionError:
                if attempt == 29:
                    raise
                time.sleep(0.3)


if __name__ == "__main__":
    main()
