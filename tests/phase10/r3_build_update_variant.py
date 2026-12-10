"""Build a distinct 0.1.1 Desktop/Daemon pair and actual schema 15 in an isolated source copy."""

import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[2]
TARGET = "x86_64-pc-windows-msvc"


def replace(path, old, new):
    text = path.read_text(encoding="utf8")
    if text.count(old) != 1:
        raise RuntimeError(f"Expected exactly one version fixture anchor in {path.name}")
    path.write_text(text.replace(old, new), encoding="utf8")


def main(parent, daemon_pairs):
    parent = parent.resolve(strict=True)
    if not parent.is_relative_to(ROOT / "target"):
        raise RuntimeError("Use a dedicated parent under the repository target directory")
    work = Path(tempfile.mkdtemp(prefix="r3-update-build-", dir=parent))
    print("buildWorkspace=" + str(work), flush=True)
    source = work / "source"
    source.mkdir()
    for file in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml"):
        shutil.copyfile(ROOT / file, source / file)
    excluded = shutil.ignore_patterns("target", "node_modules", "dist", ".git", "__pycache__", "gen")
    for folder in ("apps", "crates", "manifests", "packages", "schemas"):
        shutil.copytree(ROOT / folder, source / folder, ignore=excluded)
    shutil.copytree(ROOT / "apps/frontend/dist", source / "apps/frontend/dist")
    shutil.copytree(ROOT / "packages/manager-bridge/dist", source / "packages/manager-bridge/dist")
    for file in ("apps/desktop/Cargo.toml", "apps/desktop/tauri.conf.json"):
        replace(source / file, '"0.1.0"', '"0.1.1"')
    for file in ("crates/service/Cargo.toml", "apps/daemon/Cargo.toml"):
        replace(source / file, "\nversion.workspace = true", '\nversion = "0.1.1"')
    migration = '    include_str!("../migrations/0014_instance_isolation.sql"),'
    replace(source / "crates/core/src/lib.rs", migration, migration + '\n    include_str!("../migrations/0015_r3_probe.sql"),')
    (source / "crates/core/migrations/0015_r3_probe.sql").write_text(
        "ALTER TABLE settings ADD COLUMN r3_probe_generation TEXT NOT NULL DEFAULT 'r3-updated';\n", encoding="utf8")

    base = work / "base"
    base.mkdir()
    candidate = work / "candidate"
    candidate.mkdir()
    owner = ROOT / "target/release/tsukimi-daemon.exe"
    installed_owner = daemon_pairs / "base" / owner.name if daemon_pairs else owner
    desktop_target = ROOT / "apps/desktop/target"
    gui = desktop_target / TARGET / "release/tsukimi-desktop.exe"
    for artifact in (installed_owner, gui):
        shutil.copyfile(artifact, base / artifact.name)
    if daemon_pairs:
        shutil.copyfile(daemon_pairs / "candidate" / owner.name, candidate / owner.name)
    else:
        subprocess.run(["cargo", "+stable", "build", "--release", "--offline", "-p", "tsukimi-daemon",
                        "--target-dir", ROOT / "target"], cwd=source, check=True)
        shutil.copyfile(owner, candidate / owner.name)
    subprocess.run(["cargo", "+stable", "build", "--release", "--offline", "--target", TARGET,
                    "--features", "update-test-channel", "--target-dir", desktop_target,
                    "--manifest-path", source / "apps/desktop/Cargo.toml"], cwd=source, check=True)
    shutil.copyfile(gui, candidate / gui.name)
    print(json.dumps({"base": str(base), "candidate": str(candidate), "baseVersion": "0.1.0", "candidateVersion": "0.1.1"}, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--temp-parent", required=True, type=Path)
    parser.add_argument("--daemon-pairs", type=Path, help="reuse both Daemons from an earlier isolated variant build with unchanged Rust owner code")
    options = parser.parse_args()
    main(options.temp_parent, options.daemon_pairs.resolve(strict=True) if options.daemon_pairs else None)
