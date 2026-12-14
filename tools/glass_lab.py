#!/usr/bin/env python3
"""Two real Wayland surfaces for the nested compositor optical test.
No Pillow, GTK, hks-shell or additional graphics dependencies.
"""
import json
import os
import queue
import threading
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
    print(f"[glass-lab] Starting {app_id} on {env['WAYLAND_DISPLAY']}", flush=True)
    return subprocess.Popen(args + ["sh", "-c", "printf '\\033[?25l'; exec sleep infinity"], env=env)

def ipc_windows(env):
    result = subprocess.run([str(NIRI), "msg", "--json", "windows"],
                            env=env, capture_output=True, text=True, timeout=2, check=True)
    return json.loads(result.stdout)

def action(env, name, window_id, *args):
    command = [str(NIRI), "msg", "action", name, "--id", str(window_id), *args]
    print(f"[glass-lab] IPC: {command[3:]}", flush=True)
    subprocess.run(command, env=env, timeout=5, check=True)

def wait_window(app_id, process, env):
    end = time.monotonic() + 30
    last = "no IPC response"
    while time.monotonic() < end and process.poll() is None:
        try:
            windows = ipc_windows(env)
            last = repr([(w.get("id"), w.get("app_id"), w.get("is_floating")) for w in windows])
            for w in windows:
                if w.get("app_id") == app_id:
                    print(f"[glass-lab] Mapped {app_id}: {last}", flush=True)
                    return w
        except (OSError, ValueError, subprocess.SubprocessError, AttributeError) as exc:
            last = str(exc)
        time.sleep(0.15)
    raise RuntimeError(f"window did not appear: {app_id}; kitty exit={process.poll()}; last IPC: {last}")

def prepare_lens(window, env):
    window_id = window["id"]
    # IPC can expose a newly mapped window before floating state is refreshed.
    # Wait briefly, then use an idempotent explicit layout action, never toggle.
    deadline = time.monotonic() + 0.8
    while not window.get("is_floating") and time.monotonic() < deadline:
        time.sleep(0.1)
        window = next(w for w in ipc_windows(env) if w["id"] == window_id)
    if not window.get("is_floating"):
        action(env, "move-window-to-floating", window_id)
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        window = next(w for w in ipc_windows(env) if w["id"] == window_id)
        if window.get("is_floating"):
            break
        time.sleep(0.1)
    else:
        raise RuntimeError(f"lens remains tiled: {window}")
    action(env, "set-window-width", window_id, "240")
    action(env, "set-window-height", window_id, "96")
    # Place lens near upper-left grid band rather than in a potentially hidden column.
    action(env, "move-floating-window", window_id, "--x=120", "--y=100")
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        window = next(w for w in ipc_windows(env) if w["id"] == window_id)
        size = window.get("layout", {}).get("window_size")
        if window.get("is_floating") and size and abs(size[0]-240)<=4 and abs(size[1]-96)<=4:
            print(f"[glass-lab] Floating lens confirmed: id={window_id}, layout={window['layout']}", flush=True)
            return
        time.sleep(0.1)
    raise RuntimeError(f"lens size not confirmed: {window}")

def launch_nested():
    """Supervise a new compositor and its clients without Niri's silent spawner."""
    if not os.environ.get("WAYLAND_DISPLAY") and not os.environ.get("DISPLAY"):
        raise RuntimeError("Run from a terminal inside the current graphical session.")
    if not NIRI.is_file():
        raise RuntimeError(f"Missing compiled compositor: {NIRI}")
    host_env = os.environ.copy()
    host_env["NIRI_DISABLE_SYSTEM_MANAGER_NOTIFY"] = "1"
    host_env["HKS_GLASS_LAB_HIDE_HOST_CURSOR"] = "1"
    host_env.pop("NIRI_SOCKET", None)
    host_env.pop("WAYLAND_SOCKET", None)
    nested = subprocess.Popen(
        [str(NIRI), "--config", str(ROOT / "hks-glass-lab.kdl")],
        cwd=ROOT, env=host_env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        text=True, errors="replace", bufsize=1,
    )
    lines = queue.Queue()
    def relay():
        for line in nested.stdout:
            print(line, end="", flush=True)
            if "listening on Wayland socket:" in line:
                lines.put(("WAYLAND_DISPLAY", line.split("listening on Wayland socket:",1)[1].strip()))
            if "IPC listening on:" in line:
                lines.put(("NIRI_SOCKET", line.split("IPC listening on:",1)[1].strip()))
        lines.put(None)
    threading.Thread(target=relay, daemon=True).start()
    clients = None
    try:
        sockets = {}
        deadline = time.monotonic() + 20
        while len(sockets) < 2:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise RuntimeError("Timed out waiting for nested Wayland and IPC sockets")
            try:
                item = lines.get(timeout=remaining)
            except queue.Empty:
                raise RuntimeError("Nested compositor did not announce both sockets") from None
            if item is None:
                raise RuntimeError(f"Nested compositor exited: {nested.poll()}")
            key, value = item
            sockets[key] = value
        client_env = os.environ.copy()
        client_env.update(sockets)
        for key in ("WAYLAND_SOCKET", "DISPLAY", "XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"):
            client_env.pop(key, None)
        print(f"[glass-lab] Nested sockets: {sockets}", flush=True)
        client_args = [sys.executable, "-u", str(Path(__file__).resolve()), "--clients"]
        if "--layer" in sys.argv:
            client_args.append("--layer")
        clients = subprocess.Popen(client_args, cwd=ROOT, env=client_env)
        while nested.poll() is None:
            code = clients.poll()
            if code is not None:
                print(f"[glass-lab] Clients exited: {code}", flush=True)
                if code != 0:
                    return code
                break
            time.sleep(0.15)
        code = nested.poll()
        print(f"[glass-lab] Nested compositor exit={code}", flush=True)
        return code or 0
    finally:
        if clients is not None and clients.poll() is None:
            clients.terminate()
            try:
                clients.wait(timeout=3)
            except subprocess.TimeoutExpired:
                clients.kill()
                clients.wait()
        if nested.poll() is None:
            nested.terminate()
            try:
                nested.wait(timeout=3)
            except subprocess.TimeoutExpired:
                nested.kill()
                nested.wait()

def main():
    if "--launch" in sys.argv:
        return launch_nested()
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
            if "--layer" in sys.argv:
                example = ROOT / "target/release/examples/glass_layer_lab"
                if not example.is_file():
                    raise RuntimeError("Build the example: cargo build --release --locked --example glass_layer_lab")
                layer = subprocess.Popen([str(example)], env=env)
                processes.append(layer)
                while all(p.poll() is None for p in processes):
                    time.sleep(0.25)
                if layer.poll() not in (None, 0):
                    return layer.returncode
                return
            lens = kitty(LENS, {"background_opacity": "0.025", "background": "#ffffff",
                               "font_size": "6"}, env)
            processes.append(lens)
            window = wait_window(LENS, lens, env)
            prepare_lens(window, env)
            print("[glass-lab] Ready. LMB: drag lens; Ctrl+arrows: nudge focused lens. Ctrl+Shift+E: quit nested niri.", flush=True)
            while all(p.poll() is None for p in processes):
                time.sleep(0.25)
        finally:
            for p in processes:
                if p.poll() is None:
                    p.terminate()

if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        sys.exit(130)
    except Exception as exc:
        print(f"[glass-lab] {exc}", file=sys.stderr, flush=True)
        sys.exit(1)
