//! Two padded layer-shell surfaces. The compositor supplies glass; the client draws only a rim.
use smithay::reexports::wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};
use smithay::reexports::wayland_protocols::wp::{
    viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};
use smithay::reexports::wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1},
};
use wayland_client::{
    delegate_noop, globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_region::WlRegion,
        wl_registry::WlRegistry, wl_surface::WlSurface,
        wl_shm::{self, WlShm}, wl_shm_pool::WlShmPool},
    Connection, Dispatch, Proxy as _, QueueHandle, WEnum,
};
use wayland_client::protocol::{
    wl_seat::{self, WlSeat},
    wl_pointer::{self, WlPointer},
};
use smithay::reexports::wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
    wp_cursor_shape_device_v1::{WpCursorShapeDeviceV1, Shape},
};

use std::os::fd::AsFd;
use std::io::Write;
use std::fs::OpenOptions;

struct Pane {
    surface: WlSurface,
    role: ZwlrLayerSurfaceV1,
    viewport: WpViewport,
    buffer: WlBuffer,
    _effect: ExtBackgroundEffectSurfaceV1,
    width: u32,
    height: u32,
    left: i32,
    top: i32,
    radius: f64,
}
struct InputPlane {
    surface: WlSurface,
    role: ZwlrLayerSurfaceV1,
    viewport: WpViewport,
    buffer: WlBuffer,
}
#[derive(Default)]
struct State {
    panes: Vec<Pane>,
    closed: bool,
    pointer: Option<WlPointer>,
    cursor_manager: Option<WpCursorShapeManagerV1>,
    cursor: Option<WpCursorShapeDeviceV1>,
    input: Option<InputPlane>,
    input_size: (u32, u32),
    input_focused: bool,
    pointer_position: (f64, f64),
    enter_serial: u32,
    drag: Option<(usize, f64, f64)>,
    pending_position: Option<(usize, i32, i32)>,
}
impl State {
    fn cursor_shape(&self, shape: Shape) {
        if let Some(cursor) = &self.cursor {
            cursor.set_shape(self.enter_serial, shape);
        }
    }

    fn hit(&self) -> Option<usize> {
        if !self.input_focused { return None; }
        let (x, y) = self.pointer_position;
        self.panes.iter().enumerate().rev().find_map(|(i, pane)| {
            let pad = 24.0;
            inside(x - f64::from(pane.left) - pad,
                   y - f64::from(pane.top) - pad,
                   f64::from(pane.width) - 2.0 * pad,
                   f64::from(pane.height) - 2.0 * pad,
                   pane.radius).then_some(i)
        })
    }

    fn refresh_cursor(&self) {
        if self.input_focused {
            self.cursor_shape(if self.drag.is_some() { Shape::Grabbing }
                else if self.hit().is_some() { Shape::Grab }
                else { Shape::Default });
        }
    }

    fn apply_move(&mut self) -> bool {
        let Some((i, left, top)) = self.pending_position.take() else { return false };
        let pane = &mut self.panes[i];
        if (pane.left, pane.top) == (left, top) { return false; }
        pane.left = left;
        pane.top = top;
        pane.role.set_margin(top, 0, 0, left);
        pane.surface.commit();
        true
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &WlRegistry,
        _: wayland_client::protocol::wl_registry::Event, _: &GlobalListContents,
        _: &Connection, _: &QueueHandle<Self>) {}
}
delegate_noop!(State: ignore WlCompositor);
delegate_noop!(State: ignore WlSurface);
delegate_noop!(State: ignore WlRegion);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore ZwlrLayerShellV1);
delegate_noop!(State: ignore WpViewporter);
delegate_noop!(State: ignore WpViewport);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlShmPool);
delegate_noop!(State: ignore ExtBackgroundEffectManagerV1);
delegate_noop!(State: ignore ExtBackgroundEffectSurfaceV1);
delegate_noop!(State: ignore WpCursorShapeManagerV1);
delegate_noop!(State: ignore WpCursorShapeDeviceV1);

