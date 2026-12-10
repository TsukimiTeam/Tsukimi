"""Local consistency check for the archived Phase 00 results; does not re-run the probes."""

import argparse
import ast
import json
import re
import shutil
import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
DOCS = ROOT / "docs"
EVIDENCE = DOCS / "evidence" / "phase-00"
PROBES = ROOT / "tests" / "phase00"


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def rows(name):
    return [json.loads(line) for line in (EVIDENCE / name).read_text(encoding="utf-8-sig").splitlines() if line]


def check_dispatch():
    records = rows("framework-dispatch.ndjson")
    require(any(row["check"] == "private-redis" and row["pidMatched"] and row["directoryMatched"]
                for row in records), "missing dispatch Redis ownership evidence")
    commands = [row for row in records if row["check"] == "stdin-dispatch"]
    intents = [row for row in records if row["check"] == "persisted-intent"]
    expected = [("#重启", "restart", 0, False), ("#停机", "exit", 255, True)]
    require(len(commands) == len(intents) == len(expected), "missing command or stored intent")
    for command, intent, (text, reason, code, is_exit) in zip(commands, intents, expected):
        observed = command["observations"]
        require(command["action"] == text and command["code"] == code
                and {"input": text, "adapter": "stdin"} in observed and {"reason": reason} in observed
                and any(event.get("ready") and event.get("configuredStdinMaster") and event.get("httpListening") is False
                        for event in observed), f"unexpected dispatcher observations for {text}")
        require(intent["user"] == intent["bot"] == "stdin" and intent["isExit"] is is_exit,
                f"unexpected stored intent for {text}")
    require(records[-1].get("privateTreeRemoved") is True, "missing dispatch cleanup result")
    return len(commands)


def check_redis(name):
    records = rows(name)
    for cycle in (1, 2):
        checks = {row["check"]: row for row in records if row.get("cycle") == cycle}
        require(checks["tcp-owner"]["matches_live_child"], f"{name}: missing Redis socket owner")
        auth = checks["authenticated-foreground"]
        require(auth["canonical_directory_matches"] and auth["private_directory_marker_matches"]
                and auth["unauthenticated"].startswith("-NOAUTH") and auth["ping"] == "PONG",
                f"{name}: incomplete authentication or directory check")
        require(checks["get"]["matched_generated_unicode_value"] and checks["graceful-stop"]["exit_code"] == 0
                and checks["graceful-stop"]["rdb_bytes"] > 5, f"{name}: incomplete save or readback")
    require(records[-1].get("generated_temp_tree_removed") is True, f"{name}: missing Redis cleanup result")


def check(phase00_only=False):
    if phase00_only:
        pages = [DOCS / name for name in ("PRD.md", "ARCHITECTURE.md", "DEVELOPMENT_STATUS.md", "FEASIBILITY.md",
                                        "acceptance/phase-00.md", "decisions/0001-transport.md",
                                        "decisions/0002-lifecycle.md", "decisions/0003-storage-and-providers.md")]
        pages.extend(EVIDENCE.rglob("*.md"))
    else:
        pages = [page for page in DOCS.rglob("*.md") if "planning" not in page.relative_to(DOCS).parts]
    docs = [ROOT / "AGENTS.md", *pages, *PROBES.rglob("*.md")]
    links = 0
    for doc in docs:
        for link in re.findall(r"\[[^]\n]+\]\(([^)\n]+)\)", doc.read_text(encoding="utf-8")):
            if link.startswith(("https://", "http://", "#")):
                continue
            relative = link.split("#", 1)[0]
            path = (doc.parent / relative).resolve()
            require(path.is_relative_to(ROOT) and path.exists(), f"missing reference: {doc.name} -> {link}")
            links += 1
    requirements = re.findall(r"^\| (TS-\d{3}) \|", (DOCS / "PRD.md").read_text(encoding="utf-8"), re.M)
    require(requirements == [f"TS-{number:03}" for number in range(1, 36)], "requirement index mismatch")
    for entry in EVIDENCE.glob("*.json"):
        json.loads(entry.read_text(encoding="utf-8-sig"))
    frameworks = rows("framework-results.ndjson")
    expected = {"trss:bridge", "miao:bridge", "trss:static", "trss:static-fork", "miao:dynamic",
                "trss:restart", "trss:exit"}
    require(len(frameworks) == len(expected) and {row["mode"] for row in frameworks if row["status"] == "passed"} == expected,
            "documented framework outcomes not found")
    for row in frameworks:
        if row["mode"].endswith(":bridge"):
            require((row["accepted"], row["rejected"]) == (2, 1) and row["detail"][0]["upstreamPriority"],
                    "missing loader registration or handshake result")
    stdin_rows = rows("framework-stdin-verified.ndjson")
    require(any(row["mode"] == "trss:stdin" and row["status"] == "passed"
                and row["detail"][0]["upstreamEvent"] == "message.private" and row["detail"][0]["replyHadMessageId"]
                and row["detail"][0]["historyReadBack"] for row in stdin_rows), "missing stdin adapter result")
    dispatch_commands = check_dispatch()
    for name in ("runtime-redis.jsonl", "runtime-redis-verified.jsonl"):
        check_redis(name)
    require(sum("observed_entries" in row for row in rows("runtime-archives.jsonl")) == 5, "archive count mismatch")
    require(sum("commit" in row for row in rows("platform-upstreams.jsonl")) == 6, "upstream snapshot incomplete")
    for script in PROBES.rglob("*.py"):
        ast.parse(script.read_text(encoding="utf-8"), filename=str(script.relative_to(ROOT)))
    node = shutil.which("node")
    require(node, "Node is required for syntax-only validation")
    scripts = sorted(file for file in PROBES.rglob("*") if file.suffix in {".cjs", ".mjs"})
    for script in scripts:
        subprocess.run([node, "--check", script], check=True, timeout=15)
    scope = "phase00" if phase00_only else "repository"
    print(f"snapshot_consistency=ok scope={scope} requirements={len(requirements)} local_links={links} "
          f"module_cases={len(frameworks)} stdin_cases={len(stdin_rows)} dispatch_commands={dispatch_commands} "
          f"js_syntax={len(scripts)} python_syntax={len(list(PROBES.rglob('*.py')))}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--phase00-only", action="store_true", help="check baseline documents and Phase 00 evidence only")
    check(phase00_only=parser.parse_args().phase00_only)
