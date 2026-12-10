import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

from smoke import (
    daemon_handle, invoke_menu, private_test_tree, ready_window, require, respond, send_message,
    terminate, title, until, wait, window_visible,
)

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from package_windows import DAEMON, DESKTOP, checked_payloads, checksum

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tests/phase03"))
from e2e import Local


@contextlib.contextmanager
def launch(directory, *arguments):
    with tempfile.TemporaryFile(dir=directory.parent) as log:
        process = subprocess.Popen([directory / DESKTOP, *arguments], cwd=directory,
                                   stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                   creationflags=subprocess.CREATE_NO_WINDOW)
        try:
            yield process
        finally:
            if process.poll() is None:
                process.kill()
                process.wait(timeout=5)


def health_window(process):
    require(process.poll() is None, "desktop exited before real shared SDK health")
    window = ready_window(process)
    return window if window and window_visible(window) else None


def identity(data):
    try:
        with (data / "discovery.json").open(encoding="utf8") as stream:
            record = json.load(stream)
    except FileNotFoundError:
        return None
    return record["serverPid"], record["ownerGeneration"]


def identity_during_start(data, process):
    require(process.poll() is None, "desktop exited before the portable owner published discovery")
    try:
        return identity(data)
    except PermissionError:
        return None


def stop(process, window, data, owner, observed, from_close=False):
    respond(process, window, accept=True, from_close=from_close)
    require(process.wait(timeout=130) == 0, "confirmed GUI shutdown failed")
    verify_stopped(data, owner, observed)


def verify_stopped(data, owner, observed):
    require(wait(owner, 5000) == 0 and identity(data) is None, "owned daemon survived confirmed shutdown")
    receipt = json.loads((data / "owner.shutdown.result.json").read_text("utf8"))
    require(receipt == {"serverPid": observed[0], "ownerGeneration": observed[1],
                        "status": "succeeded", "errorCode": None}, "missing same-generation success receipt")


def relay(directory, gui, window):
    require(send_message(window, 0x0010, 0, 0), "cannot close the owned test HWND")
    until(lambda: not window_visible(window), "close did not hide the owned GUI")
    alias = directory / "DATA"
    require(os.path.samefile(directory / "data", alias), "case alias did not address the same owned directory")
    with launch(directory, "--data-dir", alias) as duplicate:
        require(duplicate.wait(timeout=12) == 0, "same-root launch did not relay and exit")
    until(lambda: window_visible(window), "the same-root launch did not restore the original window")
    require(gui.poll() is None, "window activation ended the original GUI")


def exercise(directory, initial, enable_notification_test=False):
    data = directory / "data"
    with contextlib.ExitStack() as stack:
        owner = None
        observed = None
        try:
            with launch(directory) as gui:
                observed = until(lambda: identity_during_start(data, gui),
                                 "portable discovery did not become readable in the selected data directory", 35)
                owner = stack.enter_context(daemon_handle(observed[0], directory / DAEMON))
                window = until(lambda: health_window(gui), "no real SDK health after portable launch", 35)
                if initial:
                    relay(directory, gui, window)
                    require(identity(data) == observed and wait(owner, 0) == 258,
                            "window activation changed daemon or GUI ownership")
                    if enable_notification_test:
                        invoke_menu(window, "Test desktop notification")
                        until(lambda: "Windows notification requested" in title(window), "The Windows shell did not accept the test notification")
                        print(json.dumps({"windows_shell_notification_accepted": True}), flush=True)
                    respond(gui, window, accept=False)
                    require(gui.poll() is None and wait(owner, 0) == 258 and identity(data) == observed
                            and not (data / "owner.shutdown.result.json").exists(), "No changed owner lifecycle")
                    invoke_menu(window, "Exit GUI, keep daemon")
                    require(gui.wait(timeout=12) == 0 and wait(owner, 0) == 258, "GUI-only exit stopped the owner")
                    print(json.dumps({"sdk_health": True, "marker_selected_data": True, "close_to_tray": True,
                                      "same_directory_case_alias": True, "duplicate_exited": True,
                                      "original_window_restored": True, "native_no_preserved_owner": True,
                                      "gui_only_exit_preserved_owner": True}), flush=True)
                else:
                    require(Local(data).request("POST", "owner/shutdown", {"confirmed": True}) == {"stopping": True},
                            "private IPC owner did not accept orderly shutdown")
                    verify_stopped(data, owner, observed)
                    relay(directory, gui, window)
                    require(identity(data) is None, "activation inadvertently restarted the offline daemon")
                    invoke_menu(window, "Exit GUI, keep daemon")
                    require(gui.wait(timeout=12) == 0, "GUI with an offline owner did not exit normally")
                    print(json.dumps({"offline_owner_gui_restored": True,
                                      "activation_did_not_start_daemon": True}), flush=True)
                    return observed[1]
            preference = data / "desktop-close.json"
            preference.write_text('"keepDaemon"', encoding="utf8")
            with launch(directory) as reopened:
                window = until(lambda: health_window(reopened), "second real WebView did not attach", 35)
                require(identity(data) == observed, "GUI reopen replaced the portable daemon")
                require(send_message(window, 0x0010, 0, 0), "cannot close the reopened window")
                require(reopened.wait(timeout=12) == 0 and wait(owner, 0) == 258 and identity(data) == observed,
                        "Persisted keep-daemon close behavior changed owner lifecycle")
            preference.write_text('"stopOwner"', encoding="utf8")
            with launch(directory) as reopened:
                window = until(lambda: health_window(reopened), "third real WebView did not attach", 35)
                respond(reopened, window, accept=False, from_close=True)
                require(reopened.poll() is None and window_visible(window) and identity(data) == observed,
                        "Rejecting a close-triggered stop did not preserve the GUI and owner")
                stop(reopened, window, data, owner, observed, from_close=True)
                preference.write_text('"tray"', encoding="utf8")
                print(json.dumps({"sdk_reopen_same_owner": True, "native_confirm_default_no": True,
                                  "native_yes_same_generation_receipt": True,
                                  "persisted_keep_daemon_close": True, "persisted_stop_owner_close": True}), flush=True)
                return observed[1]
        finally:
            handles = [owner] if owner is not None else []
            if (discovered := identity(data)) is not None and (owner is None or discovered != observed):
                handles.append(stack.enter_context(daemon_handle(discovered[0], directory / DAEMON)))
            for handle in handles:
                if wait(handle, 0) == 258:
                    require(terminate(handle, 0) and wait(handle, 5000) == 0, "cannot clean up verified test owner")


