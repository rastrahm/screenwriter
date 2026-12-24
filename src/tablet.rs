//! Lectura evdev de la tableta cuando X11 no entrega el lápiz a GTK.

use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::ink::Point;

const EV_SYN: u16 = 0x00;
const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;
const SYN_REPORT: u16 = 0;
const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_PRESSURE: u16 = 0x18;
const ABS_TILT_X: u16 = 0x1a;
const ABS_TILT_Y: u16 = 0x1b;
const BTN_TOOL_PEN: u16 = 0x140;
const BTN_TOOL_RUBBER: u16 = 0x141;
const BTN_TOUCH: u16 = 0x14a;
const PRESSURE_CONTACT: f32 = 0.02;

/// Muestra ya normalizada, lista para mapear al monitor.
#[derive(Debug, Clone, Copy)]
pub struct TabletSample {
    pub nx: f32,
    pub ny: f32,
    pub pressure: f32,
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub t_ms: u32,
    pub hovering: bool,
    pub contact: bool,
    pub proximity: bool,
}

/// Tableta encontrada en `/dev/input`.
#[derive(Debug, Clone)]
pub struct TabletDevice {
    pub path: PathBuf,
    pub name: String,
}

/// Busca la tableta de lápiz, no el ratón ni el teclado emulado.
pub fn find_pen_tablet() -> Option<TabletDevice> {
    let mut found = Vec::new();
    let entries = fs::read_dir("/dev/input").ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("event") {
            continue;
        }
        if let Some(device) = inspect_device(&path) {
            found.push(device);
        }
    }
    found
        .into_iter()
        .max_by_key(|device| score_device(&device.name))
}

fn inspect_device(path: &Path) -> Option<TabletDevice> {
    let file = OpenOptions::new().read(true).open(path).ok()?;
    let name = device_name(path)?;
    let lower = name.to_ascii_lowercase();
    if is_emulated_tablet_node(&lower) {
        return None;
    }
    if !has_abs_axis(file.as_raw_fd(), ABS_PRESSURE) {
        return None;
    }
    Some(TabletDevice {
        path: path.to_path_buf(),
        name,
    })
}

fn is_emulated_tablet_node(lower_name: &str) -> bool {
    lower_name.contains("keyboard") || lower_name.contains(" mouse")
}

fn score_device(name: &str) -> u8 {
    let lower = name.to_ascii_lowercase();
    if lower.contains("pentablet") || lower.contains("pen") {
        3
    } else if lower.contains("tablet") {
        2
    } else {
        1
    }
}

fn device_name(path: &Path) -> Option<String> {
    let event = path.file_name()?.to_str()?;
    let sys = format!("/sys/class/input/{event}/device/name");
    fs::read_to_string(sys).ok().map(|s| s.trim().to_string())
}

/// Arranca el hilo de lectura. Cada `SYN_REPORT` invoca `on_sample` en ese hilo.
pub fn spawn_reader<F>(
    device: TabletDevice,
    stop: Arc<AtomicBool>,
    mut on_sample: F,
) -> JoinHandle<()>
where
    F: FnMut(TabletSample) + Send + 'static,
{
    thread::spawn(move || {
        if let Err(err) = read_loop(&device.path, &stop, &mut on_sample) {
            eprintln!("aviso: E-TIN-01: tableta no usable ({err})");
        }
    })
}

