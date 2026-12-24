//! Panel GTK4: ventana always-on-top, sin robar el foco, cuadrícula vacía.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

use crate::app::BootReport;
use crate::error::{Error, ErrorCode};
use crate::grid::Grid;

const APP_ID: &str = "ar.screenwriter.Panel";
const PAD: i32 = 10;

/// Abre el panel y entra en el bucle GTK. No reconoce tinta todavía.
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

    let grid_draw = grid.clone();
    area.set_draw_func(move |_area, cr, _w, _h| {
        draw_grid(cr, &grid_draw);
    });

    let status = gtk::Label::new(Some(&status_text(&report)));
    status.set_xalign(0.0);
    status.set_margin_start(PAD);
    status.set_margin_end(PAD);
    status.set_margin_bottom(6);
    status.set_focusable(false);

    let layout = gtk::Box::new(gtk::Orientation::Vertical, 4);
    layout.append(&area);
    layout.append(&status);
    window.set_child(Some(&layout));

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
    for delay_ms in [40, 120] {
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

fn status_text(report: &BootReport) -> String {
    let perfil = if report.first_run() {
        "sin entrenar"
    } else {
        "perfil cargado"
    };
    format!(
        "Fase 2 · cuadrícula {}×{} · {} · IA apagada",
        report.config.grid.cols, report.config.grid.rows, perfil
    )
}

fn draw_grid(cr: &gtk::cairo::Context, grid: &Grid) {
    let pad = f64::from(PAD);
    cr.set_source_rgb(0.96, 0.95, 0.92);
    let _ = cr.paint();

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
    }
}
