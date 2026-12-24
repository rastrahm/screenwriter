//! Panel GTK4: ventana always-on-top, sin robar el foco, con captura de tinta.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

use crate::app::BootReport;
use crate::config::Config;
use crate::error::{Error, ErrorCode};
use crate::grid::Grid;
use crate::ink::{InkCollector, Point, PointerKind, Stroke, StrokeEnd};
use crate::tablet::{self, TabletSample};

const APP_ID: &str = "ar.screenwriter.Panel";
const PAD: i32 = 10;

struct PanelUi {
    grid: RefCell<Grid>,
    ink: RefCell<InkCollector>,
    config: Config,
    status: gtk::Label,
    area: gtk::DrawingArea,
    window: gtk::ApplicationWindow,
    started: Instant,
    notice: RefCell<String>,
    tablet_contact: Cell<bool>,
}

/// Abre el panel y entra en el bucle GTK. Todavía no reconoce tinta.
pub fn run(report: BootReport) -> Result<(), Error> {
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    let report = Rc::new(report);
    app.connect_activate(move |app| {
        if let Err(err) = build_window(app, Rc::clone(&report)) {
            eprintln!("{err}");
            app.quit();
        }
    });

    let code = app.run_with_args::<&str>(&[]);
    if code == glib::ExitCode::SUCCESS {
        Ok(())
    } else {
        Err(Error::Fatal {
            code: ErrorCode::Arr06,
            message: "el toolkit gráfico no inició".into(),
        })
    }
}

fn build_window(app: &gtk::Application, report: Rc<BootReport>) -> Result<(), Error> {
    let grid = Grid::from_config(&report.config.grid);
    let grid_w = grid.pixel_width() as i32 + PAD * 2;
    let grid_h = grid.pixel_height() as i32 + PAD * 2;

    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("ScreenWriter")
        .default_width(grid_w)
        .default_height(grid_h + 36)
        .resizable(false)
        .build();

    apply_focus_policy(&window, report.config.window.steal_focus);

    let area = gtk::DrawingArea::new();
    area.set_content_width(grid_w);
    area.set_content_height(grid_h);
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_focusable(false);
    area.set_can_focus(false);

    let status = gtk::Label::new(Some(&status_text(&report, "lista")));
    status.set_xalign(0.0);
    status.set_margin_start(PAD);
    status.set_margin_end(PAD);
    status.set_margin_bottom(6);
    status.set_focusable(false);

    let layout = gtk::Box::new(gtk::Orientation::Vertical, 4);
    layout.append(&area);
    layout.append(&status);
    window.set_child(Some(&layout));

    let ui = Rc::new(PanelUi {
        grid: RefCell::new(grid),
        ink: RefCell::new(InkCollector::from_config(&report.config.ink)),
        config: report.config.clone(),
        status: status.clone(),
        area: area.clone(),
        window: window.clone(),
        started: Instant::now(),
        notice: RefCell::new("lista".into()),
        tablet_contact: Cell::new(false),
    });

    area.set_draw_func({
        let ui = Rc::clone(&ui);
        move |_area, cr, _w, _h| {
            draw_panel(cr, &ui);
        }
    });

    bind_pointer_input(&area, Rc::clone(&ui));
    start_tablet_reader(Rc::clone(&ui));

    let hints = report.config.window.clone();
    let width = grid_w as u32;
    let height = (grid_h + 36) as u32;
    let steal_focus = hints.steal_focus;
    let last_foreign = Rc::new(Cell::new(0u32));

    window.connect_realize({
        let hints_realize = hints.clone();
        move |window| {
            apply_native_hints(window, &hints_realize, width, height);
        }
    });
    window.connect_map({
        let hints_map = hints.clone();
        move |window| {
            apply_native_hints(window, &hints_map, width, height);
            let window = window.clone();
            let hints_later = hints_map.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(180), move || {
                apply_native_hints(&window, &hints_later, width, height);
            });
        }
    });

    if !steal_focus {
        remember_foreign_focus(&last_foreign, &window);

        let last_foreign_track = Rc::clone(&last_foreign);
        let window_track = window.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
            remember_foreign_focus(&last_foreign_track, &window_track);
            glib::ControlFlow::Continue
        });

        let last_foreign_active = Rc::clone(&last_foreign);
        window.connect_is_active_notify({
            let last_foreign_active = Rc::clone(&last_foreign_active);
            move |window| {
                if window.is_active() {
                    schedule_restore_focus(&last_foreign_active, window);
                }
            }
        });

        let click = gtk::GestureClick::new();
        click.set_button(0);
        let last_foreign_click = Rc::clone(&last_foreign);
        let window_click = window.clone();
        click.connect_released(move |_gesture, _n, _x, _y| {
            schedule_restore_focus(&last_foreign_click, &window_click);
        });
        window.add_controller(click);
    }

    if report.config.app.start_hidden {
        window.set_visible(false);
    } else if report.config.window.steal_focus {
        window.present();
    } else {
        window.set_visible(true);
        apply_focus_policy(&window, false);
        schedule_restore_focus(&last_foreign, &window);
    }
    Ok(())
}