impl Dispatch<WlSeat, ()> for State {
    fn event(state: &mut Self, seat: &WlSeat, event: wl_seat::Event,
        _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(caps) } = event {
            if caps.contains(wl_seat::Capability::Pointer) {
                if state.pointer.is_none() {
                    let pointer = seat.get_pointer(qh, ());
                    state.cursor = state.cursor_manager.as_ref().map(|m| m.get_pointer(&pointer, qh, ()));
                    state.pointer = Some(pointer);
                }
            } else {
                if let Some(cursor) = state.cursor.take() { cursor.destroy(); }
                if let Some(pointer) = state.pointer.take() {
                    if pointer.version() >= 3 { pointer.release(); }
                }
                state.input_focused = false;
                state.drag = None;
                state.pending_position = None;
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn event(state: &mut Self, _: &WlPointer, event: wl_pointer::Event,
        _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_pointer::Event::Enter { serial, surface, surface_x, surface_y } => {
                state.input_focused = state.input.as_ref().is_some_and(|p| p.surface == surface);
                state.pointer_position = (surface_x, surface_y);
                state.enter_serial = serial;
                state.refresh_cursor();
            }
            wl_pointer::Event::Leave { .. } => {
                state.input_focused = false;
                state.drag = None;
            }
            wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                state.pointer_position = (surface_x, surface_y);
                if let Some((i, grab_x, grab_y)) = state.drag {
                    // Input plane never moves: use stable output-local coordinates.
                    let pane = &state.panes[i];
                    let max_x = state.input_size.0.saturating_sub(pane.width) as i32;
                    let max_y = state.input_size.1.saturating_sub(pane.height) as i32;
                    let left = ((surface_x - grab_x).round() as i32).clamp(0, max_x);
                    let top = ((surface_y - grab_y).round() as i32).clamp(0, max_y);
                    state.pending_position = Some((i, left, top));
                }
                state.refresh_cursor();
            }
            wl_pointer::Event::Button { button: 0x110, state: WEnum::Value(button_state), .. } => {
                match button_state {
                    wl_pointer::ButtonState::Pressed => {
                        if let Some(i) = state.hit() {
                            let (x, y) = state.pointer_position;
                            let pane = &state.panes[i];
                            state.drag = Some((i, x - f64::from(pane.left), y - f64::from(pane.top)));
                            state.refresh_cursor();
                        }
                    }
                    wl_pointer::ButtonState::Released => {
                        state.apply_move();
                        state.drag = None;
                        state.refresh_cursor();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(state: &mut Self, role: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                if let Some(input) = state.input.as_ref().filter(|p| p.role == *role) {
                    role.ack_configure(serial);
                    if width > 0 && height > 0 {
                        state.input_size = (width, height);
                        input.viewport.set_destination(width as i32, height as i32);
                        input.surface.attach(Some(&input.buffer), 0, 0);
                        input.surface.damage_buffer(0, 0, 1, 1);
                        input.surface.commit();
                    }
                    return;
                }
                let Some(pane) = state.panes.iter().find(|p| p.role == *role) else { return };
                role.ack_configure(serial);
                pane.viewport.set_destination(
                    if width == 0 { pane.width } else { width } as i32,
                    if height == 0 { pane.height } else { height } as i32);
                pane.surface.attach(Some(&pane.buffer), 0, 0);
                pane.surface.damage_buffer(0, 0, (pane.width * RASTER_SCALE) as i32, (pane.height * RASTER_SCALE) as i32);
                pane.surface.commit();
                eprintln!("[glass-layer-lab] configured {width}x{height}");
            }
            zwlr_layer_surface_v1::Event::Closed => state.closed = true,
            _ => {}
        }
    }
}

// Same fixed-extent cubic superellipse as continuous_sdf.frag.
// Coordinates are in logical pixels relative to the visible material.
fn inside(x: f64, y: f64, w: f64, h: f64, radius: f64) -> bool {
    if x < 0.0 || y < 0.0 || x >= w || y >= h {
        return false;
    }
    let r = radius.min(w * 0.5).min(h * 0.5);
    if r <= 0.0 {
        return true;
    }
    let dx = (r - x.min(w - x)).max(0.0) / r;
    let dy = (r - y.min(h - y)).max(0.0) / r;
    dx.powi(3) + dy.powi(3) <= 1.0
}

const RASTER_SCALE: u32 = 2;

fn rim_pixels(w: u32, h: u32, pad: u32, radius: f64) -> Vec<u8> {
    let bw = (w + 2 * pad) * RASTER_SCALE;
    let bh = (h + 2 * pad) * RASTER_SCALE;
    let mut bytes = vec![0; (bw * bh * 4) as usize];
    let (w, h) = (f64::from(w), f64::from(h));
    let scale = f64::from(RASTER_SCALE);
    // A one-logical-pixel inset border, lit more strongly from the top left.
    // 2x buffer + four coverage samples per texel gives stable curved edges.
    for y in 0..bh {
        for x in 0..bw {
            let mut covered = 0;
            for dy in [0.25, 0.75] {
                for dx in [0.25, 0.75] {
                    let px = (f64::from(x) + dx) / scale - f64::from(pad);
                    let py = (f64::from(y) + dy) / scale - f64::from(pad);
                    if inside(px, py, w, h, radius)
                        && !inside(px - 1.0, py - 1.0, w - 2.0, h - 2.0, radius - 1.0)
                    {
                        covered += 1;
                    }
                }
            }
            if covered == 0 { continue; }
            let px = (f64::from(x) + 0.5) / scale - f64::from(pad);
            let py = (f64::from(y) + 0.5) / scale - f64::from(pad);
            let light = (0.65 * py / h + 0.35 * px / w).clamp(0.0, 1.0);
            let alpha = ((176.0 - 123.0 * light) * f64::from(covered) / 4.0).round() as u8;
            let i = ((y * bw + x) * 4) as usize;
            // Native-endian premultiplied ARGB8888. White has rgb == alpha.
            bytes[i..i+4].fill(alpha);
        }
    }
    bytes
}

// Standard release-compatible wl_shm; only the narrow rim is nontransparent.
fn rim_buffer(shm: &WlShm, qh: &QueueHandle<State>, w: u32, h: u32, pad: u32, radius: f64) -> Result<WlBuffer, Box<dyn std::error::Error>> {
    let pixels = rim_pixels(w, h, pad, radius);
    let bw = ((w + 2 * pad) * RASTER_SCALE) as i32;
    let bh = ((h + 2 * pad) * RASTER_SCALE) as i32;
    shm_buffer(shm, qh, bw, bh, &pixels)
}

fn shm_buffer(shm: &WlShm, qh: &QueueHandle<State>, bw: i32, bh: i32, pixels: &[u8]) -> Result<WlBuffer, Box<dyn std::error::Error>> {
    use std::os::unix::fs::OpenOptionsExt;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR missing")?;
    let path = std::path::PathBuf::from(runtime).join(format!("niri-glass-lab-buffer-{}", std::process::id()));
    let mut file = OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&path)?;
    std::fs::remove_file(&path)?;
    file.write_all(pixels)?;
    let pool = shm.create_pool(file.as_fd(), pixels.len() as i32, qh, ());
    let buffer = pool.create_buffer(0, bw, bh, bw * 4, wl_shm::Format::Argb8888, qh, ());
    pool.destroy();
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_rim_is_visible() {
        let (w, h, pad) = (240, 96, 24);
        let bytes = rim_pixels(w, h, pad, 46.0);
        let bw = (w + 2 * pad) * RASTER_SCALE;
        let alpha = |x: u32, y: u32| bytes[((y * bw + x) * 4) as usize];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha((pad + w/2)*2, (pad+h/2)*2), 0);
        assert_eq!(alpha(pad*2, pad*2), 0);
        assert!(alpha((pad+w/2)*2, pad*2) > 0);
        assert!(alpha((pad+w/2)*2, pad*2) > alpha((pad+w/2)*2, (pad+h)*2-1));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();
    let compositor: WlCompositor = globals.bind(&qh, 4..=6, ()).map_err(|e| format!("wl_compositor: {e:?}"))?;
    let shell: ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ()).map_err(|e| format!("zwlr_layer_shell_v1: {e:?}"))?;
    let viewporter: WpViewporter = globals.bind(&qh, 1..=1, ()).map_err(|e| format!("wp_viewporter: {e:?}"))?;
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).map_err(|e| format!("wl_shm: {e:?}"))?;
    let effects: ExtBackgroundEffectManagerV1 = globals.bind(&qh, 1..=1, ()).map_err(|e| format!("ext_background_effect_manager_v1: {e:?}"))?;
    eprintln!("[glass-layer-lab] bound all required globals");
    let mut state = State {
        cursor_manager: globals.bind(&qh, 1..=1, ()).ok(),
        ..State::default()
    };
    let _seat: WlSeat = globals.bind(&qh, 1..=7, ()).map_err(|e| format!("wl_seat: {e:?}"))?;

