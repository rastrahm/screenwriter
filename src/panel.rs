//! Panel GTK4: ventana always-on-top, sin robar el foco, tinta, entrenamiento, reconocimiento y Enter.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::time::Instant;

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

use crate::ai::{self, AiAssist, Suggestion};
use crate::app::BootReport;
use crate::config::Config;
use crate::error::{Error, ErrorCode};
use crate::grid::Grid;
use crate::ibus::EngineHandle;
use crate::inject::{self, FocusSnapshot, SendReport, SpecialKey};
use crate::ink::{InkCollector, Point, PointerKind, Stroke, StrokeEnd};
use crate::ipc::{PanelCmd, PrimaryInstance};
use crate::keyboard::{KeyCap, KeyOutput, KeyboardState};
use crate::profile;
use crate::recognize::{self, RecognizeInput, Recognizer};
use crate::tablet::{self, TabletSample};
use crate::train::{TrainError, Trainer};

const APP_ID: &str = "ar.screenwriter.Panel";
const PAD: i32 = 10;

struct PanelUi {
    grid: RefCell<Grid>,
    ink: RefCell<InkCollector>,
    trainer: RefCell<Trainer>,
    recognizer: RefCell<Box<dyn Recognizer>>,
    cnn_cache: PathBuf,
    ai: Arc<dyn AiAssist>,
    train_mode: Cell<bool>,
    keyboard_mode: Cell<bool>,
    recognize_token: Cell<u64>,
    pending_cell: Cell<Option<usize>>,
    config: RefCell<Config>,
    config_path: PathBuf,
    profile_path: PathBuf,
    backup_path: PathBuf,
    status: gtk::Label,
    prompt: gtk::Label,
    train_box: gtk::Box,
    write_box: gtk::Box,
    keyboard_box: gtk::Box,
    area: gtk::DrawingArea,
    window: gtk::ApplicationWindow,
    started: Instant,
    notice: RefCell<String>,
    tablet_contact: Cell<bool>,
    tablet_open: Cell<bool>,
    closing: Cell<bool>,
    last_foreign: Rc<Cell<u32>>,
    sending: Cell<bool>,
    ibus: Option<EngineHandle>,
    placed: Cell<bool>,
    settings_window: RefCell<Option<gtk::Window>>,
    last_action: Cell<Option<Instant>>,
    keyboard: RefCell<KeyboardState>,
    keyboard_keys: RefCell<Vec<(gtk::Button, KeyCap)>>,
    last_key: Cell<Option<(KeyCap, Instant)>>,
    keyboard_password_ok: Cell<bool>,
}

/// Abre el panel y entra en el bucle GTK.
pub fn run(
    report: BootReport,
    instance: PrimaryInstance,
    ibus: Option<EngineHandle>,
) -> Result<(), Error> {
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    let report = Rc::new(report);
    let mut instance = instance;
    let commands = instance.take_commands();
    let commands = Rc::new(RefCell::new(commands));
    let ibus = ibus.clone();
    app.connect_activate(move |app| {
        if let Err(err) = build_window(app, Rc::clone(&report), ibus.clone()) {
            eprintln!("{err}");
            app.quit();
            return;
        }
        if let Some(window) = app.windows().into_iter().next()
            && let Ok(window) = window.downcast::<gtk::ApplicationWindow>()
            && let Some(rx) = commands.borrow_mut().take()
        {
            listen_fifo(window, rx);
        }
    });

    let code = app.run_with_args::<&str>(&[]);
    drop(instance);
    if code == glib::ExitCode::SUCCESS {
        Ok(())
    } else {
        Err(Error::Fatal {
            code: ErrorCode::Arr06,
            message: "el toolkit gráfico no inició".into(),
        })
    }
}

