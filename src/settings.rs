//! Panel de control: cambia las características de funcionamiento.

use gtk::prelude::*;
use gtk4 as gtk;

use crate::config::Config;

/// Abre la ventana de ajustes. `on_save` recibe la config ya editada.
/// Devuelve la ventana para que el panel la mantenga viva.
pub fn open(
    parent: &gtk::ApplicationWindow,
    config: Config,
    on_save: impl Fn(Config) + 'static,
) -> gtk::Window {
    let window = gtk::Window::builder()
        .title("Ajustes de ScreenWriter")
        .default_width(420)
        .default_height(560)
        .build();
    window.set_focusable(true);
    window.set_can_focus(true);

    let notebook = gtk::Notebook::new();
    notebook.set_margin_top(8);
    notebook.set_margin_bottom(8);
    notebook.set_margin_start(8);
    notebook.set_margin_end(8);

    let always_on_top = check("Siempre encima", config.window.always_on_top);
    let remember_geometry = check("Recordar posición", config.window.remember_geometry);
    let dock_values = ["bottom", "top", "none"];
    let dock = combo(&dock_values, &config.window.dock);
    notebook.append_page(
        &page(&[
            row("Anclaje inicial", dock.clone().upcast()),
            always_on_top.clone().upcast(),
            remember_geometry.clone().upcast(),
        ]),
        Some(&gtk::Label::new(Some("Ventana"))),
    );

    let rows = spin(config.grid.rows as f64, 1.0, 6.0, 1.0);
    let cols = spin(config.grid.cols as f64, 4.0, 32.0, 1.0);
    let cell_size = spin(config.grid.cell_size as f64, 32.0, 192.0, 1.0);
    let recognize_ms = spin(
        config.grid.recognize_on_pen_up_ms as f64,
        80.0,
        1500.0,
        10.0,
    );
    let advance = check("Reconocer al pasar de celda", config.grid.advance_on_leave);
    notebook.append_page(
        &page(&[
            row("Filas", rows.clone().upcast()),
            row("Columnas", cols.clone().upcast()),
            row("Tamaño de celda", cell_size.clone().upcast()),
            row("Espera al reconocer (ms)", recognize_ms.clone().upcast()),
            advance.clone().upcast(),
        ]),
        Some(&gtk::Label::new(Some("Cuadrícula"))),
    );

    let min_points = spin(config.ink.min_stroke_points as f64, 2.0, 20.0, 1.0);
    let min_length = spin(config.ink.min_stroke_length_px as f64, 2.0, 40.0, 1.0);
    let allow_mouse = check("Permitir ratón", config.tablet.allow_mouse);
    let prefer_pen = check("Preferir lápiz", config.tablet.prefer_pen);
    notebook.append_page(
        &page(&[
            row("Mínimo de puntos", min_points.clone().upcast()),
            row("Mínimo de largo (px)", min_length.clone().upcast()),
            allow_mouse.clone().upcast(),
            prefer_pen.clone().upcast(),
        ]),
        Some(&gtk::Label::new(Some("Tinta"))),
    );

    let backend_values = ["strokes", "pn", "cnn"];
    let backend_labels = ["Actual", "$P / $N", "CNN de caracteres"];
    let backend = combo_labeled(&backend_values, &backend_labels, &config.recognize.backend);
    let low_confidence = spin(config.recognize.low_confidence as f64, 1.0, 99.0, 1.0);
    let candidates = spin(config.recognize.candidates as f64, 2.0, 10.0, 1.0);
    notebook.append_page(
        &page(&[
            row("Método", backend.clone().upcast()),
            row("Confianza baja (%)", low_confidence.clone().upcast()),
            row("Candidatos", candidates.clone().upcast()),
        ]),
        Some(&gtk::Label::new(Some("Reconocer"))),
    );

    let inject_values = ["auto", "xdotool", "ydotool", "clipboard", "ibus"];
    let inject_mode = combo(&inject_values, &config.inject.mode);
    let trailing_space = check("Espacio al final", config.inject.trailing_space);
    notebook.append_page(
        &page(&[
            row("Modo de envío", inject_mode.clone().upcast()),
            trailing_space.clone().upcast(),
        ]),
        Some(&gtk::Label::new(Some("Envío"))),
    );

    let ai_enabled = check("Activar IA", config.ai.enabled);
    let ai_values = ["off", "text", "vision"];
    let ai_mode = combo(&ai_values, &config.ai.mode);
    notebook.append_page(
        &page(&[
            ai_enabled.clone().upcast(),
            row("Modo de IA", ai_mode.clone().upcast()),
        ]),
        Some(&gtk::Label::new(Some("IA"))),
    );

    let ibus_enabled = check("Usar motor IBus", config.ibus.enabled);
    let fallback = check("Respaldo autónomo", config.ibus.standalone_fallback);
    notebook.append_page(
        &page(&[ibus_enabled.clone().upcast(), fallback.clone().upcast()]),
        Some(&gtk::Label::new(Some("IBus"))),
    );

    let save = gtk::Button::with_label("Guardar");
    save.set_halign(gtk::Align::End);
    save.set_margin_end(8);
    save.set_margin_bottom(8);

    let layout = gtk::Box::new(gtk::Orientation::Vertical, 6);
    layout.append(&notebook);
    layout.append(&save);
    window.set_child(Some(&layout));

    let window_save = window.clone();
    save.connect_clicked(move |_| {
        let mut next = config.clone();
        next.window.always_on_top = always_on_top.is_active();
        next.window.remember_geometry = remember_geometry.is_active();
        next.window.dock = combo_value(&dock, &dock_values);
        next.grid.rows = rows.value_as_int() as u32;
        next.grid.cols = cols.value_as_int() as u32;
        next.grid.cell_size = cell_size.value_as_int() as u32;
        next.grid.recognize_on_pen_up_ms = recognize_ms.value_as_int() as u32;
        next.grid.advance_on_leave = advance.is_active();
        next.ink.min_stroke_points = min_points.value_as_int() as u32;
        next.ink.min_stroke_length_px = min_length.value_as_int() as u32;
        next.tablet.allow_mouse = allow_mouse.is_active();
        next.tablet.prefer_pen = prefer_pen.is_active();
        next.recognize.backend = combo_value(&backend, &backend_values);
        next.recognize.low_confidence = low_confidence.value_as_int() as u32;
        next.recognize.candidates = candidates.value_as_int() as u32;
        next.inject.mode = combo_value(&inject_mode, &inject_values);
        next.inject.trailing_space = trailing_space.is_active();
        next.ai.enabled = ai_enabled.is_active();
        next.ai.mode = if next.ai.enabled {
            combo_value(&ai_mode, &ai_values)
        } else {
            "off".into()
        };
        next.ibus.enabled = ibus_enabled.is_active();
        next.ibus.standalone_fallback = fallback.is_active();
        on_save(next);
        window_save.close();
    });

    let parent_place = parent.clone();
    window.connect_realize(move |dialog| {
        place_near_panel(dialog, &parent_place);
    });
    window.set_visible(true);
    window.present();
    window
}

