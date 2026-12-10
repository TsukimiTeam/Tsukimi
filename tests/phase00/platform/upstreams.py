import concurrent.futures
import hashlib
import json
import os
import re
import subprocess
import urllib.request
import zipfile
from datetime import datetime, timezone
from io import BytesIO


SOURCES = (
    ("valkey-io/valkey", "refs/tags/9.2.1", ["COPYING"]),
    ("puppeteer/puppeteer", "refs/tags/puppeteer-v26.0.0", ["LICENSE", "packages/puppeteer/package.json"]),
    ("tauri-apps/tauri", "refs/tags/tauri-v2.13.0", ["LICENSE-APACHE-2.0", "LICENSE-MIT", "crates/tauri/Cargo.toml"]),
    ("nodejs/unofficial-builds", "HEAD", ["LICENSE", "README.md"]),
    ("GoogleChromeLabs/chrome-for-testing", "HEAD", ["LICENSE", "README.md"]),
    ("YunzaiDocs/Yunzai-Docs", "refs/heads/master", ["LICENSE", "src/get-started/prepare.md", "src/get-started/command.md", "src/get-started/install.md"]),
)

PINS = {
    "valkey-io/valkey": "d1a551720f5feb1a2ff5b9a7b5e22520ae77eeef",
    "puppeteer/puppeteer": "273cca54f7e158685478cd3ac931fd2c8f6e12e5",
    "tauri-apps/tauri": "9379ff12ec0d87b969bb3e845acc5e34f19f5b31",
    "nodejs/unofficial-builds": "0dc636c52ebd3796f4c52c891fa095ca22600cd8",
    "GoogleChromeLabs/chrome-for-testing": "0352cd65b8f3e0228042b93c5bfdc716c5c69d2f",
    "YunzaiDocs/Yunzai-Docs": "394cda235088ab23d19ba2af006898010e36645d",
}


def fetch(url, limit=4 * 1024 * 1024):
    request = urllib.request.Request(url, headers={"User-Agent": "Tsukimi-Phase00-source-audit"})
    with urllib.request.urlopen(request, timeout=25) as response:
        if not response.geturl().startswith("https://"):
            raise ValueError("unexpected redirect")
        data = response.read(limit + 1)
        if len(data) > limit:
            raise ValueError("response exceeds audit size budget")
        return data


def snapshot(entry):
    repo, ref, files = entry
    result = {"repository": repo, "query": ref, "files": {}}
    outcome = subprocess.run(["git", "-c", "credential.helper=", "ls-remote", "--symref",
                              f"https://github.com/{repo}.git", ref, ref + "^{}"],
                             capture_output=True, text=True, timeout=55,
                             env=dict(os.environ, GIT_TERMINAL_PROMPT="0"), check=True)
    refs = dict((line.split("\t")[1], line.split("\t")[0]) for line in outcome.stdout.splitlines())
    current = refs.get(ref + "^{}", refs[ref])
    if not re.fullmatch(r"[0-9a-f]{40}", current):
        raise ValueError(f"invalid resolved commit: {current}")
    commit = PINS[repo]
    result["commit"] = commit
    result["observed_ref_commit"] = current
    if ref.startswith("refs/tags/") and current != commit:
        raise ValueError(f"{ref} does not match the reviewed tag")
    for filename in files:
        if repo == "nodejs/unofficial-builds" and filename == "LICENSE":
            source = f"https://codeload.github.com/{repo}/zip/{commit}"
            payload = fetch(source)
            with zipfile.ZipFile(BytesIO(payload)) as archive:
                if archive.comment.decode("ascii") != commit:
                    raise ValueError("unofficial-builds archive has an unexpected object ID")
                names = [name for name in archive.namelist() if
                         re.search(r"(?:^|/)(?:licen[cs]e|copying|copyright|notice)[^/]*$", name, re.I)]
                result["license_file_inventory"] = {"archive": source, "entries": len(archive.infolist()),
                                                    "matching_names": names, "sha256": hashlib.sha256(payload).hexdigest()}
            continue
        url = f"https://raw.githubusercontent.com/{repo}/{commit}/{filename}"
        try:
            data = fetch(url)
        except (OSError, ValueError) as error:
            result["files"][filename] = {"error": str(error), "url": url}
            continue
        row = {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(), "url": url}
        text = data.decode("utf-8", errors="replace")
        if filename.endswith("/package.json"):
            package = json.loads(text)
            row.update({key: package.get(key) for key in ("name", "version", "license", "engines")})
        elif filename.startswith(("COPYING", "LICENSE")):
            row["first_nonempty_lines"] = [line.strip() for line in text.splitlines() if line.strip()][:3]
        elif filename.endswith("Cargo.toml"):
            row["metadata"] = re.findall(r"^(?:license|version|rust-version)\s*=\s*[^\n]+", text, re.MULTILINE)[:4]
        result["files"][filename] = row
    return result


if __name__ == "__main__":
    errors = []
    print(json.dumps({"observed_utc": datetime.now(timezone.utc).isoformat()}), flush=True)
    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
        for entry, job in [(item, pool.submit(snapshot, item)) for item in SOURCES]:
            try:
                record = job.result()
                if any("error" in item for item in record["files"].values()):
                    errors.append(entry[0])
            except Exception as error:
                record = {"repository": entry[0], "error": str(error)}
                errors.append(entry[0])
            print(json.dumps(record, ensure_ascii=False), flush=True)
    raise SystemExit(int(bool(errors)))