fn build_window(
    app: &gtk::Application,
    report: Rc<BootReport>,
    ibus: Option<EngineHandle>,
) -> Result<(), Error> {
    let grid = Grid::from_config(&report.config.grid);
    let grid_w = grid.pixel_width() as i32 + PAD * 2;
    let grid_h = grid.pixel_height() as i32 + PAD * 2;

    let start_train = report.first_run() && report.config.train.required_on_first_run;
    let train_extra = mode_extra(start_train);
    let (start_w, start_h) =
        saved_or_default_size(&report.config.window, grid_w, grid_h, train_extra);
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("ScreenWriter")
        .default_width(start_w)
        .default_height(start_h)
        .resizable(true)
        .build();
    window.set_size_request(grid_w.clamp(360, 480), 120);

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

    let prompt = gtk::Label::new(None);
    prompt.set_xalign(0.0);
    prompt.set_margin_start(PAD);
    prompt.set_focusable(false);

    let train_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let write_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    write_box.set_margin_start(PAD);
    write_box.set_margin_end(PAD);
    let keyboard_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    keyboard_box.set_margin_start(PAD);
    keyboard_box.set_margin_end(PAD);
    keyboard_box.set_visible(false);
    let layout = gtk::Box::new(gtk::Orientation::Vertical, 4);
    layout.append(&train_box);
    layout.append(&area);
    layout.append(&keyboard_box);
    layout.append(&write_box);
    layout.append(&status);
    window.set_child(Some(&layout));

    let trainer = Trainer::new(
        report.profile.profile.clone(),
        &report.config.recognize.charset,
        &report.config.train,
        report.config.recognize.samples_max,
    );
    let ui = Rc::new(PanelUi {
        grid: RefCell::new(grid),
        ink: RefCell::new(InkCollector::from_config(&report.config.ink)),
        trainer: RefCell::new(trainer),
        recognizer: RefCell::new(recognize::make_recognizer(
            &report.config.recognize,
            &report.profile.profile,
            Some(&recognize::cnn_cache_in(&report.paths.data_dir)),
        )),
        cnn_cache: recognize::cnn_cache_in(&report.paths.data_dir),
        ai: ai::choose_assist(&report.config).assist,
        train_mode: Cell::new(start_train),
        keyboard_mode: Cell::new(false),
        recognize_token: Cell::new(0),
        pending_cell: Cell::new(None),
        config: RefCell::new(report.config.clone()),
        config_path: report.paths.config_file.clone(),
        profile_path: report.paths.profile_file.clone(),
        backup_path: report.paths.profile_backup.clone(),
        status: status.clone(),
        prompt: prompt.clone(),
        train_box: train_box.clone(),
        write_box: write_box.clone(),
        keyboard_box: keyboard_box.clone(),
        area: area.clone(),
        window: window.clone(),
        started: Instant::now(),
        notice: RefCell::new("lista".into()),
        tablet_contact: Cell::new(false),
        tablet_open: Cell::new(false),
        closing: Cell::new(false),
        last_foreign: Rc::new(Cell::new(0u32)),
        sending: Cell::new(false),
        ibus,
        placed: Cell::new(false),
        settings_window: RefCell::new(None),
        last_action: Cell::new(None),
        keyboard: RefCell::new(KeyboardState::default()),
        keyboard_keys: RefCell::new(Vec::new()),
        last_key: Cell::new(None),
        keyboard_password_ok: Cell::new(false),
    });
    build_write_controls(&ui);
    build_train_controls(&ui);
    build_keyboard(&ui);
    apply_mode(&ui);

    area.set_draw_func({
        let ui = Rc::clone(&ui);
        move |_area, cr, _w, _h| {
            draw_panel(cr, &ui);
        }
    });

    bind_pointer_input(&area, Rc::clone(&ui));
    bind_candidate_menu(&area, Rc::clone(&ui));
    area.connect_resize({
        let ui = Rc::clone(&ui);
        move |_area, width, height| {
            fit_grid_to_area(&ui, width, height);
        }
    });
    start_tablet_reader(Rc::clone(&ui));
    if ui.ibus.is_some() {
        let ui_ibus = Rc::clone(&ui);
        glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
            let notice = ui_ibus.notice.borrow().clone();
            set_notice(&ui_ibus, &notice);
            glib::ControlFlow::Continue
        });
    }

    let hints = report.config.window.clone();
    let width = start_w as u32;
    let height = start_h as u32;
    let steal_focus = hints.steal_focus;
    let last_foreign = Rc::clone(&ui.last_foreign);

    window.connect_realize({
        let ui_realize = Rc::clone(&ui);
        move |window| {
            place_or_refresh_hints(&ui_realize, window, width, height);
        }
    });
    window.connect_map({
        let ui_map = Rc::clone(&ui);
        move |window| {
            place_or_refresh_hints(&ui_map, window, width, height);
            let ui_later = Rc::clone(&ui_map);
            let window = window.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(180), move || {
                place_or_refresh_hints(&ui_later, &window, width, height);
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

    window.connect_close_request({
        let ui = Rc::clone(&ui);
        move |window| on_close_request(&ui, window)
    });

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

fn listen_fifo(window: gtk::ApplicationWindow, rx: std::sync::mpsc::Receiver<PanelCmd>) {
    glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
        while let Ok(cmd) = rx.try_recv() {
            apply_panel_cmd(&window, cmd);
        }
        glib::ControlFlow::Continue
    });
}

fn apply_panel_cmd(window: &gtk::ApplicationWindow, cmd: PanelCmd) {
    match cmd {
        PanelCmd::Show => show_panel(window),
        PanelCmd::Hide => window.set_visible(false),
        PanelCmd::Toggle => {
            if window.is_visible() {
                window.set_visible(false);
            } else {
                show_panel(window);
            }
        }
        PanelCmd::Quit => window.close(),
    }
}

fn show_panel(window: &gtk::ApplicationWindow) {
    window.set_visible(true);
    apply_focus_policy(window, false);
}

fn bind_pointer_input(area: &gtk::DrawingArea, ui: Rc<PanelUi>) {
    let stylus = gtk::GestureStylus::new();
    stylus.set_stylus_only(true);

    stylus.connect_proximity({
        let ui = Rc::clone(&ui);
        move |gesture, _x, _y| {
            if ui.tablet_open.get() {
                return;
            }
            if stylus_from_pen(gesture) {
                ui.ink.borrow_mut().set_pen_proximity(true);
            }
        }
    });
    stylus.connect_down({
        let ui = Rc::clone(&ui);
        move |gesture, x, y| {
            if ui.tablet_open.get() || ui.tablet_contact.get() || !stylus_from_pen(gesture) {
                return;
            }
            begin_stroke(
                &ui,
                x,
                y,
                stylus_point(&ui, gesture, x, y),
                PointerKind::Pen,
            );
        }
    });
    stylus.connect_motion({
        let ui = Rc::clone(&ui);
        move |gesture, x, y| {
            if ui.tablet_open.get() || ui.tablet_contact.get() || !stylus_from_pen(gesture) {
                return;
            }
            if ui.ink.borrow().current_stroke().is_some() {
                ui.ink
                    .borrow_mut()
                    .on_move(stylus_point(&ui, gesture, x, y));
                ui.area.queue_draw();
            } else {
                ui.ink.borrow_mut().on_hover();
            }
        }
    });
    stylus.connect_up({
        let ui = Rc::clone(&ui);
        move |gesture, _x, _y| {
            if ui.tablet_open.get() || ui.tablet_contact.get() || !stylus_from_pen(gesture) {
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
            if gtk_drag_blocked(&ui) || drag_from_tablet(gesture) {
                return;
            }
            let kind = pointer_kind(gesture);
            begin_stroke(&ui, x, y, mouse_point(&ui, x, y), kind);
        }
    });
    drag.connect_drag_update({
        let ui = Rc::clone(&ui);
        move |gesture, offset_x, offset_y| {
            if gtk_drag_blocked(&ui) || drag_from_tablet(gesture) {
                return;
            }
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
        move |gesture, _x, _y| {
            if gtk_drag_blocked(&ui) || drag_from_tablet(gesture) {
                return;
            }
            finish_stroke(&ui);
        }
    });
    area.add_controller(drag);

    let motion = gtk::EventControllerMotion::new();
    motion.connect_leave({
        let ui = Rc::clone(&ui);
        move |_controller| {
            if !ui.tablet_open.get() && !ui.tablet_contact.get() {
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
    ui.tablet_open.set(true);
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

fn handle_tablet_sample(ui: &Rc<PanelUi>, sample: TabletSample) {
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
        if !point_in_area(ui, widget.0, widget.1) {
            if ui.tablet_contact.get() {
                ui.tablet_contact.set(false);
                finish_stroke(ui);
            }
            return;
        }
        let point = tablet::sample_point(sample, widget);
        if !ui.tablet_contact.get() {
            begin_stroke(ui, widget.0, widget.1, point, PointerKind::Pen);
            if ui.ink.borrow().current_stroke().is_some() {
                ui.tablet_contact.set(true);
            }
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
    let screen = tablet_screen_point(sample)?;
    let xid = panel_xid(&ui.window)?;
    let origin = crate::x11::window_origin(xid)?;
    let window_point = tablet::screen_to_widget(screen, origin);
    window_point_to_area(ui, window_point)
}

/// El cursor X11 es la referencia: la tableta con matriz identidad cubre
/// el escritorio virtual, no un solo monitor.
fn tablet_screen_point(sample: TabletSample) -> Option<(f64, f64)> {
    if let Some((x, y)) = crate::x11::pointer_position() {
        return Some((f64::from(x), f64::from(y)));
    }
    let desktop = crate::x11::desktop_size()?;
    Some(tablet::map_to_desktop(sample.nx, sample.ny, desktop))
}

fn window_point_to_area(ui: &PanelUi, window_point: (f64, f64)) -> Option<(f64, f64)> {
    let point = gtk::graphene::Point::new(window_point.0 as f32, window_point.1 as f32);
    let mapped = ui.window.compute_point(&ui.area, &point)?;
    Some((f64::from(mapped.x()), f64::from(mapped.y())))
}

fn point_in_area(ui: &PanelUi, x: f64, y: f64) -> bool {
    x >= 0.0 && y >= 0.0 && x <= f64::from(ui.area.width()) && y <= f64::from(ui.area.height())
}

/// El arrastre GTK no debe tocar un trazo que ya gobierna la tableta.
fn gtk_drag_blocked(ui: &PanelUi) -> bool {
    ui.tablet_contact.get()
        || (ui.config.borrow().tablet.prefer_pen && ui.ink.borrow().pen_in_proximity())
}

fn drag_from_tablet(gesture: &gtk::GestureDrag) -> bool {
    gesture
        .current_event_device()
        .is_some_and(|device| device_is_tablet(&device))
}

fn device_is_tablet(device: &gdk::Device) -> bool {
    if device.source() == gdk::InputSource::Pen {
        return true;
    }
    let name = device.name().to_ascii_lowercase();
    name.contains("tablet") || name.contains("pen")
}

fn begin_stroke(ui: &Rc<PanelUi>, x: f64, y: f64, point: Point, kind: PointerKind) {
    if ui.keyboard_mode.get() {
        return;
    }
    let cell = ui.grid.borrow().cell_at(x, y, f64::from(PAD));
    if !ui.train_mode.get()
        && ui.config.borrow().grid.advance_on_leave
        && let Some(next) = cell
        && let Some(prev) = ui.pending_cell.get()
        && prev != next
    {
        recognize_cell(ui, prev);
    }
    cancel_recognize_timer(ui);
    let (allow_mouse, prefer_pen) = {
        let config = ui.config.borrow();
        (config.tablet.allow_mouse, config.tablet.prefer_pen)
    };
    let started = ui
        .ink
        .borrow_mut()
        .on_down(point, cell, kind, allow_mouse, prefer_pen);
    if started {
        if let Some(cell) = cell {
            ui.grid.borrow_mut().cursor = cell;
        }
        ui.area.queue_draw();
    }
}

fn finish_stroke(ui: &Rc<PanelUi>) {
    let end = ui.ink.borrow_mut().on_up();
    match end {
        StrokeEnd::Saved { cell, mut stroke } => {
            if !ui.train_mode.get() && stroke.is_delete_gesture() {
                delete_by_gesture(ui, cell);
                ui.area.queue_draw();
                reapply_window_hints(ui);
                return;
            }
            let rect = ui.grid.borrow().cell_rect(cell, f64::from(PAD));
            stroke.clip_to_rect(rect.0, rect.1, rect.2, rect.3);
            if !stroke.has_pressure {
                set_notice(ui, "E-TIN-09: sin presión; grosor fijo");
            }
            let saved = ui.grid.borrow_mut().push_stroke(
                cell,
                stroke,
                ui.config.borrow().ink.max_strokes_per_cell,
            );
            if saved {
                set_notice(ui, "trazo guardado");
                if !ui.train_mode.get() {
                    schedule_recognize(ui, cell);
                }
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

fn cancel_recognize_timer(ui: &PanelUi) {
    ui.recognize_token
        .set(ui.recognize_token.get().wrapping_add(1));
}

fn schedule_recognize(ui: &Rc<PanelUi>, cell: usize) {
    ui.pending_cell.set(Some(cell));
    let token = ui.recognize_token.get().wrapping_add(1);
    ui.recognize_token.set(token);
    let ui_timer = Rc::clone(ui);
    let wait = u64::from(ui.config.borrow().grid.recognize_on_pen_up_ms);
    glib::timeout_add_local_once(std::time::Duration::from_millis(wait), move || {
        if ui_timer.recognize_token.get() == token {
            recognize_cell(&ui_timer, cell);
        }
    });
}

fn recognize_cell(ui: &Rc<PanelUi>, index: usize) {
    if ui.train_mode.get() {
        return;
    }
    ui.pending_cell.set(None);
    let (strokes, prev) = {
        let grid = ui.grid.borrow();
        let Some(cell) = grid.cell(index) else {
            return;
        };
        if !cell.has_ink() {
            return;
        }
        (cell.strokes.clone(), grid.prev_recognized(index))
    };
    let started = Instant::now();
    let profile = ui.trainer.borrow().profile.clone();
    let result = ui.recognizer.borrow().recognize(RecognizeInput {
        strokes: &strokes,
        profile: &profile,
        prev,
    });
    if started.elapsed().as_millis() > 150 {
        ui.grid.borrow_mut().apply_recognition(
            index,
            crate::recognize::Recognition {
                doubtful: true,
                ..crate::recognize::Recognition::none()
            },
        );
        set_notice(ui, "E-REC-03: el reconocedor tardó de más");
        ui.area.queue_draw();
        return;
    }
    if result.empty_profile {
        set_notice(ui, "E-REC-04: no hay caracteres entrenados");
        enter_train_mode(ui);
        return;
    }
    let notice = recognition_notice(&result);
    ui.grid.borrow_mut().apply_recognition(index, result);
    set_notice(ui, &notice);
    ui.area.queue_draw();
    sync_preedit(ui);
}

fn recognition_notice(result: &crate::recognize::Recognition) -> String {
    match (result.best, result.doubtful, result.candidates.len()) {
        (None, _, 0) => "E-REC-01: ningún carácter coincide".into(),
        (Some(ch), true, n) if n > 1 => {
            format!("E-REC-02: dudosa «{ch}» · {}%", result.confidence)
        }
        (Some(ch), true, _) => format!("dudosa «{ch}» · {}%", result.confidence),
        (Some(ch), false, _) => format!("«{ch}» · {}%", result.confidence),
        (None, _, _) => "E-REC-01: ningún carácter coincide".into(),
    }
}

fn bind_candidate_menu(area: &gtk::DrawingArea, ui: Rc<PanelUi>) {
    let click = gtk::GestureClick::new();
    click.set_button(3);
    click.connect_released(move |gesture, _n, x, y| {
        if ui.train_mode.get() || ui.keyboard_mode.get() {
            return;
        }
        let Some(index) = ui.grid.borrow().cell_at(x, y, f64::from(PAD)) else {
            return;
        };
        show_candidates(gesture.widget().as_ref(), &ui, index, x, y);
    });
    area.add_controller(click);
}

fn show_candidates(widget: Option<&gtk::Widget>, ui: &Rc<PanelUi>, index: usize, x: f64, y: f64) {
    let Some(widget) = widget else {
        return;
    };
    let (candidates, recognized) = {
        let grid = ui.grid.borrow();
        let Some(cell) = grid.cell(index) else {
            return;
        };
        (cell.candidates.clone(), cell.recognized)
    };
    if candidates.is_empty() && recognized.is_none() {
        set_notice(ui, "E-REC-01: ningún carácter coincide");
        return;
    }

    let popover = gtk::Popover::new();
    popover.set_parent(widget);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    let list = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    list.set_margin_start(6);
    list.set_margin_end(6);
    list.set_margin_top(6);
    list.set_margin_bottom(6);

    for candidate in candidates {
        let button = gtk::Button::with_label(&format!("{} {}", candidate.ch, candidate.confidence));
        button.set_focusable(false);
        let ui_pick = Rc::clone(ui);
        let popover_pick = popover.clone();
        let ch = candidate.ch;
        button.connect_clicked(move |_| {
            if ui_pick.grid.borrow_mut().choose_candidate(index, ch) {
                set_notice(&ui_pick, &format!("elegido «{ch}»"));
            } else {
                recognize_cell(&ui_pick, index);
                set_notice(&ui_pick, "E-REC-06: candidato fuera de juego");
            }
            ui_pick.area.queue_draw();
            sync_preedit(&ui_pick);
            popover_pick.popdown();
        });
        list.append(&button);
    }

    let clear = gtk::Button::with_label("Borrar");
    clear.set_focusable(false);
    let ui_clear = Rc::clone(ui);
    let popover_clear = popover.clone();
    clear.connect_clicked(move |_| {
        ui_clear.grid.borrow_mut().clear_cell(index);
        set_notice(&ui_clear, "celda limpia");
        ui_clear.area.queue_draw();
        sync_preedit(&ui_clear);
        popover_clear.popdown();
    });
    list.append(&clear);

    popover.set_child(Some(&list));
    popover.connect_closed(|popover| {
        popover.unparent();
    });
    popover.popup();
}

fn reapply_window_hints(ui: &PanelUi) {
    let width = ui.window.width().max(1) as u32;
    let height = ui.window.height().max(1) as u32;
    apply_native_hints(&ui.window, &ui.config.borrow().window, width, height, false);
}

fn place_or_refresh_hints(ui: &PanelUi, window: &gtk::ApplicationWindow, width: u32, height: u32) {
    let place = !ui.placed.get();
    apply_native_hints(window, &ui.config.borrow().window, width, height, place);
    if place && window.surface().is_some() {
        ui.placed.set(true);
    }
}

fn saved_or_default_size(
    window: &crate::config::WindowConfig,
    grid_w: i32,
    grid_h: i32,
    extra: i32,
) -> (i32, i32) {
    if window.remember_geometry && window.width > 0 && window.height > 0 {
        (window.width, window.height)
    } else {
        (grid_w.max(640), grid_h + extra)
    }
}

fn fit_grid_to_area(ui: &PanelUi, width: i32, height: i32) {
    if ui.keyboard_mode.get() || width <= 0 || height <= 0 {
        return;
    }
    let (cols, rows, old_size) = {
        let grid = ui.grid.borrow();
        (grid.cols, grid.rows, grid.cell_size)
    };
    let inner_w = (width - PAD * 2).max(1) as u32;
    let inner_h = (height - PAD * 2).max(1) as u32;
    let cell = (inner_w / cols.max(1))
        .min(inner_h / rows.max(1))
        .clamp(32, 192);
    if cell == old_size {
        return;
    }
    ui.grid.borrow_mut().scale_cells(cell, PAD as f32);
    ui.ink
        .borrow_mut()
        .scale_current(old_size, cell, PAD as f32, cols);
    ui.config.borrow_mut().grid.cell_size = cell;
    ui.area.queue_draw();
}

fn persist_geometry(ui: &PanelUi) {
    if !ui.config.borrow().window.remember_geometry {
        return;
    }
    let Some(xid) = panel_xid(&ui.window) else {
        return;
    };
    let Some((x, y)) = crate::x11::window_origin(xid) else {
        return;
    };
    {
        let mut config = ui.config.borrow_mut();
        config.window.x = x;
        config.window.y = y;
        config.window.width = ui.window.width().max(1);
        config.window.height = ui.window.height().max(1);
        config.grid.cell_size = ui.grid.borrow().cell_size;
    }
    let snapshot = ui.config.borrow().clone();
    let _ = crate::config::save(&ui.config_path, &snapshot);
}

fn rebuild_recognizer(ui: &PanelUi) {
    let profile = ui.trainer.borrow().profile.clone();
    let cache = ui.cnn_cache.clone();
    *ui.recognizer.borrow_mut() =
        recognize::make_recognizer(&ui.config.borrow().recognize, &profile, Some(&cache));
}

fn apply_grid_size(ui: &PanelUi) {
    let grid = Grid::from_config(&ui.config.borrow().grid);
    let grid_w = grid.pixel_width() as i32 + PAD * 2;
    let grid_h = grid.pixel_height() as i32 + PAD * 2;
    ui.area.set_content_width(grid_w);
    ui.area.set_content_height(grid_h);
    *ui.grid.borrow_mut() = grid;
    apply_mode(ui);
    let extra = mode_extra(ui.train_mode.get());
    let width = grid_w.max(360) as u32;
    let height = if ui.keyboard_mode.get() && !ui.train_mode.get() {
        292
    } else {
        (grid_h + extra).max(120) as u32
    };
    ui.window.set_default_size(width as i32, height as i32);
    if let Some(xid) = panel_xid(&ui.window) {
        crate::x11::resize_window(xid, width, height);
    }
}

fn apply_saved_config(ui: &Rc<PanelUi>, incoming: Config) {
    let previous = ui.config.borrow().clone();
    let saved = match crate::config::save(&ui.config_path, &incoming) {
        Ok(clean) => clean,
        Err(err) => {
            set_notice(ui, &format!("no se pudo guardar ajustes ({err})"));
            return;
        }
    };
    let grid_changed = previous.grid.rows != saved.grid.rows
        || previous.grid.cols != saved.grid.cols
        || previous.grid.cell_size != saved.grid.cell_size;
    let dock_changed = previous.window.dock != saved.window.dock;
    *ui.ink.borrow_mut() = InkCollector::from_config(&saved.ink);
    *ui.config.borrow_mut() = saved;
    rebuild_recognizer(ui);
    if grid_changed {
        apply_grid_size(ui);
    }
    if dock_changed {
        ui.placed.set(false);
        let width = ui.window.width().max(1) as u32;
        let height = ui.window.height().max(1) as u32;
        apply_native_hints(&ui.window, &ui.config.borrow().window, width, height, true);
        ui.placed.set(true);
    } else {
        reapply_window_hints(ui);
    }
    ui.area.queue_draw();
    let ai_changed = previous.ai.enabled != ui.config.borrow().ai.enabled
        || previous.ai.mode != ui.config.borrow().ai.mode
        || previous.ibus.enabled != ui.config.borrow().ibus.enabled;
    if ai_changed {
        set_notice(ui, "ajustes guardados; IA e IBus se aplican al reiniciar");
    } else {
        set_notice(ui, "ajustes guardados");
    }
}

fn open_settings(ui: &Rc<PanelUi>) {
    if let Some(existing) = ui.settings_window.borrow().clone() {
        existing.present();
        set_notice(ui, "ajustes abiertos");
        return;
    }
    let ui_save = Rc::clone(ui);
    let ui_close = Rc::clone(ui);
    let window = crate::settings::open(&ui.window, ui.config.borrow().clone(), move |config| {
        apply_saved_config(&ui_save, config);
    });
    window.connect_close_request(move |_| {
        ui_close.settings_window.borrow_mut().take();
        glib::Propagation::Proceed
    });
    *ui.settings_window.borrow_mut() = Some(window);
    set_notice(ui, "ajustes abiertos");
}

fn build_train_controls(ui: &Rc<PanelUi>) {
    ui.train_box.append(&ui.prompt);

    let scroll = gtk::ScrolledWindow::builder()
        .min_content_height(96)
        .max_content_height(96)
        .hexpand(true)
        .build();
    let chars = gtk::FlowBox::new();
    chars.set_selection_mode(gtk::SelectionMode::None);
    chars.set_max_children_per_line(16);
    chars.set_homogeneous(true);
    for ch in ui.trainer.borrow().charset.clone() {
        let button = gtk::Button::with_label(&ch.to_string());
        button.set_focusable(false);
        let ui_ch = Rc::clone(ui);
        button.connect_clicked(move |_| {
            if ui_ch.trainer.borrow_mut().begin(ch) {
                clear_training_ink(&ui_ch);
                refresh_prompt(&ui_ch);
            } else {
                set_notice(&ui_ch, "E-ENT-06: carácter fuera de juego");
            }
        });
        chars.insert(&button, -1);
    }
    scroll.set_child(Some(&chars));
    ui.train_box.append(&scroll);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_margin_start(PAD);
    buttons.set_margin_end(PAD);
    let save = gtk::Button::with_label("Guardar muestra");
    let clear = gtk::Button::with_label("Limpiar");
    let next = gtk::Button::with_label("Siguiente");
    let reset = gtk::Button::with_label("Reiniciar carácter");
    let write = gtk::Button::with_label("Escritura");
    for button in [&save, &clear, &next, &reset, &write] {
        button.set_focusable(false);
        buttons.append(button);
    }
    ui.train_box.append(&buttons);

    let settings = gtk::Button::with_label("Ajustes");
    settings.set_focusable(false);
    settings.set_halign(gtk::Align::Start);
    settings.set_margin_start(PAD);
    settings.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| open_settings(&ui)
    });
    ui.train_box.append(&settings);

    save.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| {
            if accept_action(&ui) {
                commit_current_sample(&ui);
            }
        }
    });
    clear.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| {
            clear_training_ink(&ui);
            set_notice(&ui, "celda limpia");
        }
    });
    next.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| {
            if !accept_action(&ui) {
                return;
            }
            ui.trainer.borrow_mut().next_char();
            clear_training_ink(&ui);
            refresh_prompt(&ui);
        }
    });
    reset.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| reset_current_char(&ui)
    });
    write.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| leave_train_mode(&ui)
    });

    let train_again = gtk::Button::with_label("Entrenar");
    train_again.set_focusable(false);
    train_again.set_halign(gtk::Align::Start);
    train_again.set_margin_start(PAD);
    train_again.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| enter_train_mode(&ui)
    });
    ui.prompt.set_widget_name("train-prompt");
    train_again.set_visible(!ui.train_mode.get());
    ui.write_box.append(&train_again);
}