fn bind_pointer_input(area: &gtk::DrawingArea, ui: Rc<PanelUi>) {
    let stylus = gtk::GestureStylus::new();
    stylus.set_stylus_only(true);

    stylus.connect_proximity({
        let ui = Rc::clone(&ui);
        move |gesture, _x, _y| {
            if stylus_from_pen(gesture) {
                ui.ink.borrow_mut().set_pen_proximity(true);
            }
        }
    });
    stylus.connect_down({
        let ui = Rc::clone(&ui);
        move |gesture, x, y| {
            if ui.tablet_contact.get() || !stylus_from_pen(gesture) {
                return;
            }
            begin_stroke(
                &ui,
                x,
                y,
                stylus_point(gesture, &ui, x, y),
                PointerKind::Pen,
            );
        }
    });
    stylus.connect_motion({
        let ui = Rc::clone(&ui);
        move |gesture, x, y| {
            if ui.tablet_contact.get() || !stylus_from_pen(gesture) {
                return;
            }
            if ui.ink.borrow().current_stroke().is_some() {
                ui.ink
                    .borrow_mut()
                    .on_move(stylus_point(gesture, &ui, x, y));
                ui.area.queue_draw();
            } else {
                ui.ink.borrow_mut().on_hover();
            }
        }
    });
    stylus.connect_up({
        let ui = Rc::clone(&ui);
        move |gesture, _x, _y| {
            if ui.tablet_contact.get() || !stylus_from_pen(gesture) {
                return;
            }
            finish_stroke(&ui);
        }
    });
    area.add_controller(stylus);

    let drag = gtk::GestureDrag::new();
    drag.connect_drag_begin({
        let ui = Rc::clone(&ui);
        move |gesture, x, y| {
            let kind = pointer_kind(gesture);
            begin_stroke(&ui, x, y, mouse_point(&ui, x, y), kind);
        }
    });
    drag.connect_drag_update({
        let ui = Rc::clone(&ui);
        move |gesture, offset_x, offset_y| {
            let Some((start_x, start_y)) = gesture.start_point() else {
                return;
            };
            if ui.ink.borrow().current_stroke().is_some() {
                ui.ink.borrow_mut().on_move(mouse_point(
                    &ui,
                    start_x + offset_x,
                    start_y + offset_y,
                ));
                ui.area.queue_draw();
            }
        }
    });
    drag.connect_drag_end({
        let ui = Rc::clone(&ui);
        move |_gesture, _x, _y| {
            finish_stroke(&ui);
        }
    });
    area.add_controller(drag);

    let motion = gtk::EventControllerMotion::new();
    motion.connect_leave({
        let ui = Rc::clone(&ui);
        move |_controller| {
            if !ui.tablet_contact.get() {
                ui.ink.borrow_mut().set_pen_proximity(false);
            }
        }
    });
    area.add_controller(motion);
}