fn place_near_panel(dialog: &gtk::Window, parent: &gtk::ApplicationWindow) {
    let Some(dialog_xid) = window_xid(dialog) else {
        return;
    };
    let Some(parent_xid) = window_xid(parent) else {
        return;
    };
    let Some((px, py)) = crate::x11::window_origin(parent_xid) else {
        return;
    };
    let x = (px + 24).max(0);
    let y = (py - 580).max(40);
    crate::x11::place_dialog(dialog_xid, x, y);
}

fn window_xid(window: &impl gtk::prelude::NativeExt) -> Option<u32> {
    let surface = window.surface()?;
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::*;
        surface
            .downcast::<gdk4_x11::X11Surface>()
            .ok()
            .map(|x11| x11.xid() as u32)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = surface;
        None
    }
}

fn page(children: &[gtk::Widget]) -> gtk::Box {
    let boxed = gtk::Box::new(gtk::Orientation::Vertical, 8);
    boxed.set_margin_top(10);
    boxed.set_margin_bottom(10);
    boxed.set_margin_start(10);
    boxed.set_margin_end(10);
    for child in children {
        boxed.append(child);
    }
    boxed
}

fn row(label: &str, widget: gtk::Widget) -> gtk::Widget {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let text = gtk::Label::new(Some(label));
    text.set_hexpand(true);
    text.set_xalign(0.0);
    line.append(&text);
    line.append(&widget);
    line.upcast()
}

fn check(label: &str, active: bool) -> gtk::CheckButton {
    let button = gtk::CheckButton::with_label(label);
    button.set_active(active);
    button
}

fn spin(value: f64, min: f64, max: f64, step: f64) -> gtk::SpinButton {
    let button = gtk::SpinButton::with_range(min, max, step);
    button.set_value(value);
    button.set_digits(0);
    button
}

fn combo(values: &[&str], current: &str) -> gtk::DropDown {
    combo_labeled(values, values, current)
}

fn combo_labeled(values: &[&str], labels: &[&str], current: &str) -> gtk::DropDown {
    let list = gtk::StringList::new(labels);
    let dropdown = gtk::DropDown::new(Some(list), None::<gtk::Expression>);
    if let Some(index) = values.iter().position(|value| *value == current) {
        dropdown.set_selected(index as u32);
    }
    dropdown
}

fn combo_value(dropdown: &gtk::DropDown, values: &[&str]) -> String {
    values
        .get(dropdown.selected() as usize)
        .copied()
        .unwrap_or("")
        .to_string()
}