fn build_write_controls(ui: &Rc<PanelUi>) {
    let enter = gtk::Button::with_label("Enter");
    enter.set_focusable(false);
    enter.set_widget_name("send-enter");
    enter.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| begin_send(&ui, false)
    });
    ui.write_box.append(&enter);

    let clear = gtk::Button::with_label("Limpiar");
    clear.set_focusable(false);
    clear.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| clear_writing(&ui)
    });
    ui.write_box.append(&clear);

    let back = gtk::Button::with_label("Retroceso");
    back.set_focusable(false);
    back.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| {
            if accept_action(&ui) {
                backspace_writing(&ui);
            }
        }
    });
    ui.write_box.append(&back);

    let keyboard = gtk::Button::with_label("Teclado");
    keyboard.set_focusable(false);
    keyboard.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| enter_keyboard_mode(&ui)
    });
    ui.write_box.append(&keyboard);

    let settings = gtk::Button::with_label("Ajustes");
    settings.set_focusable(false);
    settings.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| open_settings(&ui)
    });
    ui.write_box.append(&settings);
}

fn mode_extra(train: bool) -> i32 {
    if train { 224 } else { 72 }
}

fn apply_mode(ui: &PanelUi) {
    let train = ui.train_mode.get();
    let keyboard = ui.keyboard_mode.get() && !train;
    ui.train_box.set_visible(train);
    ui.write_box.set_visible(!train && !keyboard);
    ui.keyboard_box.set_visible(keyboard);
    ui.area.set_visible(!keyboard);
    let (grid_w, grid_h) = {
        let grid = ui.grid.borrow();
        (
            grid.pixel_width() as i32 + PAD * 2,
            grid.pixel_height() as i32 + PAD * 2,
        )
    };
    if ui.window.width() <= 1 || ui.window.height() <= 1 {
        let width = grid_w.max(640);
        let height = if keyboard {
            292
        } else {
            grid_h + mode_extra(train)
        };
        ui.window.set_default_size(width, height);
    }
    if train {
        refresh_prompt(ui);
        set_notice(ui, "modo entrenamiento");
    } else if keyboard {
        set_notice(ui, "modo teclado");
    } else {
        set_notice(ui, "modo escritura");
    }
    reapply_window_hints(ui);
}