fn start_tablet_reader(ui: Rc<PanelUi>) {
    let Some(device) = tablet::find_pen_tablet() else {
        set_notice(&ui, "E-TIN-01: sin tableta; se usa el ratón");
        return;
    };
    set_notice(&ui, &format!("tableta {}", device.name));

    let stop = Arc::new(AtomicBool::new(false));
    ui.window.connect_destroy({
        let stop = Arc::clone(&stop);
        move |_| stop.store(true, Ordering::Relaxed)
    });

    let (tx, rx) = std::sync::mpsc::channel::<TabletSample>();
    tablet::spawn_reader(device, stop, move |sample| {
        let _ = tx.send(sample);
    });
    glib::timeout_add_local(std::time::Duration::from_millis(8), move || {
        while let Ok(sample) = rx.try_recv() {
            handle_tablet_sample(&ui, sample);
        }
        glib::ControlFlow::Continue
    });
}

fn handle_tablet_sample(ui: &PanelUi, sample: TabletSample) {
    ui.ink.borrow_mut().set_pen_proximity(sample.proximity);
    let Some(widget) = tablet_widget_point(ui, sample) else {
        if !sample.proximity {
            ui.tablet_contact.set(false);
        }
        return;
    };

    if sample.hovering {
        if ui.tablet_contact.get() {
            ui.tablet_contact.set(false);
            finish_stroke(ui);
        } else {
            ui.ink.borrow_mut().on_hover();
        }
        return;
    }

    if sample.contact {
        let point = tablet::sample_point(sample, widget);
        if !ui.tablet_contact.get() {
            ui.tablet_contact.set(true);
            begin_stroke(ui, widget.0, widget.1, point, PointerKind::Pen);
        } else if ui.ink.borrow().current_stroke().is_some() {
            ui.ink.borrow_mut().on_move(point);
            ui.area.queue_draw();
        }
        return;
    }

    if ui.tablet_contact.get() {
        ui.tablet_contact.set(false);
        finish_stroke(ui);
    }
}

fn tablet_widget_point(ui: &PanelUi, sample: TabletSample) -> Option<(f64, f64)> {
    let surface = ui.window.surface()?;
    let display = gtk::prelude::WidgetExt::display(&ui.window);
    let monitor = display.monitor_at_surface(&surface)?;
    let geo = monitor.geometry();
    let screen = tablet::map_to_monitor(
        sample.nx,
        sample.ny,
        (geo.x(), geo.y(), geo.width(), geo.height()),
    );
    let xid = panel_xid(&ui.window)?;
    let origin = crate::x11::window_origin(xid)?;
    Some(tablet::screen_to_widget(screen, origin))
}

fn begin_stroke(ui: &PanelUi, x: f64, y: f64, point: Point, kind: PointerKind) {
    let cell = ui.grid.borrow().cell_at(x, y, f64::from(PAD));
    let started = ui.ink.borrow_mut().on_down(
        point,
        cell,
        kind,
        ui.config.tablet.allow_mouse,
        ui.config.tablet.prefer_pen,
    );
    if started {
        if let Some(cell) = cell {
            ui.grid.borrow_mut().cursor = cell;
        }
        ui.area.queue_draw();
    }
}

fn finish_stroke(ui: &PanelUi) {
    let end = ui.ink.borrow_mut().on_up();
    match end {
        StrokeEnd::Saved { cell, mut stroke } => {
            let rect = ui.grid.borrow().cell_rect(cell, f64::from(PAD));
            stroke.clip_to_rect(rect.0, rect.1, rect.2, rect.3);
            if !stroke.has_pressure {
                set_notice(ui, "E-TIN-09: sin presión; grosor fijo");
            }
            let saved =
                ui.grid
                    .borrow_mut()
                    .push_stroke(cell, stroke, ui.config.ink.max_strokes_per_cell);
            if saved {
                set_notice(ui, "trazo guardado");
            } else {
                set_notice(ui, "E-ENT-03: tope de trazos");
            }
        }
        StrokeEnd::Accidental => set_notice(ui, "E-TIN-03: toque accidental"),
        StrokeEnd::Full | StrokeEnd::Ignored => {}
    }
    ui.area.queue_draw();
    reapply_window_hints(ui);
}