fn read_loop<F>(path: &Path, stop: &AtomicBool, on_sample: &mut F) -> std::io::Result<()>
where
    F: FnMut(TabletSample),
{
    let mut file = OpenOptions::new().read(true).open(path)?;
    set_nonblocking(&file)?;
    let abs_x_info = abs_info(file.as_raw_fd(), ABS_X);
    let abs_y_info = abs_info(file.as_raw_fd(), ABS_Y);
    let abs_x = abs_x_info.unwrap_or(libc::input_absinfo {
        value: 0,
        minimum: 0,
        maximum: 32767,
        fuzz: 0,
        flat: 0,
        resolution: 0,
    });
    let abs_y = abs_y_info.unwrap_or(libc::input_absinfo {
        value: 0,
        minimum: 0,
        maximum: 32767,
        fuzz: 0,
        flat: 0,
        resolution: 0,
    });
    let abs_p = abs_info(file.as_raw_fd(), ABS_PRESSURE).unwrap_or(libc::input_absinfo {
        value: 0,
        minimum: 0,
        maximum: 8191,
        fuzz: 0,
        flat: 0,
        resolution: 0,
    });

    let started = Instant::now();
    let mut raw_x = abs_x.value;
    let mut raw_y = abs_y.value;
    let mut raw_p = 0;
    let mut raw_tx = 0;
    let mut raw_ty = 0;
    let mut tool_pen = false;
    let mut touching = false;
    let mut seen_x = abs_x_info.is_some();
    let mut seen_y = abs_y_info.is_some();

    while !stop.load(Ordering::Relaxed) {
        match read_event(&mut file) {
            Ok(Some(event)) => match event.type_ {
                EV_ABS => match event.code {
                    ABS_X => {
                        raw_x = event.value;
                        seen_x = true;
                    }
                    ABS_Y => {
                        raw_y = event.value;
                        seen_y = true;
                    }
                    ABS_PRESSURE => raw_p = event.value,
                    ABS_TILT_X => raw_tx = event.value,
                    ABS_TILT_Y => raw_ty = event.value,
                    _ => {}
                },
                EV_KEY => match event.code {
                    BTN_TOOL_PEN | BTN_TOOL_RUBBER => tool_pen = event.value != 0,
                    BTN_TOUCH => touching = event.value != 0,
                    _ => {}
                },
                EV_SYN if event.code == SYN_REPORT => {
                    if !seen_x || !seen_y {
                        continue;
                    }
                    let pressure = normalize(raw_p, abs_p.minimum, abs_p.maximum);
                    let contact = touching || pressure >= PRESSURE_CONTACT;
                    on_sample(TabletSample {
                        nx: normalize(raw_x, abs_x.minimum, abs_x.maximum),
                        ny: normalize(raw_y, abs_y.minimum, abs_y.maximum),
                        pressure,
                        tilt_x: raw_tx as f32,
                        tilt_y: raw_ty as f32,
                        t_ms: started.elapsed().as_millis() as u32,
                        hovering: tool_pen && !contact,
                        contact,
                        proximity: tool_pen || contact,
                    });
                }
                _ => {}
            },
            Ok(None) => thread::sleep(Duration::from_millis(4)),
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

/// Pasa un punto normalizado de tableta a píxeles del monitor.
pub fn map_to_monitor(nx: f32, ny: f32, monitor: (i32, i32, i32, i32)) -> (f64, f64) {
    let (mx, my, mw, mh) = monitor;
    (
        f64::from(mx) + f64::from(nx) * f64::from(mw.max(1)),
        f64::from(my) + f64::from(ny) * f64::from(mh.max(1)),
    )
}

/// Pasa un punto normalizado al escritorio virtual completo.
/// En X11 la matriz identidad de la tableta cubre todos los monitores.
pub fn map_to_desktop(nx: f32, ny: f32, desktop: (i32, i32)) -> (f64, f64) {
    map_to_monitor(nx, ny, (0, 0, desktop.0, desktop.1))
}

/// Convierte un punto de pantalla a coordenadas del área de dibujo.
pub fn screen_to_widget(screen: (f64, f64), origin: (i32, i32)) -> (f64, f64) {
    (
        screen.0 - f64::from(origin.0),
        screen.1 - f64::from(origin.1),
    )
}

pub fn sample_point(sample: TabletSample, widget: (f64, f64)) -> Point {
    Point {
        x: widget.0 as f32,
        y: widget.1 as f32,
        pressure: sample.pressure,
        tilt_x: sample.tilt_x,
        tilt_y: sample.tilt_y,
        t_ms: sample.t_ms,
    }
}

fn normalize(value: i32, min: i32, max: i32) -> f32 {
    let span = (max - min).max(1) as f32;
    ((value - min) as f32 / span).clamp(0.0, 1.0)
}

fn read_event(file: &mut File) -> std::io::Result<Option<libc::input_event>> {
    let mut event = unsafe { std::mem::zeroed::<libc::input_event>() };
    let buf = unsafe {
        std::slice::from_raw_parts_mut(
            (&mut event as *mut libc::input_event).cast::<u8>(),
            std::mem::size_of::<libc::input_event>(),
        )
    };
    match file.read_exact(buf) {
        Ok(()) => Ok(Some(event)),
        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => Ok(None),
        Err(err) => Err(err),
    }
}

fn set_nonblocking(file: &File) -> std::io::Result<()> {
    let fd = file.as_raw_fd();
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let rc = unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) };
    if rc < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

fn has_abs_axis(fd: i32, axis: u16) -> bool {
    abs_info(fd, axis).is_some_and(|info| info.maximum > info.minimum)
}

fn abs_info(fd: i32, axis: u16) -> Option<libc::input_absinfo> {
    let mut info = libc::input_absinfo {
        value: 0,
        minimum: 0,
        maximum: 0,
        fuzz: 0,
        flat: 0,
        resolution: 0,
    };
    let req = eviocgabs(axis);
    let rc = unsafe { libc::ioctl(fd, req, &mut info) };
    if rc < 0 { None } else { Some(info) }
}

const fn eviocgabs(axis: u16) -> libc::Ioctl {
    // EVIOCGABS(abs) = _IOR('E', 0x40 + abs, struct input_absinfo)
    const IOC_READ: u32 = 2;
    let size = std::mem::size_of::<libc::input_absinfo>() as u32;
    let nr = 0x40 + axis as u32;
    ((IOC_READ << 30) | (size << 16) | ((b'E' as u32) << 8) | nr) as libc::Ioctl
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapea_esquinas_del_monitor() {
        let monitor = (1920, 0, 1920, 1080);
        assert_eq!(map_to_monitor(0.0, 0.0, monitor), (1920.0, 0.0));
        assert_eq!(map_to_monitor(1.0, 1.0, monitor), (3840.0, 1080.0));
    }

    #[test]
    fn mapear_al_monitor_desplaza_el_trazo_en_escritorio_triple() {
        // Cursor real sobre la 1.ª celda: panel en x=2560, celda ~2594.
        let desktop_nx = 2594.0 / 5760.0;
        let mapped = map_to_monitor(desktop_nx, 0.9, (1920, 0, 1920, 1080));
        let window_x = mapped.0 - 2560.0;
        let cell = ((window_x - 10.0) / 48.0).floor() as i32;
        assert_eq!(cell, 4, "cae en la 5.ª celda si se usa un solo monitor");
        let desktop = map_to_desktop(desktop_nx, 0.9, (5760, 1080));
        let window_x = desktop.0 - 2560.0;
        let cell = ((window_x - 10.0) / 48.0).floor() as i32;
        assert_eq!(cell, 0);
    }

    #[test]
    fn encuentra_la_tableta_de_este_pc_si_esta_conectada() {
        if let Some(device) = find_pen_tablet() {
            assert!(device.path.starts_with("/dev/input/"));
            let lower = device.name.to_ascii_lowercase();
            assert!(!lower.contains("keyboard"));
            assert!(!lower.contains(" mouse"));
        }
    }

    #[test]
    fn descarta_nodos_mouse_y_teclado_de_la_tableta() {
        assert!(is_emulated_tablet_node("ugtablet 4 inch pentablet mouse"));
        assert!(is_emulated_tablet_node(
            "ugtablet 4 inch pentablet keyboard"
        ));
        assert!(!is_emulated_tablet_node("ugtablet 4 inch pentablet"));
    }
}