fn refresh_prompt(ui: &PanelUi) {
    let trainer = ui.trainer.borrow();
    ui.prompt.set_text(&format!(
        "Entrenar «{}» · {} muestra(s) · mínimo {}",
        trainer.current,
        trainer.samples_of_current(),
        ui.config.borrow().train.min_samples_per_char
    ));
}

fn build_keyboard(ui: &Rc<PanelUi>) {
    for row_caps in crate::keyboard::rows() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        for cap in row_caps {
            let button = gtk::Button::with_label(&ui.keyboard.borrow().label(*cap));
            button.set_focusable(false);
            button.set_hexpand(true);
            if matches!(cap, KeyCap::Space) {
                button.set_hexpand(true);
            }
            bind_key_button(&button, Rc::clone(ui), *cap);
            row.append(&button);
            ui.keyboard_keys.borrow_mut().push((button, *cap));
        }
        ui.keyboard_box.append(&row);
    }

    let settings = gtk::Button::with_label("Ajustes");
    settings.set_focusable(false);
    settings.set_halign(gtk::Align::Start);
    settings.connect_clicked({
        let ui = Rc::clone(ui);
        move |_| open_settings(&ui)
    });
    ui.keyboard_box.append(&settings);
}

fn bind_key_button(button: &gtk::Button, ui: Rc<PanelUi>, cap: KeyCap) {
    button.connect_clicked(move |_| {
        if !accept_key(&ui, cap) {
            return;
        }
        handle_key(&ui, cap);
    });
}