fn reapply_window_hints(ui: &PanelUi) {
    let width = ui.area.content_width().max(1) as u32;
    let height = (ui.area.content_height() + 36).max(1) as u32;
    apply_native_hints(&ui.window, &ui.config.window, width, height);
}

fn stylus_point(gesture: &gtk::GestureStylus, ui: &PanelUi, x: f64, y: f64) -> Point {
    let pressure = gesture.axis(gdk::AxisUse::Pressure).unwrap_or(0.0) as f32;
    Point {
        x: x as f32,
        y: y as f32,
        pressure,
        tilt_x: gesture.axis(gdk::AxisUse::Xtilt).unwrap_or(0.0) as f32,
        tilt_y: gesture.axis(gdk::AxisUse::Ytilt).unwrap_or(0.0) as f32,
        t_ms: ui.started.elapsed().as_millis() as u32,
    }
}

fn mouse_point(ui: &PanelUi, x: f64, y: f64) -> Point {
    Point {
        x: x as f32,
        y: y as f32,
        pressure: 1.0,
        tilt_x: 0.0,
        tilt_y: 0.0,
        t_ms: ui.started.elapsed().as_millis() as u32,
    }
}

fn stylus_from_pen(gesture: &gtk::GestureStylus) -> bool {
    matches!(
        gesture.current_event_device().map(|device| device.source()),
        Some(gdk::InputSource::Pen)
    )
}

fn pointer_kind(gesture: &gtk::GestureDrag) -> PointerKind {
    match gesture.current_event_device().map(|device| device.source()) {
        Some(gdk::InputSource::Pen) => PointerKind::Pen,
        Some(gdk::InputSource::Touchscreen) => PointerKind::Touch,
        _ => PointerKind::Mouse,
    }
}

fn set_notice(ui: &PanelUi, text: &str) {
    *ui.notice.borrow_mut() = text.to_string();
    ui.status.set_text(&format!(
        "Fase 3 · tinta {}×{} · {} · IA apagada",
        ui.config.grid.cols, ui.config.grid.rows, text
    ));
}

fn panel_xid(window: &gtk::ApplicationWindow) -> Option<u32> {
    let surface = window.surface()?;
    #[cfg(target_os = "linux")]
    {
        use gdk4_x11::X11Surface;
        surface
            .downcast::<X11Surface>()
            .ok()
            .map(|x11| x11.xid() as u32)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = surface;
        None
    }
}

fn remember_foreign_focus(last_foreign: &Cell<u32>, window: &gtk::ApplicationWindow) {
    let Some(active) = crate::x11::active_window() else {
        return;
    };
    if active == 0 {
        return;
    }
    if panel_xid(window) == Some(active) {
        return;
    }
    last_foreign.set(active);
}

fn restore_foreign_focus(last_foreign: &Cell<u32>, window: &gtk::ApplicationWindow) {
    let dest = last_foreign.get();
    if dest == 0 || panel_xid(window) == Some(dest) {
        return;
    }
    crate::x11::activate_window(dest);
}

fn schedule_restore_focus(last_foreign: &Rc<Cell<u32>>, window: &gtk::ApplicationWindow) {
    restore_foreign_focus(last_foreign, window);
    for delay_ms in [40, 120, 240] {
        let last_foreign = Rc::clone(last_foreign);
        let window = window.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(delay_ms), move || {
            restore_foreign_focus(&last_foreign, &window);
        });
    }
}

fn apply_focus_policy(window: &gtk::ApplicationWindow, steal_focus: bool) {
    let accept = steal_focus;
    window.set_focusable(accept);
    window.set_can_focus(accept);
    window.set_focus_on_click(accept);
}