    for (namespace, w, h, left, top, radius) in [
        ("hks-glass-layer-lens", 240u32, 96u32, 240, 170, 46.0),
        ("hks-glass-layer-panel", 580u32, 54u32, 70, 25, 27.0),
    ] {
        let pad = 24;
        let width = w + pad * 2;
        let height = h + pad * 2;
        let surface = compositor.create_surface(&qh, ());
        let role = shell.get_layer_surface(&surface, None, Layer::Top, namespace.to_owned(), &qh, ());
        role.set_size(width, height);
        role.set_anchor(Anchor::Top | Anchor::Left);
        role.set_margin(top, 0, 0, left);
        role.set_exclusive_zone(-1);
        let viewport = viewporter.get_viewport(&surface, &qh, ());
        let buffer = rim_buffer(&shm, &qh, w, h, pad, radius)?;
        let effect = effects.get_background_effect(&surface, &qh, ());
        let region = compositor.create_region(&qh, ());
        region.add(pad as i32, pad as i32, w as i32, h as i32);
        effect.set_blur_region(Some(&region));
        region.destroy();
        let input = compositor.create_region(&qh, ());
        // The separate stationary input plane handles pointer events.
        surface.set_input_region(Some(&input));
        input.destroy();
        surface.commit();
        state.panes.push(Pane { surface, role, viewport, buffer, _effect: effect, width, height, left, top, radius });
    }
    // Transparent, fixed output-sized Overlay above the Top-layer panes.
    // Test only: intentionally captures pointer input throughout the lab.
    let surface = compositor.create_surface(&qh, ());
    let role = shell.get_layer_surface(&surface, None, Layer::Overlay, "hks-glass-layer-input".to_owned(), &qh, ());
    role.set_size(0, 0);
    role.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right);
    role.set_exclusive_zone(-1);
    let viewport = viewporter.get_viewport(&surface, &qh, ());
    let buffer = shm_buffer(&shm, &qh, 1, 1, &[0; 4])?;
    surface.commit();
    state.input = Some(InputPlane { surface, role, viewport, buffer });

    eprintln!("[glass-layer-lab] Drag either pane with the left mouse button");
    while !state.closed {
        queue.blocking_dispatch(&mut state)?;
        state.apply_move();
        conn.flush()?;
    }
    Ok(())
}