fn accept_key(ui: &PanelUi, cap: KeyCap) -> bool {
    let now = Instant::now();
    if let Some((prev, at)) = ui.last_key.get()
        && prev == cap
        && now.duration_since(at) < std::time::Duration::from_millis(100)
    {
        return false;
    }
    ui.last_key.set(Some((cap, now)));
    true
}

fn handle_key(ui: &Rc<PanelUi>, cap: KeyCap) {
    let output = ui.keyboard.borrow_mut().press(cap);
    refresh_keyboard_labels(ui);
    match output {
        KeyOutput::None => {}
        KeyOutput::Cells => leave_keyboard_mode(ui),
        KeyOutput::Backspace => send_keyboard_special(ui, SpecialKey::Backspace),
        KeyOutput::Enter => send_keyboard_special(ui, SpecialKey::Enter),
        KeyOutput::Text(text) => send_keyboard_text(ui, &text),
    }
}

fn refresh_keyboard_labels(ui: &PanelUi) {
    let state = ui.keyboard.borrow();
    for (button, cap) in ui.keyboard_keys.borrow().iter() {
        button.set_label(&state.label(*cap));
    }
}

fn enter_keyboard_mode(ui: &PanelUi) {
    if ui.train_mode.get() {
        return;
    }
    cancel_recognize_timer(ui);
    ui.pending_cell.set(None);
    ui.keyboard_mode.set(true);
    ui.keyboard_password_ok.set(false);
    *ui.keyboard.borrow_mut() = KeyboardState::default();
    refresh_keyboard_labels(ui);
    if let Some(engine) = ui.ibus.as_ref() {
        engine.hide_preedit();
    }
    apply_mode(ui);
}

fn leave_keyboard_mode(ui: &PanelUi) {
    ui.keyboard_mode.set(false);
    apply_mode(ui);
    sync_preedit(ui);
}

fn send_keyboard_text(ui: &Rc<PanelUi>, text: &str) {
    send_keyboard_output(ui, Some(text.to_string()), None);
}

