# Experimental niri-lg

Base: Niri 26.04 (8ed0da44d974c32c6877d2f4630c314da0717ecb). Separate branch, main untouched.

Build: `cargo build --release --locked --features hks-continuous-corners`.
Validate: `target/release/niri validate --config "$PWD/hks-glass-lab.kdl"`.
Run nested with visible client logs: `python3 -u tools/glass_lab.py --launch`.

The nested compositor sees only its own windows. Use contrasting content behind the test window. The optional corner feature uses fixed-extent superellipse masks and four coverage samples. The broad Gaussian shadow remains circular. Liquid Glass uses an independent GLSL pass over the existing non-xray framebuffer and optional weak Kawase blur. Refraction/dispersion/highlight 0–100; depth logical px; frost approximate strength. Optics are disabled in capture and blocked-out paths. Original shaders remain the fallback. No WGPU dependency. Model informed by [liquid-rust](https://github.com/al1h3n/liquid-rust) (MIT OR Apache-2.0), not Apple's private shader.

Status: source prototype; compilation, KDL parsing, damage, scaling, rotation, visual quality and performance unverified. Do not replace your installed compositor yet.

## Nested optical comparison

The Python standard-library script generates a color grid PNG, opens an opaque maximized Kitty behind a separate translucent 240×96 Kitty, and uses the child NIRI_SOCKET to wait for the background before opening the lens. Requires Python 3 and Kitty, no extra packages. Plain left mouse drag moves the lens via the opt-in `drag-on-click true` window rule (only floating windows, false/unset retains the original behavior); Ctrl+arrows nudge the focused lens via child IPC; Ctrl+Shift+E quits the nested compositor. The lens has a 1 logical-pixel translucent white gradient border independent of focus. The entire optical effect is produced by Niri. This script and config are test-only; the installed session and config are untouched. No new Rust build is necessary for this change. Runtime behavior of the new test client is not yet verified.

Rebuild after adding `drag-on-click` (Rust and KDL changes). The normal compositor move grab handles motion and release. This rule intentionally consumes plain left-button gestures in matched floating windows; do not enable it for interactive application windows. Runtime and build validation of this change remain pending.

The `--launch` supervisor starts only a new nested instance, discovers its announced socket names, and starts the test clients with those exact sockets. It keeps stderr/stdout visible instead of using Niri's silent child spawner. No rebuild needed for the supervisor. Runtime unverified.

The launcher now waits for the mapped lens to become floating, explicitly moves it to the floating layout by ID if necessary, requests 240×96, positions it at (120,100), and checks the reported layout before declaring readiness. IPC actions are restricted to the nested socket. No Rust rebuild required. Runtime validation pending.

## Layer-shell test

The existing background effect is shared by windows and layers. Layer surfaces with a liquid material now respect the client's explicit effect region, including empty regions, and use that region's bounds for the optical geometry. This avoids applying refraction to transparent shadow padding in launchers. Existing window behavior is unchanged. The example uses two transparent layer-shell surfaces with a 24-point margin, a 240×96 lens and a 580×54 panel. No new dependencies or compositor protocol extensions. Build and launch:

```bash
cargo build --release --locked --features hks-continuous-corners --bin niri --example glass_layer_lab
python3 -u tools/glass_lab.py --launch --layer
```

This test is not hks-shell integration. Rust compilation and visual behavior are pending. Fixed corner smoothing remains unchanged.

The layer lab uses a transparent 1×1 ARGB8888 `wl_shm` buffer stretched by viewporter. The upstream single-pixel-buffer global is only registered in Niri test builds, so it must not be required by this release example. Bind failures now name the missing global. Rebuild only the example for this fix.

The test client now draws a one-logical-pixel white gradient rim matching the fixed cubic superellipse, with a 2× raster and four subpixel samples. Only the rim is nontransparent; padding and material interior remain transparent. No change to compositor optics or production hks-shell. Rebuild the example only.

Both layer lab panes now accept left-button dragging through their own wl_pointer and layer margins, independent of the window-only drag-on-click rule. The test supervisor sets a nested-only flag to hide the host Winit cursor while Niri renders its own. Real desktop sessions and normal nested launches are unchanged. Rebuild the compositor and example; runtime verification pending.

The test harness uses a fixed transparent output-sized Overlay input plane and two Top-layer material surfaces. Dragging uses the input plane's output-local coordinates minus the initial grab offset, with clamping to output bounds. No moving-surface pointer coordinates or per-motion roundtrip. The plane captures all pointer input in this isolated lab only; production layer-shell behavior is unchanged. Rebuild the example only. Runtime verification pending.