def relocate(source, destination, private_root):
    require(source.resolve(strict=True) == source and source.parent == destination.parent == private_root
            and private_root.resolve(strict=True) == private_root and not os.path.lexists(destination),
            "migration source or target escaped the private test tree")
    observed = source.stat(follow_symlinks=False)

    def attempt():
        require(source.resolve(strict=True) == source and not os.path.lexists(destination), "migration path changed")
        current = source.stat(follow_symlinks=False)
        require((current.st_dev, current.st_ino) == (observed.st_dev, observed.st_ino), "migration directory replaced")
        try:
            source.rename(destination)
            return True
        except OSError as error:
            if error.winerror not in (5, 32, 33):
                raise
            return False

    until(attempt, "portable directory held after GUI and daemon exit", 20)


def run(archive_path, approved_digest, notification=False):
    with archive_path.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
        require(digest == approved_digest, "outer ZIP digest does not match this local build")
        stream.seek(0)
        payloads = checked_payloads(stream)
    with private_test_tree() as root:
        original = root / "月见 便携 初始"
        original.mkdir()
        for name, payload in payloads.items():
            with (original / name).open("xb") as stream:
                stream.write(payload)
        require(not (original / "data").exists(), "archive prepopulated portable data")
        with launch(original, "--test-hidden") as invalid_launch:
            require(invalid_launch.wait(timeout=8) != 0, "portable package accepts a dev-only probe")
        require(not (original / "data").exists(), "rejecting dev arguments touched portable data")
        generation = exercise(original, initial=True, enable_notification_test=notification)
        relative_database = Path("data/state/manager.sqlite")
        database_hash = checksum((original / relative_database).read_bytes())
        moved = root / "月见 便携 已迁移"
        relocate(original, moved, root)
        require(checksum((moved / relative_database).read_bytes()) == database_hash,
                "actual SQLite database bytes did not survive the move")
        require(exercise(moved, initial=False) != generation and not original.exists(),
                "migration did not start its own new owner with the moved root")
        with contextlib.closing(sqlite3.connect((moved / relative_database).as_uri() + "?mode=ro", uri=True)) as database:
            require(database.execute("PRAGMA quick_check").fetchone() == ("ok",), "relocated SQLite failed consistency check")
            migrations = database.execute("SELECT COUNT(*) FROM schema_migrations").fetchone()[0]
            require(migrations >= 9, "relocated database lacks Phase 07 migrations")
        print(json.dumps({"archive_sha256": digest, "portable_members_verified": len(payloads),
                          "development_probe_disabled": True, "stopped_before_rename": True,
                          "migrated_actual_database": True, "relocated_sdk_health": True,
                          "relocated_database_quick_check": "ok", "applied_migrations": migrations}), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Run the approved unsigned test ZIP in an isolated Windows GUI tree.")
    parser.add_argument("archive", type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--notification", action="store_true", help="Request a Windows shell test notification")
    options = parser.parse_args()
    run(options.archive.resolve(strict=True), options.sha256, options.notification)