fn send_keyboard_special(ui: &Rc<PanelUi>, special: SpecialKey) {
    send_keyboard_output(ui, None, Some(special));
}

fn send_keyboard_output(ui: &Rc<PanelUi>, text: Option<String>, special: Option<SpecialKey>) {
    if ui.sending.get() {
        return;
    }
    let dest = destination_xid(ui);
    if ui.config.borrow().inject.refuse_password_hints
        && dest != 0
        && inject::password_hint(dest)
        && !ui.keyboard_password_ok.get()
    {
        ask_password_then_key(ui, text, special);
        return;
    }
    finish_keyboard_output(ui, text.as_deref(), special);
}

fn ask_password_then_key(ui: &Rc<PanelUi>, text: Option<String>, special: Option<SpecialKey>) {
    set_notice(ui, "E-ENV-07: el destino parece un campo de clave");
    let dialog = gtk::AlertDialog::builder()
        .message("E-ENV-07: posible campo de contraseña")
        .detail("¿Enviar teclas igual?")
        .buttons(["Enviar", "Cancelar"])
        .cancel_button(1)
        .default_button(1)
        .modal(true)
        .build();
    let ui_dialog = Rc::clone(ui);
    dialog.choose(
        Some(&ui.window),
        None::<&gtk::gio::Cancellable>,
        move |result| {
            if result == Ok(0) {
                ui_dialog.keyboard_password_ok.set(true);
                finish_keyboard_output(&ui_dialog, text.as_deref(), special);
            }
        },
    );
}

fn finish_keyboard_output(ui: &Rc<PanelUi>, text: Option<&str>, special: Option<SpecialKey>) {
    ui.sending.set(true);
    let report = if ibus_owns_text(ui) {
        send_keyboard_ibus(ui, text, special)
    } else {
        let panel = panel_xid(&ui.window).unwrap_or(0);
        if !ui.config.borrow().window.steal_focus {
            restore_foreign_focus(&ui.last_foreign, &ui.window);
        }
        inject::deliver_key(
            text,
            special,
            FocusSnapshot {
                panel,
                last_foreign: ui.last_foreign.get(),
            },
            &ui.config.borrow().inject,
        )
    };
    set_notice(ui, &report.status_line());
    ui.sending.set(false);
    if !ui.config.borrow().window.steal_focus {
        schedule_restore_focus(&ui.last_foreign, &ui.window);
    }
}

fn send_keyboard_ibus(ui: &PanelUi, text: Option<&str>, special: Option<SpecialKey>) -> SendReport {
    let Some(engine) = ui.ibus.as_ref() else {
        return SendReport::failed(ErrorCode::Ib03, "no hay motor IBus");
    };
    if let Some(text) = text {
        return match engine.commit(text) {
            Ok(()) => SendReport {
                outcome: inject::SendOutcome::Complete {
                    chars: text.chars().count(),
                },
                notices: vec!["commit IBus".into()],
                sink: Some("ibus"),
            },
            Err(err) => SendReport::failed(err.code, err.message),
        };
    }
    let keyval = match special {
        Some(SpecialKey::Backspace) => 0xff08,
        Some(SpecialKey::Enter) => 0xff0d,
        None => {
            return SendReport::failed(ErrorCode::Env09, "no hay tecla para enviar");
        }
    };
    match engine.forward_key(keyval) {
        Ok(()) => SendReport {
            outcome: inject::SendOutcome::Complete { chars: 1 },
            notices: vec!["tecla IBus".into()],
            sink: Some("ibus"),
        },
        Err(_) => {
            let panel = panel_xid(&ui.window).unwrap_or(0);
            inject::deliver_key(
                None,
                special,
                FocusSnapshot {
                    panel,
                    last_foreign: ui.last_foreign.get(),
                },
                &ui.config.borrow().inject,
            )
        }
    }
}

fn accept_action(ui: &PanelUi) -> bool {
    let now = Instant::now();
    if let Some(prev) = ui.last_action.get()
        && now.duration_since(prev) < std::time::Duration::from_millis(350)
    {
        return false;
    }
    ui.last_action.set(Some(now));
    true
}

fn clear_writing(ui: &PanelUi) {
    cancel_recognize_timer(ui);
    ui.grid.borrow_mut().clear_all();
    ui.pending_cell.set(None);
    ui.area.queue_draw();
    sync_preedit(ui);
    set_notice(ui, "cuadrícula limpia");
}

fn backspace_writing(ui: &PanelUi) {
    cancel_recognize_timer(ui);
    if ui.grid.borrow_mut().backspace() {
        ui.pending_cell.set(None);
        ui.area.queue_draw();
        sync_preedit(ui);
        set_notice(ui, "carácter borrado");
    } else {
        set_notice(ui, "E-EDI-01: no hay carácter para borrar");
    }
}

fn delete_by_gesture(ui: &PanelUi, cell: usize) {
    let occupied = ui
        .grid
        .borrow()
        .cell(cell)
        .is_some_and(|item| item.recognized.is_some() || item.has_ink());
    if occupied {
        cancel_recognize_timer(ui);
        ui.grid.borrow_mut().clear_cell(cell);
        ui.grid.borrow_mut().cursor = cell;
        ui.pending_cell.set(None);
        sync_preedit(ui);
        set_notice(ui, "carácter borrado");
    } else {
        backspace_writing(ui);
    }
}

fn clear_training_ink(ui: &PanelUi) {
    let len = ui.grid.borrow().len();
    for index in 0..len {
        ui.grid.borrow_mut().clear_cell(index);
    }
    ui.area.queue_draw();
}

fn commit_current_sample(ui: &PanelUi) {
    let strokes = ui.grid.borrow_mut().take_strokes(0);
    let result = ui.trainer.borrow_mut().commit_sample(strokes.clone());
    match result {
        Ok(count) => {
            ui.area.queue_draw();
            refresh_prompt(ui);
            if ui.config.borrow().train.autosave {
                persist_profile(ui);
            }
            set_notice(ui, &format!("muestra guardada ({count})"));
        }
        Err(TrainError::Empty) => {
            set_notice(ui, "E-ENT-01: hace falta un trazo");
        }
        Err(TrainError::ReadOnly) => {
            for stroke in strokes {
                let _ = ui.grid.borrow_mut().push_stroke(0, stroke, 99);
            }
            set_notice(ui, "E-PER-03: perfil de solo lectura");
        }
        Err(TrainError::OutsideCharset) => {
            set_notice(ui, "E-ENT-06: carácter fuera de juego");
        }
    }
}

fn reset_current_char(ui: &PanelUi) {
    let (ch, trained, current_count) = {
        let trainer = ui.trainer.borrow();
        (
            trainer.current,
            trainer.profile.sample_count(),
            trainer.samples_of_current(),
        )
    };
    if trained > 0 && current_count > 0 && trained == current_count {
        set_notice(ui, "E-ENT-07: se reinicia el último carácter entrenado");
    }
    ui.trainer.borrow_mut().reset_char(ch);
    clear_training_ink(ui);
    refresh_prompt(ui);
    if ui.config.borrow().train.autosave {
        persist_profile(ui);
    }
}

