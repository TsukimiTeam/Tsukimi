"""Local, foreground VMware UI driver; not the official Computer Use plugin.

Run with target/r5/desktop-tools/Scripts/python.exe. Never supply credentials.
Only the configured VM's existing Workstation window is accepted. Every action
rechecks focus, and screenshots contain only that window. No background service.
"""
import argparse
import ctypes
from ctypes import wintypes
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import time
import uuid

import host

ctypes.windll.user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
import mss
from PIL import Image
import win32api
import win32clipboard
import win32con
import win32gui
import win32process
from pywinauto import Desktop, keyboard, mouse


def process_path(pid):
    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.QueryFullProcessImageNameW.argtypes = [wintypes.HANDLE, wintypes.DWORD,
                                                wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)]
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    handle = kernel.OpenProcess(0x1000, False, pid)
    host.require(bool(handle), 'Cannot verify window process')
    try:
        buffer = ctypes.create_unicode_buffer(32768)
        size = wintypes.DWORD(len(buffer))
        host.require(kernel.QueryFullProcessImageNameW(handle, 0, buffer, ctypes.byref(size)),
                     'Cannot verify window executable')
        return Path(buffer.value)
    finally:
        kernel.CloseHandle(handle)


def selected_window(cfg):
    title = cfg['vmName'] + ' - VMware Workstation'
    handles = []
    win32gui.EnumWindows(lambda h, _: handles.append(h) if win32gui.IsWindowVisible(h)
                         and win32gui.GetWindowText(h) == title else None, None)
    host.require(len(handles) == 1, 'Selected VMware window must be visible and unique')
    handle = handles[0]
    pid = win32process.GetWindowThreadProcessId(handle)[1]
    host.require(process_path(pid) == Path(cfg['vmrun']).with_name('vmware.exe'),
                 'Unexpected VMware executable')
    window = Desktop(backend='win32').window(handle=handle)
    if window.is_minimized():
        window.restore()
    window.set_focus()
    time.sleep(0.3)
    require_focus(handle, title)
    return handle, title


def require_focus(handle, title):
    host.require(win32gui.GetForegroundWindow() == handle and
                 win32gui.GetWindowText(handle) == title, 'Selected VM lost foreground; action cancelled')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['capture', 'click', 'keys', 'paste', 'read-clipboard'])
    parser.add_argument('--config', type=Path, default=Path(__file__).with_name('config.local.json'))
    parser.add_argument('--x', type=int)
    parser.add_argument('--y', type=int)
    parser.add_argument('--keys')
    parser.add_argument('--text-file', type=Path)
    parser.add_argument('--expected-prefix')
    parser.add_argument('--settle', type=float, default=1.0)
    args = parser.parse_args()
    host.require(0 <= args.settle <= 10, 'Settle outside budget')
    cfg = host.config(args.config)
    handle, title = selected_window(cfg)
    left, top, right, bottom = win32gui.GetWindowRect(handle)
    record = {'at': datetime.now(timezone.utc).isoformat(), 'vmName': cfg['vmName'],
              'guestUuid': cfg['guestUuid'], 'action': args.action, 'pid': win32process.GetWindowThreadProcessId(handle)[1]}
    require_focus(handle, title)
    clipboard_value = None
    if args.action == 'click':
        host.require(args.x is not None and args.y is not None and
                     0 <= args.x < right-left and 0 <= args.y < bottom-top, 'Click outside selected window')
        mouse.click(coords=(left+args.x, top+args.y))
        record.update(x=args.x, y=args.y)
    elif args.action == 'keys':
        host.require(args.keys is not None and len(args.keys) <= 100, 'Invalid key sequence')
        keyboard.send_keys(args.keys, pause=0.05, vk_packet=False)
        record['keys'] = args.keys
    elif args.action == 'paste':
        source = host.normal(args.text_file)
        host.require(source.is_relative_to(host.ROOT / 'target/r5') and source.stat().st_size <= 128 << 10,
                     'Text must be a reviewed non-secret file in target/r5, at most 128 KiB')
        value = source.read_text(encoding='utf-8-sig')
        win32clipboard.OpenClipboard()
        try:
            win32clipboard.EmptyClipboard()
            win32clipboard.SetClipboardText(value, win32con.CF_UNICODETEXT)
        finally:
            win32clipboard.CloseClipboard()
        time.sleep(0.3)
        require_focus(handle, title)
        keyboard.send_keys('^v', pause=0.05, vk_packet=False)
        record['inputSha256'] = hashlib.sha256(value.encode()).hexdigest()
    elif args.action == 'read-clipboard':
        host.require(args.expected_prefix and args.expected_prefix.startswith('TSUKIMI_R5_'),
                     'Explicit test evidence prefix required')
        win32clipboard.OpenClipboard()
        try:
            value = win32clipboard.GetClipboardData(win32con.CF_UNICODETEXT)
        finally:
            win32clipboard.CloseClipboard()
        host.require(len(value) <= 1 << 20 and value.startswith(args.expected_prefix),
                     'Clipboard does not contain expected test evidence; contents not exported')
        clipboard_value = value
    time.sleep(args.settle)
    require_focus(handle, title)
    out = host.normal(Path(cfg['evidenceRoot']) / 'desktop-control', False)
    out.mkdir(parents=True, exist_ok=True)
    name = datetime.now().strftime('%Y%m%d-%H%M%S-') + uuid.uuid4().hex[:8]
    with mss.mss() as capture:
        display = capture.monitors[0]
        x, y = max(left, display['left']), max(top, display['top'])
        w = min(right, display['left']+display['width'])-x
        h = min(bottom, display['top']+display['height'])-y
        host.require(w > 0 and h > 0, 'Window outside active desktop')
        pixels = capture.grab({'left': x, 'top': y, 'width': w, 'height': h})
        screenshot = out / (name + '.png')
        Image.frombytes('RGB', pixels.size, pixels.rgb).save(screenshot)
    record.update(screenshot=str(screenshot), width=w, height=h, windowOffset=[x-left, y-top])
    if clipboard_value is not None:
        payload = out / (name + '.txt')
        payload.write_text(clipboard_value, encoding='utf-8')
        record['clipboardEvidence'] = str(payload)
    host.write_json(out / (name + '.json'), record)
    print(json.dumps(record, ensure_ascii=False))


if __name__ == '__main__':
    main()
