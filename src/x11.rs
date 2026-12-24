//! Pistas X11 que GTK4 ya no expone: always-on-top y posición.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt, EventMask, PropMode,
};
use x11rb::wrapper::ConnectionExt as _;

const NET_WM_STATE_ADD: u32 = 1;

/// Pistas del panel en X11.
pub struct PanelHints<'a> {
    pub always_on_top: bool,
    pub steal_focus: bool,
    pub dock: &'a str,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Origen de la ventana cliente respecto de la raíz X11.
pub fn window_origin(xid: u32) -> Option<(i32, i32)> {
    window_origin_inner(xid).ok()
}

/// Posición del puntero en la raíz X11. Coincide con el cursor que ve el usuario.
pub fn pointer_position() -> Option<(i32, i32)> {
    pointer_position_inner().ok()
}

fn pointer_position_inner() -> Result<(i32, i32), Box<dyn std::error::Error>> {
    let (conn, screen_num) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen_num].root;
    let reply = conn.query_pointer(root)?.reply()?;
    Ok((i32::from(reply.root_x), i32::from(reply.root_y)))
}

/// Tamaño del escritorio virtual X11.
pub fn desktop_size() -> Option<(i32, i32)> {
    desktop_size_inner().ok()
}

fn desktop_size_inner() -> Result<(i32, i32), Box<dyn std::error::Error>> {
    let (conn, screen_num) = x11rb::connect(None)?;
    let screen = &conn.setup().roots[screen_num];
    Ok((
        i32::from(screen.width_in_pixels),
        i32::from(screen.height_in_pixels),
    ))
}

fn window_origin_inner(xid: u32) -> Result<(i32, i32), Box<dyn std::error::Error>> {
    let (conn, screen_num) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen_num].root;
    let reply = conn.translate_coordinates(xid, root, 0, 0)?.reply()?;
    Ok((i32::from(reply.dst_x), i32::from(reply.dst_y)))
}

/// Aplica always-on-top, tipo utility y posición. Fallar no aborta el panel.
pub fn apply_panel_hints(xid: u32, hints: &PanelHints<'_>) {
    if let Err(err) = apply_panel_hints_inner(xid, hints) {
        eprintln!("aviso: no se pudieron aplicar pistas X11 ({err})");
    }
}

fn apply_panel_hints_inner(
    xid: u32,
    hints: &PanelHints<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    let always_on_top = hints.always_on_top;
    let steal_focus = hints.steal_focus;
    let dock = hints.dock;
    let x = hints.x;
    let y = hints.y;
    let width = hints.width;
    let height = hints.height;
    let (conn, screen_num) = x11rb::connect(None)?;
    let screen = &conn.setup().roots[screen_num];
    let root = screen.root;

    let net_wm_state = intern(&conn, b"_NET_WM_STATE")?;
    let state_above = intern(&conn, b"_NET_WM_STATE_ABOVE")?;
    let skip_taskbar = intern(&conn, b"_NET_WM_STATE_SKIP_TASKBAR")?;
    let window_type = intern(&conn, b"_NET_WM_WINDOW_TYPE")?;
    let window_type_utility = intern(&conn, b"_NET_WM_WINDOW_TYPE_UTILITY")?;

    conn.change_property32(
        PropMode::REPLACE,
        xid,
        window_type,
        AtomEnum::ATOM,
        &[window_type_utility],
    )?;

    set_input_hint(&conn, xid, steal_focus)?;
    if !steal_focus {
        set_user_time(&conn, xid, 0)?;
    }

    if always_on_top {
        conn.change_property32(
            PropMode::REPLACE,
            xid,
            net_wm_state,
            AtomEnum::ATOM,
            &[state_above, skip_taskbar],
        )?;
        send_state(&conn, root, xid, net_wm_state, state_above)?;
        send_state(&conn, root, xid, net_wm_state, skip_taskbar)?;
    }

    let (dest_x, dest_y) = resolve_position(
        screen.width_in_pixels,
        screen.height_in_pixels,
        dock,
        x,
        y,
        width,
        height,
    );
    conn.configure_window(xid, &ConfigureWindowAux::new().x(dest_x).y(dest_y))?;
    conn.flush()?;
    Ok(())
}

fn set_input_hint(
    conn: &impl Connection,
    xid: u32,
    steal_focus: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut hints = x11rb::properties::WmHints::new();
    hints.input = Some(steal_focus);
    hints.set(conn, xid)?;
    Ok(())
}

fn intern(conn: &impl Connection, name: &[u8]) -> Result<u32, Box<dyn std::error::Error>> {
    Ok(conn.intern_atom(false, name)?.reply()?.atom)
}

fn set_user_time(
    conn: &impl Connection,
    xid: u32,
    timestamp: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    let atom = intern(conn, b"_NET_WM_USER_TIME")?;
    conn.change_property32(
        PropMode::REPLACE,
        xid,
        atom,
        AtomEnum::CARDINAL,
        &[timestamp],
    )?;
    Ok(())
}

/// Ventana activa según EWMH, si el gestor la publica.
pub fn active_window() -> Option<u32> {
    active_window_inner().ok().flatten()
}

fn active_window_inner() -> Result<Option<u32>, Box<dyn std::error::Error>> {
    let (conn, screen_num) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen_num].root;
    let atom = intern(&conn, b"_NET_ACTIVE_WINDOW")?;
    let reply = conn
        .get_property(false, root, atom, AtomEnum::WINDOW, 0, 1)?
        .reply()?;
    Ok(reply.value32().and_then(|mut values| values.next()))
}

/// Devuelve el foco de teclado a `xid` sin pedir que el panel lo tome.
pub fn activate_window(xid: u32) {
    if xid == 0 {
        return;
    }
    if let Err(err) = activate_window_inner(xid) {
        eprintln!("aviso: no se pudo devolver el foco ({err})");
    }
}

fn activate_window_inner(xid: u32) -> Result<(), Box<dyn std::error::Error>> {
    let (conn, screen_num) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen_num].root;
    let atom = intern(&conn, b"_NET_ACTIVE_WINDOW")?;
    // source=2 (pager) evita que el gestor ignore el pedido por prevención de robo de foco.
    let event = ClientMessageEvent::new(32, xid, atom, [2, 0, 0, 0, 0]);
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    )?;
    conn.flush()?;
    Ok(())
}

fn send_state(
    conn: &impl Connection,
    root: u32,
    xid: u32,
    net_wm_state: u32,
    atom: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    let event = ClientMessageEvent::new(32, xid, net_wm_state, [NET_WM_STATE_ADD, atom, 0, 1, 0]);
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    )?;
    Ok(())
}

fn resolve_position(
    screen_w: u16,
    screen_h: u16,
    dock: &str,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> (i32, i32) {
    if x >= 0 && y >= 0 {
        return (x, y);
    }
    let screen_w = i32::from(screen_w);
    let screen_h = i32::from(screen_h);
    let width = width as i32;
    let height = height as i32;
    let centered_x = ((screen_w - width) / 2).max(0);
    match dock {
        "top" => (centered_x, 0),
        "bottom" => (centered_x, (screen_h - height).max(0)),
        _ => (centered_x, ((screen_h - height) / 2).max(0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_inferior_centra_y_pega_abajo() {
        let (x, y) = resolve_position(1920, 1080, "bottom", -1, -1, 600, 160);
        assert_eq!(x, (1920 - 600) / 2);
        assert_eq!(y, 1080 - 160);
    }
}
