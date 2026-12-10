"""Check pinned framework configuration through a production owner, without starting framework code."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import secrets
import shutil
import tempfile

from project_api import Client, Local, PHASE03, ROOT, check, cleanup, digest, outcome, owned, ready, terminal


BOT_FILE = "config/config/bot.yaml"
FORMAT = {"encoding": "utf-8", "utf8Bom": True, "lineEndings": "crlf"}
CONFIG_SOURCE = {
    "miao": "aa62e59ef32d3226de4dd67f9c54951e2940fb5d9320de7ad137b2c1fe8f2617",
    "trss": "f4c06623b7007ed23b8646f1182981a00e9740c3659de906e23991c07ef3f760",
}
SECRET_FIELD = "password"


def sha256(content):
    return hashlib.sha256(content.encode("utf8")).hexdigest()


def read_json(path):
    return json.loads(path.read_text("utf8"))


def prepare_projects(source, base):
    recorded = read_json(ROOT / "docs/evidence/phase-00/framework-source-pins.json")
    check(read_json(source / "source-pins.json") == recorded, "Source cache does not match the audited archive pins")
    framework = read_json(ROOT / "packages/manager-bridge/framework-pins.json")
    projects = {}
    for flavor in ("trss", "miao"):
        original = source / flavor
        reviewed = framework[flavor]
        check(reviewed["commit"] == next(item["commit"] for item in recorded if item["alias"] == flavor),
              "Framework and source pins do not agree")
        file_pins = {**reviewed["files"], "lib/config/config.js": CONFIG_SOURCE[flavor]}
        config_names = ("bot", "other", "group", "redis") + (("qq",) if flavor == "miao" else ())
        files = ["package.json", *file_pins, *(f"config/default_config/{name}.yaml" for name in config_names)]
        checked = {}
        project = base / f"月见 {flavor} 配置验证"
        for relative in files:
            entry = original / relative
            check(entry.resolve(strict=True) == entry and entry.is_file() and not entry.lstat().st_file_attributes & 0x400,
                  "Source file is a link, reparse point or unexpected path")
            checked[relative] = digest(entry)
            if relative in file_pins:
                check(checked[relative] == file_pins[relative], "The audited adapter or framework entry changed")
            target = project / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(entry, target)
            check(digest(target) == checked[relative], "Copied source bytes do not match")
        (project / "config/config").mkdir()
        (project / "plugins").mkdir()
        check(read_json(project / "package.json")["name"] == flavor + "-yunzai", "Wrong framework manifest")
        projects[flavor] = (project, original, checked)
        outcome("profile_source", framework=flavor, commit=reviewed["commit"], adapter_sha256=CONFIG_SOURCE[flavor],
                defaults={name: checked[f"config/default_config/{name}.yaml"] for name in config_names}, config_slice_only=True)
    return projects


def git_runtime(web, local, data, cache):
    manifest = next(item for item in web.request("GET", "runtimes/catalog")["items"] if item["provider"] == "git")
    archive = PHASE03.PREVIOUS.find_archive(cache, manifest)
    inbox = data / "inbox"
    inbox.mkdir(exist_ok=True)
    name = manifest["integrity"]["sha256"] + ".archive"
    shutil.copyfile(archive, inbox / name)
    result = PHASE03.task(local, "runtimes/import", {"manifestId": manifest["id"], "fileName": name, "confirmed": True})
    outcome("profile_import_tool", provider="git", version=manifest["version"], local_verified_archive=True)
    return result["result"]["runtimeIds"][0]


def get_profile(local, route, flavor):
    profile = local.request("GET", route + "/config/profile")
    check(profile["framework"] == flavor and profile["adapterSha256"] == CONFIG_SOURCE[flavor]
          and profile["editMode"] == "text", "Production profile did not match the fixed framework adapter")
    fields = {(Path(field["path"]).stem, field["key"]): field for field in profile["fields"]}
    check(len(fields) == len(profile["fields"]), "Profile contains duplicate fields")
    return fields


def verify_field(fields, file, key, default, value, source, activation, sensitive=False, valid=True):
    field = fields[(file, key)]
    check(field["path"] == f"config/config/{file}.yaml" and field["default"] == default and field["value"] == value
          and field["source"] == source and field["sensitive"] is sensitive and field["activation"] == activation
          and field["valid"] is valid, f"Unexpected {file}.{key} profile projection")


def default_fields(local, route, flavor):
    fields = get_profile(local, route, flavor)
    verify_field(fields, "bot", "log_level", "info", "info", "default", "unknown")
    verify_field(fields, "bot", "puppeteer_timeout", None, None, "default", "restart_required")
    cooldown = 1000 if flavor == "miao" else 2000
    verify_field(fields, "group", "default.singleCD", cooldown, cooldown, "default", "unknown")
    verify_field(fields, "other", "disablePrivate", False, False, "default", "unknown")
    if flavor == "miao":
        verify_field(fields, "redis", "port", 6379, None, "missing", "restart_required", valid=None)
        verify_field(fields, "qq", "platform", 6, None, "missing", "restart_required", valid=None)
    else:
        verify_field(fields, "redis", "port", 6379, 6379, "default", "restart_required")
        verify_field(fields, "bot", "plugin_load_timeout", 60, 60, "default", "restart_required")


def override_fields(local, route, flavor, severity, secrets_to_check):
    fields = get_profile(local, route, flavor)
    verify_field(fields, "bot", "log_level", "info", severity, "override", "unknown")
    verify_field(fields, "bot", "puppeteer_timeout", None, 4321, "override", "restart_required")
    verify_field(fields, "bot", "puppeteer_ws", None, None, "override", "restart_required", sensitive=True)
    verify_field(fields, "redis", SECRET_FIELD, None, None, "override", "restart_required", sensitive=True)
    verify_field(fields, "redis", "port", 6379, 6387, "override", "restart_required")
    if flavor == "miao":
        verify_field(fields, "qq", "platform", 6, 5, "override", "restart_required")
        verify_field(fields, "qq", "pwd", None, None, "override", "restart_required", sensitive=True)
    else:
        verify_field(fields, "group", "default.singleCD", 2000, None, "missing", "unknown", valid=None)
        verify_field(fields, "bot", "plugin_load_timeout", 60, 60, "default", "restart_required")
    observed = json.dumps(list(fields.values()))
    check(not any(value in observed for value in secrets_to_check), "Structured profile disclosed an isolated secret")


def verify_yaml(local, web, route, flavor, project, secrets_to_check):
    prefix = route + "/config/files/"
    override = project / BOT_FILE
    target = {"path": BOT_FILE, "confirmedSensitive": True}
    browser_secret, redis_secret, adapter_secret = secrets_to_check
    original = ("\ufeff# 隔离测试注释\r\nlog_level: debug # 保留行尾\r\npuppeteer_timeout: 4321\r\n"
                f"puppeteer_ws: ws://127.0.0.1/{browser_secret}\r\nunknown_config: [甲, 乙]\r\n")
    changed = original.replace("debug #", "warn #", 1)
    override.write_bytes(original.encode("utf8"))
    (override.parent / "redis.yaml").write_text(f"port: 6387\n{SECRET_FIELD}: {redis_secret}\n", encoding="utf8")
    if flavor == "miao":
        (override.parent / "qq.yaml").write_text(f"platform: 5\npwd: {adapter_secret}\n", encoding="utf8")
    else:
        (override.parent / "group.yaml").write_text("default:\n  groupCD: 500\n", encoding="utf8")
    override_fields(local, route, flavor, "debug", secrets_to_check)
    denied = web.request("GET", route + "/config/profile", status=403)
    check(denied["code"] == "LOCAL_AUTHORIZATION_REQUIRED", "Web could read private config profile")
    denied = web.request("POST", prefix + "read", target, key=secrets.token_hex(16), status=403)
    check(denied["code"] == "LOCAL_AUTHORIZATION_REQUIRED", "Web could read raw configuration")
    denied = local.request("POST", prefix + "read", {**target, "confirmedSensitive": False}, status=403)
    check(denied["code"] == "CONFIG_SENSITIVE_AUTHORIZATION_REQUIRED", "Missing consent did not deny a raw read")
    denied = local.request("POST", prefix + "read", {**target, "path": "config/default_config/bot.yaml"}, status=403)
    check(denied["code"] == "CONFIG_PATH_RESTRICTED", "Offline editing exposed a default configuration file")
    document = local.request("POST", prefix + "read", target)
    check(document == {"path": BOT_FILE, "editMode": "text", "syntax": "yaml", "content": original,
                       "sha256": sha256(original), "format": FORMAT, "syntaxValid": True}, "Offline read changed exact YAML bytes")
    edit = {**target, "expectedSha256": document["sha256"], "content": changed, "allowFormatChange": False}
    denied = local.request("POST", prefix + "preview", {**edit, "content": changed[1:]}, status=409)
    check(denied["code"] == "CONFIG_FORMAT_CHANGED", "Implicit BOM change was not denied")
    for malformed in ("ref: &choice [1]\r\ncopy: *choice\r\n", "field: !unsupported value\r\n", "field: [broken\r\n"):
        denied = local.request("POST", prefix + "preview", {**edit, "content": "\ufeff" + malformed}, status=422)
        check(denied["code"] == "CONFIG_SYNTAX_INVALID", "Unsafe or broken YAML was accepted")
    preview = local.request("POST", prefix + "preview", edit)
    check(preview == {"sha256": sha256(changed), "previousSha256": sha256(original), "changed": True, "editMode": "text",
                      "previousFormat": FORMAT, "format": FORMAT} and override.read_bytes() == original.encode("utf8"),
          "Preview changed the YAML or reported the wrong revision")
    update = PHASE03.task(local, prefix + "write", {"confirmed": True, "edit": edit})["result"]
    check(update["sha256"] == sha256(changed) and update["changed"] is True and override.read_bytes() == changed.encode("utf8"),
          "Offline write did not persist the reviewed exact YAML")
    override_fields(local, route, flavor, "warn", secrets_to_check)
    history = local.request("POST", prefix + "history", target)["items"]
    check(len(history) == 1 and history[0]["backupId"] == update["backupId"] and history[0]["sha256"] == sha256(original)
          and history[0]["replacementSha256"] == sha256(changed) and history[0]["applied"] is True,
          "Config history did not record the previous revision")
    external = changed + "# 外部局部变更\r\n"
    override.write_bytes(external.encode("utf8"))
    stale = local.request("POST", prefix + "write", {"confirmed": True, "edit": {**edit, "expectedSha256": sha256(changed)}}, status=202)
    task, _ = terminal(local, stale["taskId"], timeout=30)
    check(task["state"] == "failed" and task["error"]["code"] == "FILE_CONFLICT" and override.read_bytes() == external.encode("utf8"),
          "Stale task overwrote an externally changed document")
    denied = web.request("GET", "tasks/" + stale["taskId"], status=403)
    check(denied["code"] == "LOCAL_AUTHORIZATION_REQUIRED", "Web could inspect the private task")
    restore = PHASE03.task(local, prefix + "restore", {"confirmed": True, "confirmedSensitive": True,
                           "backupId": update["backupId"], "expectedSha256": sha256(external)})["result"]
    check(restore["changed"] is True and restore["sha256"] == sha256(original) and override.read_bytes() == original.encode("utf8"),
          "Restore did not recover original YAML bytes")
    history = local.request("POST", prefix + "history", target)["items"]
    check(len(history) == 2 and any(item["backupId"] == restore["backupId"] and item["sha256"] == sha256(external)
                                   and item["applied"] for item in history), "Restore did not preserve the external version")
    override_fields(local, route, flavor, "debug", secrets_to_check)
    outcome("production_profile_yaml", framework=flavor, real_defaults=True, config_precedence=True, sensitive_masked=True,
            restart_hint=True, bridge_required=False, remote_forbidden=True, exact_bom_crlf_comments_unknown_keys=True,
            unsafe_yaml_inputs_rejected=3, external_conflict_preserved=True, original_bytes_restored=True, backups=2)


def run(args, base):
    projects = prepare_projects(args.framework_sources, base)
    data = base / "私有配置 owner"
    log = base / "server.log"
    binary = base / args.server.name
    shutil.copyfile(args.server, binary)
    outcome("profile_owner_binary", sha256=digest(binary), copied_existing_build=True)
    checked_secrets = []
    with owned(binary, ["--data-dir", data, "--port", "0"], log) as owner:
        web = Client(ready(owner, log, timeout=60))
        web.request("POST", "auth/setup", {"token": (data / "bootstrap.secret").read_text().strip(),
                                           SECRET_FIELD: secrets.token_urlsafe(26)})
        local = Local(data)
        git = git_runtime(web, local, data, args.runtime_cache)
        for flavor, (project, original, checked) in projects.items():
            imported = PHASE03.task(local, "instances/import", {"name": project.name, "projectPath": str(project),
                                    "gitRuntimeId": git, "confirmed": True})["result"]
            check(imported["inspection"]["provider"] == flavor, "Production owner inferred the wrong framework")
            route = "instances/" + imported["instanceId"]
            default_fields(local, route, flavor)
            check(not list((project / "config/config").iterdir()), "Inspecting defaults created a user configuration")
            values = [secrets.token_urlsafe(24) for _ in range(3)]
            checked_secrets.extend(values)
            verify_yaml(local, web, route, flavor, project, values)
            check(all(digest(project / name) == expected and digest(original / name) == expected
                      for name, expected in checked.items()), "Owner modified a pinned default, source or input cache")
        local.request("POST", "owner/shutdown", {"confirmed": True})
        exit_code = owner.wait(timeout=25)
        check(exit_code == 0, "Owner failed graceful shutdown")
    diagnostics = log.read_text("utf8", errors="replace")
    check(not any(value in diagnostics for value in checked_secrets), "Owner diagnostics logged configuration secrets")
    outcome("profile_owner_shutdown", exit_code=exit_code, defaults_and_source_unchanged=True, secrets_not_in_owner_log=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--framework-sources", type=Path, required=True, help="Prior audited Phase 00 temporary framework cache")
    parser.add_argument("--runtime-cache", type=Path, required=True, help="Prior audited Phase 00 runtime archive cache")
    parser.add_argument("--server", type=Path, default=ROOT / "target/debug/tsukimi-server.exe")
    args = parser.parse_args()
    check(os.name == "nt", "This script verifies native Windows IPC")
    parent = Path(tempfile.gettempdir()).resolve(strict=True)
    for attribute, marker in (("framework_sources", "frameworks-"), ("runtime_cache", "tsukimi-phase00-assets-")):
        candidate = getattr(args, attribute).resolve(strict=True)
        check(candidate.parent == parent and marker in candidate.name and candidate.is_dir(), "Use an audited temporary cache, not a user project")
        setattr(args, attribute, candidate)
    args.server = args.server.resolve(strict=True)
    check(args.server.name == "tsukimi-server.exe" and args.server.is_file(), "Select an already-built Tsukimi production owner")
    base = Path(tempfile.mkdtemp(prefix="月见 p05-profile-", dir=parent)).resolve(strict=True)
    identity = base.stat()
    try:
        run(args, base)
    finally:
        cleanup(base, parent, identity)


if __name__ == "__main__":
    main()