fn persist_profile(ui: &PanelUi) -> bool {
    let profile = ui.trainer.borrow().profile.clone();
    match profile::save(
        &profile,
        &ui.profile_path,
        &ui.backup_path,
        ui.config.borrow().train.backup_on_save,
    ) {
        Ok(()) => {
            ui.trainer.borrow_mut().dirty = false;
            true
        }
        Err(err) => {
            set_notice(ui, &format!("E-ENT-04: no se pudo guardar ({err})"));
            false
        }
    }
}

fn recognize_pending(ui: &Rc<PanelUi>) {
    cancel_recognize_timer(ui);
    let pending = ui.grid.borrow().unrecognized_ink();
    for index in pending {
        recognize_cell(ui, index);
        if ui.train_mode.get() {
            return;
        }
    }
}

fn destination_xid(ui: &PanelUi) -> u32 {
    let panel = panel_xid(&ui.window).unwrap_or(0);
    let active = crate::x11::active_window().unwrap_or(0);
    if active != 0 && active != panel {
        active
    } else {
        ui.last_foreign.get()
    }
}

fn begin_send(ui: &Rc<PanelUi>, close_after: bool) {
    if ui.train_mode.get() || ui.keyboard_mode.get() || ui.sending.get() {
        return;
    }
    ui.sending.set(true);
    recognize_pending(ui);
    if ui.train_mode.get() {
        ui.sending.set(false);
        return;
    }

    let doubtful = ui.grid.borrow().doubtful_count();
    if doubtful > 0 {
        set_notice(
            ui,
            &format!(
                "{}: {doubtful} celda(s) dudosa(s); se usa el primer candidato",
                ErrorCode::Rec05
            ),
        );
    }

    let local = inject::prepare_text(
        &ui.grid.borrow().text(),
        ui.config.borrow().inject.trailing_space,
    );
    if local.trim().is_empty() {
        set_notice(ui, "E-ENV-09: no hay texto para enviar");
        ui.sending.set(false);
        return;
    }

    if should_ask_ai(ui, &local) {
        ask_ai_then_send(ui, local, close_after);
        return;
    }
    proceed_send(ui, local, close_after);
}

fn should_ask_ai(ui: &PanelUi, local: &str) -> bool {
    if !ui.ai.enabled() {
        return false;
    }
    if ui.config.borrow().ai.trigger == "manual" {
        return false;
    }
    if ui.config.borrow().ai.only_if_low_confidence && ui.grid.borrow().doubtful_count() == 0 {
        return false;
    }
    if local.chars().count() as u32 > ui.config.borrow().ai.max_chars {
        set_notice(ui, "E-IA-11: texto largo; se omite la IA");
        return false;
    }
    true
}

fn ask_ai_then_send(ui: &Rc<PanelUi>, local: String, close_after: bool) {
    set_notice(ui, "consultando IA…");
    let ai = Arc::clone(&ui.ai);
    let prompt = local.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = ai.suggest(&prompt, None);
        let _ = tx.send(result);
    });
    let ui_poll = Rc::clone(ui);
    glib::timeout_add_local(std::time::Duration::from_millis(40), move || {
        match rx.try_recv() {
            Ok(Ok(Some(suggestion))) => {
                handle_suggestion(&ui_poll, local.clone(), suggestion, close_after);
                glib::ControlFlow::Break
            }
            Ok(Ok(None)) => {
                proceed_send(&ui_poll, local.clone(), close_after);
                glib::ControlFlow::Break
            }
            Ok(Err(err)) => {
                set_notice(
                    &ui_poll,
                    &format!("{}: {}; se envía el texto local", err.code, err.message),
                );
                proceed_send(&ui_poll, local.clone(), close_after);
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(TryRecvError::Disconnected) => {
                set_notice(&ui_poll, "E-IA-07: la IA no respondió; texto local");
                proceed_send(&ui_poll, local.clone(), close_after);
                glib::ControlFlow::Break
            }
        }
    });
}

fn handle_suggestion(ui: &Rc<PanelUi>, local: String, suggestion: Suggestion, close_after: bool) {
    if suggestion.text == local {
        proceed_send(ui, local, close_after);
        return;
    }
    if ui.config.borrow().ai.auto_apply {
        proceed_send(ui, suggestion.text, close_after);
        return;
    }
    let extra = if ai::word_count_changed(&local, &suggestion.text) {
        "E-IA-09: la IA cambió la cantidad de palabras"
    } else {
        "E-IA-10: revisá si cambió el sentido"
    };
    set_notice(ui, extra);
    let dialog = gtk::AlertDialog::builder()
        .message("Propuesta de la IA")
        .detail(format!("Local: {local}\nPropuesta: {}", suggestion.text))
        .buttons(["Usar propuesta", "Texto local", "Cancelar"])
        .cancel_button(2)
        .default_button(1)
        .modal(true)
        .build();
    let ui_dialog = Rc::clone(ui);
    let proposal = suggestion.text;
    dialog.choose(
        Some(&ui.window),
        None::<&gtk::gio::Cancellable>,
        move |result| match result {
            Ok(0) => proceed_send(&ui_dialog, proposal.clone(), close_after),
            Ok(1) => proceed_send(&ui_dialog, local.clone(), close_after),
            _ => ui_dialog.sending.set(false),
        },
    );
}

fn proceed_send(ui: &Rc<PanelUi>, text: String, close_after: bool) {
    let dest = destination_xid(ui);
    if ui.config.borrow().inject.refuse_password_hints && dest != 0 && inject::password_hint(dest) {
        ask_password_then_send(ui, text, close_after);
        return;
    }
    finish_send(ui, &text, close_after);
}

fn ask_password_then_send(ui: &Rc<PanelUi>, text: String, close_after: bool) {
    set_notice(ui, "E-ENV-07: el destino parece un campo de clave");
    let dialog = gtk::AlertDialog::builder()
        .message("E-ENV-07: posible campo de contraseña")
        .detail("¿Enviar el texto igual?")
        .buttons(["Enviar", "Cancelar"])
        .cancel_button(1)
        .default_button(1)
        .modal(true)
        .build();
    let ui_dialog = Rc::clone(ui);
    dialog.choose(
        Some(&ui.window),
        None::<&gtk::gio::Cancellable>,
        move |result| {
            if result == Ok(0) {
                finish_send(&ui_dialog, &text, close_after);
            } else {
                ui_dialog.sending.set(false);
            }
        },
    );
}

fn finish_send(ui: &Rc<PanelUi>, text: &str, close_after: bool) {
    let report = if ibus_owns_text(ui) {
        commit_ibus(ui, text)
    } else {
        let panel = panel_xid(&ui.window).unwrap_or(0);
        if !ui.config.borrow().window.steal_focus {
            restore_foreign_focus(&ui.last_foreign, &ui.window);
        }
        inject::deliver(
            text,
            FocusSnapshot {
                panel,
                last_foreign: ui.last_foreign.get(),
            },
            &ui.config.borrow().inject,
        )
    };
    if report.complete() {
        ui.grid.borrow_mut().clear_all();
        ui.area.queue_draw();
        sync_preedit(ui);
    }
    set_notice(ui, &report.status_line());
    ui.sending.set(false);
    if close_after && report.complete() {
        ui.closing.set(true);
        ui.window.close();
    } else if !ui.config.borrow().window.steal_focus {
        schedule_restore_focus(&ui.last_foreign, &ui.window);
    }
}

fn ibus_owns_text(ui: &PanelUi) -> bool {
    ui.ibus.as_ref().is_some_and(EngineHandle::owns_text)
}