fn apply_native_hints(
    window: &gtk::ApplicationWindow,
    hints: &crate::config::WindowConfig,
    width: u32,
    height: u32,
) {
    let Some(surface) = window.surface() else {
        return;
    };

    #[cfg(target_os = "linux")]
    {
        use gdk4_x11::X11Surface;
        if let Ok(x11) = surface.downcast::<X11Surface>() {
            crate::x11::apply_panel_hints(
                x11.xid() as u32,
                &crate::x11::PanelHints {
                    always_on_top: hints.always_on_top,
                    steal_focus: hints.steal_focus,
                    dock: &hints.dock,
                    x: hints.x,
                    y: hints.y,
                    width,
                    height,
                },
            );
        }
    }
}

fn status_text(report: &BootReport, notice: &str) -> String {
    format!(
        "Fase 3 · tinta {}×{} · {} · IA apagada",
        report.config.grid.cols, report.config.grid.rows, notice
    )
}

fn draw_panel(cr: &gtk::cairo::Context, ui: &PanelUi) {
    let pad = f64::from(PAD);
    cr.set_source_rgb(0.96, 0.95, 0.92);
    let _ = cr.paint();

    let grid = ui.grid.borrow();
    let size = f64::from(grid.cell_size);
    for index in 0..grid.len() {
        let (cx, cy) = grid.cell_origin(index);
        let x = pad + f64::from(cx);
        let y = pad + f64::from(cy);
        if index == grid.cursor {
            cr.set_source_rgb(0.86, 0.91, 0.98);
            cr.rectangle(x + 1.0, y + 1.0, size - 2.0, size - 2.0);
            let _ = cr.fill();
        }
        cr.set_source_rgb(0.35, 0.38, 0.42);
        cr.set_line_width(1.0);
        cr.rectangle(x + 0.5, y + 0.5, size - 1.0, size - 1.0);
        let _ = cr.stroke();

        if let Some(cell) = grid.cell(index) {
            let _ = cr.save();
            cr.rectangle(x, y, size, size);
            cr.clip();
            for stroke in &cell.strokes {
                draw_stroke(cr, stroke, &ui.config);
            }
            let _ = cr.restore();
        }
    }

    let ink = ui.ink.borrow();
    if let (Some(cell), Some(stroke)) = (ink.origin_cell(), ink.current_stroke()) {
        let (x0, y0, x1, y1) = grid.cell_rect(cell, pad);
        let _ = cr.save();
        cr.rectangle(
            f64::from(x0),
            f64::from(y0),
            f64::from(x1 - x0),
            f64::from(y1 - y0),
        );
        cr.clip();
        draw_stroke(cr, stroke, &ui.config);
        let _ = cr.restore();
    }
}

fn draw_stroke(cr: &gtk::cairo::Context, stroke: &Stroke, config: &Config) {
    if stroke.points.is_empty() {
        return;
    }
    cr.set_source_rgb(0.12, 0.14, 0.18);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.set_line_join(gtk::cairo::LineJoin::Round);

    if stroke.points.len() == 1 {
        let point = stroke.points[0];
        let width = stroke_width(config, stroke.has_pressure, point.pressure);
        cr.set_line_width(width);
        cr.arc(
            f64::from(point.x),
            f64::from(point.y),
            width / 2.0,
            0.0,
            std::f64::consts::TAU,
        );
        let _ = cr.fill();
        return;
    }

    for pair in stroke.points.windows(2) {
        let width = stroke_width(config, stroke.has_pressure, pair[1].pressure);
        cr.set_line_width(width);
        cr.move_to(f64::from(pair[0].x), f64::from(pair[0].y));
        cr.line_to(f64::from(pair[1].x), f64::from(pair[1].y));
        let _ = cr.stroke();
    }
}

fn stroke_width(config: &Config, has_pressure: bool, pressure: f32) -> f64 {
    let base = f64::from(config.grid.line_width);
    if config.grid.pressure_width && has_pressure {
        base * (0.45 + 0.9 * f64::from(pressure.clamp(0.0, 1.0)))
    } else {
        base
    }
}
