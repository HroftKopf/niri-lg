//! Two padded layer-shell surfaces. The compositor alone supplies the glass.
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
    Connection, Dispatch, QueueHandle,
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
}
#[derive(Default)]
struct State { panes: Vec<Pane>, closed: bool }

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

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(state: &mut Self, role: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, height } => {
                let Some(pane) = state.panes.iter().find(|p| p.role == *role) else { return };
                role.ack_configure(serial);
                pane.viewport.set_destination(
                    if width == 0 { pane.width } else { width } as i32,
                    if height == 0 { pane.height } else { height } as i32);
                pane.surface.attach(Some(&pane.buffer), 0, 0);
                pane.surface.damage_buffer(0, 0, 1, 1);
                pane.surface.commit();
                eprintln!("[glass-layer-lab] configured {width}x{height}");
            }
            zwlr_layer_surface_v1::Event::Closed => state.closed = true,
            _ => {}
        }
    }
}

// Single-pixel-buffer is available in Niri only under cfg(test). Use the
// mandatory wl_shm ARGB8888 format, also in release builds.
fn transparent_buffer(shm: &WlShm, qh: &QueueHandle<State>) -> Result<WlBuffer, Box<dyn std::error::Error>> {
    use std::os::unix::fs::OpenOptionsExt;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR missing")?;
    let path = std::path::PathBuf::from(runtime).join(format!("niri-glass-lab-buffer-{}", std::process::id()));
    let mut file = OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&path)?;
    // The fd remains valid after unlink and is transferred by Wayland.
    std::fs::remove_file(&path)?;
    file.write_all(&[0u8; 4])?;
    let pool = shm.create_pool(file.as_fd(), 4, qh, ());
    let buffer = pool.create_buffer(0, 1, 1, 4, wl_shm::Format::Argb8888, qh, ());
    pool.destroy();
    Ok(buffer)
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
    let mut state = State::default();

    for (namespace, w, h, top) in [
        ("hks-glass-layer-lens", 240u32, 96u32, 170),
        ("hks-glass-layer-panel", 580u32, 54u32, 25),
    ] {
        let pad = 24;
        let width = w + pad * 2;
        let height = h + pad * 2;
        let surface = compositor.create_surface(&qh, ());
        let role = shell.get_layer_surface(&surface, None, Layer::Overlay, namespace.to_owned(), &qh, ());
        role.set_size(width, height);
        role.set_anchor(Anchor::Top);
        role.set_margin(top, 0, 0, 0);
        role.set_exclusive_zone(-1);
        let viewport = viewporter.get_viewport(&surface, &qh, ());
        let buffer = transparent_buffer(&shm, &qh)?;
        let effect = effects.get_background_effect(&surface, &qh, ());
        let region = compositor.create_region(&qh, ());
        region.add(pad as i32, pad as i32, w as i32, h as i32);
        effect.set_blur_region(Some(&region));
        region.destroy();
        let input = compositor.create_region(&qh, ());
        surface.set_input_region(Some(&input));
        input.destroy();
        surface.commit();
        state.panes.push(Pane { surface, role, viewport, buffer, _effect: effect, width, height });
    }
    while !state.closed { queue.blocking_dispatch(&mut state)?; }
    Ok(())
}