fn commit_ibus(ui: &PanelUi, text: &str) -> SendReport {
    let Some(engine) = ui.ibus.as_ref() else {
        return SendReport::failed(ErrorCode::Ib03, "no hay motor IBus");
    };
    match engine.commit(text) {
        Ok(()) => SendReport {
            outcome: inject::SendOutcome::Complete {
                chars: text.chars().count(),
            },
            notices: vec!["commit IBus".into()],
            sink: Some("ibus"),
        },
        Err(err) => SendReport::failed(err.code, err.message),
    }
}

fn sync_preedit(ui: &PanelUi) {
    let Some(engine) = ui.ibus.as_ref() else {
        return;
    };
    if ui.train_mode.get() || ui.keyboard_mode.get() {
        engine.hide_preedit();
        return;
    }
    let text = inject::prepare_text(
        &ui.grid.borrow().text(),
        ui.config.borrow().inject.trailing_space,
    );
    engine.set_preedit(&text);
}

fn enter_train_mode(ui: &PanelUi) {
    cancel_recognize_timer(ui);
    ui.pending_cell.set(None);
    ui.keyboard_mode.set(false);
    ui.train_mode.set(true);
    apply_mode(ui);
}

fn leave_train_mode(ui: &PanelUi) {
    if ui.trainer.borrow().dirty && ui.config.borrow().train.autosave && !persist_profile(ui) {
        return;
    }
    ui.train_mode.set(false);
    rebuild_recognizer(ui);
    apply_mode(ui);
}

fn on_close_request(ui: &Rc<PanelUi>, window: &gtk::ApplicationWindow) -> glib::Propagation {
    if ui.closing.get() {
        persist_geometry(ui);
        return glib::Propagation::Proceed;
    }
    if !ui.trainer.borrow().dirty {
        if ui.train_mode.get() && ui.config.borrow().train.autosave {
            persist_profile(ui);
        }
        if !ui.train_mode.get() && ui.grid.borrow().has_pending_text() {
            ask_pending_text_on_close(ui, window);
            return glib::Propagation::Stop;
        }
        persist_geometry(ui);
        return glib::Propagation::Proceed;
    }

    let dialog = gtk::AlertDialog::builder()
        .message("E-ENT-05: hay muestras sin guardar")
        .detail("¿Guardar el entrenamiento antes de cerrar?")
        .buttons(["Guardar", "Descartar", "Cancelar"])
        .cancel_button(2)
        .default_button(0)
        .modal(true)
        .build();
    let ui_dialog = Rc::clone(ui);
    let parent = window.clone();
    let window = window.clone();
    dialog.choose(
        Some(&parent),
        None::<&gtk::gio::Cancellable>,
        move |result| match result {
            Ok(0) => {
                if persist_profile(&ui_dialog) {
                    ui_dialog.closing.set(true);
                    window.close();
                }
            }
            Ok(1) => {
                ui_dialog.closing.set(true);
                window.close();
            }
            _ => {}
        },
    );
    glib::Propagation::Stop
}

fn ask_pending_text_on_close(ui: &Rc<PanelUi>, window: &gtk::ApplicationWindow) {
    let dialog = gtk::AlertDialog::builder()
        .message("E-CIE-02: hay texto sin enviar")
        .detail("¿Enviar, descartar o seguir escribiendo?")
        .buttons(["Enviar", "Descartar", "Cancelar"])
        .cancel_button(2)
        .default_button(0)
        .modal(true)
        .build();
    let ui_dialog = Rc::clone(ui);
    let parent = window.clone();
    let window = window.clone();
    dialog.choose(
        Some(&parent),
        None::<&gtk::gio::Cancellable>,
        move |result| match result {
            Ok(0) => begin_send(&ui_dialog, true),
            Ok(1) => {
                ui_dialog.closing.set(true);
                window.close();
            }
            _ => {}
        },
    );
}

fn stylus_point(ui: &PanelUi, gesture: &gtk::GestureStylus, x: f64, y: f64) -> Point {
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
        "Fase 10 · {} {}×{} · {} · IA {} · {}",
        if ui.train_mode.get() {
            "entrenamiento"
        } else if ui.keyboard_mode.get() {
            "teclado"
        } else {
            "escritura"
        },
        ui.config.borrow().grid.cols,
        ui.config.borrow().grid.rows,
        text,
        if ui.ai.enabled() { "activa" } else { "apagada" },
        ibus_label(ui)
    ));
}

fn ibus_label(ui: &PanelUi) -> &'static str {
    if ibus_owns_text(ui) {
        "IBus"
    } else if ui.ibus.is_some() {
        "IBus en espera"
    } else {
        "panel autónomo"
    }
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
    place: bool,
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
                    place,
                },
            );
        }
    }
}

fn status_text(report: &BootReport, notice: &str) -> String {
    format!(
        "Fase 10 · panel {}×{} · {} · IA {} · {}",
        report.config.grid.cols,
        report.config.grid.rows,
        notice,
        if report.ai_on { "activa" } else { "apagada" },
        if report.ibus_engine {
            "IBus"
        } else {
            "panel autónomo"
        }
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
        let cell = grid.cell(index);
        if cell.is_some_and(|cell| cell.doubtful) {
            cr.set_source_rgb(0.98, 0.90, 0.62);
            cr.rectangle(x + 1.0, y + 1.0, size - 2.0, size - 2.0);
            let _ = cr.fill();
        } else if index == grid.cursor {
            cr.set_source_rgb(0.86, 0.91, 0.98);
            cr.rectangle(x + 1.0, y + 1.0, size - 2.0, size - 2.0);
            let _ = cr.fill();
        }
        cr.set_source_rgb(0.35, 0.38, 0.42);
        cr.set_line_width(1.0);
        cr.rectangle(x + 0.5, y + 0.5, size - 1.0, size - 1.0);
        let _ = cr.stroke();

        if let Some(cell) = cell {
            let _ = cr.save();
            cr.rectangle(x, y, size, size);
            cr.clip();
            for stroke in &cell.strokes {
                draw_stroke(cr, stroke, &ui.config.borrow());
            }
            if let Some(ch) = cell.recognized {
                draw_recognized(cr, ch, x, y, size, cell.doubtful);
            } else if cell.doubtful && cell.has_ink() {
                draw_recognized(cr, '?', x, y, size, true);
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
        draw_stroke(cr, stroke, &ui.config.borrow());
        let _ = cr.restore();
    }
}

fn draw_recognized(cr: &gtk::cairo::Context, ch: char, x: f64, y: f64, size: f64, doubtful: bool) {
    if doubtful {
        cr.set_source_rgba(0.45, 0.22, 0.05, 0.92);
    } else {
        cr.set_source_rgba(0.08, 0.28, 0.55, 0.92);
    }
    cr.select_font_face(
        "Sans",
        gtk::cairo::FontSlant::Normal,
        gtk::cairo::FontWeight::Bold,
    );
    cr.set_font_size(size * 0.52);
    let text = ch.to_string();
    if let Ok(extents) = cr.text_extents(&text) {
        let tx = x + (size - extents.width()) / 2.0 - extents.x_bearing();
        let ty = y + (size - extents.height()) / 2.0 - extents.y_bearing();
        cr.move_to(tx, ty);
        let _ = cr.show_text(&text);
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
