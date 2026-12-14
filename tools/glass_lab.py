#!/usr/bin/env python3
"""Two real Wayland surfaces for the nested compositor optical test.
No Pillow, GTK, hks-shell or additional graphics dependencies.
"""
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import time
import zlib

ROOT = Path(__file__).resolve().parents[1]
NIRI = ROOT / "target/release/niri"
BG = "hks-glass-background"
LENS = "hks-glass-test"

def chunk(name, data):
    return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data) & 0xffffffff)

def make_grid(path):
    w, h = 1200, 800
    palette = [(246, 198, 102), (119, 205, 176), (85, 180, 218), (174, 151, 211)]
    rows = bytearray()
    for y in range(h):
        rows.append(0)
        for x in range(w):
            if y < 288:
                c = palette[min(x // 300, 3)]
            elif y < 560:
                c = (244, 246, 249)
            else:
                c = (45, 50, 62)
            if x % 120 < 2 or y % 120 < 2:
                c = tuple(round(v * 0.55 + 12) for v in c)
            elif x % 24 == 0 or y % 24 == 0:
                c = tuple(round(v * 0.78 + 12) for v in c)
            rows.extend(c)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB",w,h,8,2,0,0,0))
                     + chunk(b"IDAT", zlib.compress(rows, 6)) + chunk(b"IEND", b""))

def kitty(app_id, options, env):
    args = ["kitty", "--config", "NONE", "--class", app_id,
            "-o", "linux_display_server=wayland",
            "-o", "window_padding_width=0",
            "-o", "window_margin_width=0",
            "-o", "hide_window_decorations=yes",
            "-o", "background_tint=0",
            "-o", "cursor_blink_interval=0"]
    for k, v in options.items():
        args += ["-o", f"{k}={v}"]
    # Hide the cursor and avoid shell prompts. Keep the Wayland surface alive.
    return subprocess.Popen(args + ["sh", "-c", "printf '\\033[?25l'; exec sleep infinity"], env=env)

def wait_window(app_id, process, env):
    end = time.monotonic() + 15
    while time.monotonic() < end and process.poll() is None:
        try:
            result = subprocess.run([str(NIRI), "msg", "--json", "windows"],
                                    env=env, capture_output=True, text=True, timeout=2, check=True)
            windows = json.loads(result.stdout)
            if any(w.get("app_id") == app_id for w in windows):
                return
        except (OSError, ValueError, subprocess.SubprocessError, AttributeError):
            pass
        time.sleep(0.15)
    raise RuntimeError(f"window did not appear in nested compositor: {app_id}")

def main():
    if not os.environ.get("WAYLAND_DISPLAY") or not os.environ.get("NIRI_SOCKET"):
        raise RuntimeError("Run via the nested niri startup command, not on the host.")
    env = os.environ.copy()
    env.pop("KITTY_WINDOW_ID", None)
    env.pop("KITTY_LISTEN_ON", None)
    env.pop("WAYLAND_SOCKET", None)
    processes = []
    with tempfile.TemporaryDirectory(prefix="niri-lg-grid-") as tmp:
        try:
            grid = Path(tmp) / "grid.png"
            make_grid(grid)
            bg = kitty(BG, {"background_image": str(grid), "background_image_layout": "scaled",
                            "background_opacity": "1.0", "background": "#ffffff"}, env)
            processes.append(bg)
            wait_window(BG, bg, env)
            lens = kitty(LENS, {"background_opacity": "0.025", "background": "#ffffff",
                               "font_size": "6"}, env)
            processes.append(lens)
            wait_window(LENS, lens, env)
            print("[glass-lab] Ready. Ctrl+LMB: move lens; Ctrl+arrows: nudge focused lens. Ctrl+Shift+E: quit nested niri.", flush=True)
            while all(p.poll() is None for p in processes):
                time.sleep(0.25)
        finally:
            for p in processes:
                if p.poll() is None:
                    p.terminate()

if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print(f"[glass-lab] {exc}", file=sys.stderr, flush=True)
        sys.exit(1)
