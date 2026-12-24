//! Instancia única y control por FIFO (`S`/`H`/`T`).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::config::Config;
use crate::error::{ErrorCode, Warning};
use crate::paths::{self, Paths};

const DEFAULT_FIFO: &str = "~/.local/share/screenwriter/fifo";
const LOCK_NAME: &str = "instance.lock";

/// Orden que el FIFO entrega al panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelCmd {
    Show,
    Hide,
    Toggle,
    Quit,
}

/// Resultado de reclamar el proceso dueño del panel.
pub enum Claim {
    Primary(PrimaryInstance),
    AlreadyRunning,
}

/// Dueño de la instancia: conserva el candado y el FIFO hasta salir.
pub struct PrimaryInstance {
    _lock: Option<File>,
    fifo: Option<PathBuf>,
    owns_fifo: bool,
    stop: Arc<AtomicBool>,
    listener: Option<JoinHandle<()>>,
    commands: Option<Receiver<PanelCmd>>,
    warnings: Vec<Warning>,
}

impl PrimaryInstance {
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    pub fn fifo_path(&self) -> Option<&Path> {
        self.fifo.as_deref()
    }

    /// Toma el receptor de órdenes. Solo se puede llamar una vez.
    pub fn take_commands(&mut self) -> Option<Receiver<PanelCmd>> {
        self.commands.take()
    }
}

impl Drop for PrimaryInstance {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(path) = &self.fifo {
            // Desbloquea un `read` pendiente abriendo el FIFO como escritor.
            let _ = OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(path);
        }
        if let Some(handle) = self.listener.take() {
            let _ = handle.join();
        }
        if self.owns_fifo
            && let Some(path) = &self.fifo
        {
            let _ = fs::remove_file(path);
        }
    }
}

/// Resuelve la ruta del FIFO. El defecto sigue `SCREENWRITER_HOME`.
pub fn resolve_fifo_path(config: &Config, paths: &Paths) -> PathBuf {
    if config.ipc.fifo_path == DEFAULT_FIFO {
        paths.fifo.clone()
    } else {
        paths::expand_user(&config.ipc.fifo_path)
    }
}

/// Interpreta bytes del FIFO. Acepta `S`/`H`/`T` sueltos o en líneas.
pub fn parse_commands(input: &str) -> (Vec<PanelCmd>, Vec<String>) {
    let mut commands = Vec::new();
    let mut unknown = Vec::new();
    for raw in input.split(|ch: char| ch.is_whitespace() || ch == '\0') {
        if raw.is_empty() {
            continue;
        }
        match raw {
            "S" | "s" => commands.push(PanelCmd::Show),
            "H" | "h" => commands.push(PanelCmd::Hide),
            "T" | "t" => commands.push(PanelCmd::Toggle),
            "Q" | "q" => commands.push(PanelCmd::Quit),
            other if other.len() == 1 => unknown.push(other.to_string()),
            other => {
                for ch in other.chars() {
                    match ch {
                        'S' | 's' => commands.push(PanelCmd::Show),
                        'H' | 'h' => commands.push(PanelCmd::Hide),
                        'T' | 't' => commands.push(PanelCmd::Toggle),
                        'Q' | 'q' => commands.push(PanelCmd::Quit),
                        _ => unknown.push(ch.to_string()),
                    }
                }
            }
        }
    }
    (commands, unknown)
}

/// Reclama la instancia única y, si corresponde, crea el FIFO.
pub fn claim(config: &Config, paths: &Paths) -> Claim {
    claim_with(config, paths, false)
}

/// El motor IBus toma el panel: si hay otra instancia, le pide que salga.
pub fn claim_for_ibus(config: &Config, paths: &Paths) -> Claim {
    claim_with(config, paths, true)
}

fn claim_with(config: &Config, paths: &Paths, ibus_takeover: bool) -> Claim {
    let mut warnings = Vec::new();
    let fifo = resolve_fifo_path(config, paths);
    let lock_path = paths.data_dir.join(LOCK_NAME);

    let lock = if config.app.single_instance {
        match try_lock(&lock_path) {
            Ok(file) => Some(file),
            Err(LockError::Busy) if ibus_takeover => {
                if config.ipc.enabled {
                    let _ = send_command(&fifo, b'Q');
                }
                match wait_for_lock(&lock_path) {
                    Ok(file) => Some(file),
                    Err(_) => return Claim::AlreadyRunning,
                }
            }
            Err(LockError::Busy) => {
                if config.ipc.enabled {
                    let _ = send_command(&fifo, b'S');
                }
                return Claim::AlreadyRunning;
            }
            Err(LockError::Io(err)) => {
                warnings.push(Warning::new(
                    ErrorCode::Ipc01,
                    format!("no se pudo crear el candado de instancia ({err}); se sigue igual"),
                ));
                None
            }
        }
    } else {
        None
    };

    let mut owns_fifo = false;
    let mut fifo_ready = None;
    let mut commands = None;
    let mut listener = None;
    let stop = Arc::new(AtomicBool::new(false));

    if config.ipc.enabled {
        match prepare_fifo(&fifo) {
            Ok(created) => {
                owns_fifo = created;
                match start_listener(fifo.clone(), Arc::clone(&stop)) {
                    Ok((rx, handle)) => {
                        fifo_ready = Some(fifo);
                        commands = Some(rx);
                        listener = Some(handle);
                    }
                    Err(err) => {
                        warnings.push(Warning::new(
                            ErrorCode::Ipc01,
                            format!("FIFO imposible ({err}); la UI sigue sola"),
                        ));
                    }
                }
            }
            Err(err) => {
                warnings.push(Warning::new(
                    ErrorCode::Ipc01,
                    format!("FIFO imposible ({err}); la UI sigue sola"),
                ));
            }
        }
    }

    Claim::Primary(PrimaryInstance {
        _lock: lock,
        fifo: fifo_ready,
        owns_fifo,
        stop,
        listener,
        commands,
        warnings,
    })
}

/// Escribe una orden en el FIFO. Reintenta si todavía no hay lector.
pub fn send_command(fifo: &Path, cmd: u8) -> io::Result<()> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "FIFO sin lector");
    for _ in 0..25 {
        match OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(fifo)
        {
            Ok(mut file) => {
                file.write_all(&[cmd, b'\n'])?;
                return Ok(());
            }
            Err(err)
                if err.kind() == io::ErrorKind::NotFound
                    || err.raw_os_error() == Some(libc::ENXIO) =>
            {
                last = err;
                thread::sleep(Duration::from_millis(40));
            }
            Err(err) => return Err(err),
        }
    }
    Err(last)
}

enum LockError {
    Busy,
    Io(io::Error),
}

fn wait_for_lock(path: &Path) -> Result<File, LockError> {
    let mut last = LockError::Busy;
    for _ in 0..40 {
        match try_lock(path) {
            Ok(file) => return Ok(file),
            Err(err) => {
                last = err;
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
    Err(last)
}

fn try_lock(path: &Path) -> Result<File, LockError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(LockError::Io)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .map_err(LockError::Io)?;
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc == 0 {
        Ok(file)
    } else {
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) || err.raw_os_error() == Some(libc::EAGAIN)
        {
            Err(LockError::Busy)
        } else {
            Err(LockError::Io(err))
        }
    }
}

fn prepare_fifo(path: &Path) -> io::Result<bool> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::metadata(path) {
        Ok(meta) if meta.file_type().is_fifo() => Ok(true),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} existe y no es un FIFO", path.display()),
        )),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            mkfifo(path)?;
            Ok(true)
        }
        Err(err) => Err(err),
    }
}

fn mkfifo(path: &Path) -> io::Result<()> {
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?;
    let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn start_listener(
    path: PathBuf,
    stop: Arc<AtomicBool>,
) -> io::Result<(Receiver<PanelCmd>, JoinHandle<()>)> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(&path)?;
    let (tx, rx) = mpsc::channel();
    let handle = thread::Builder::new()
        .name("screenwriter-fifo".into())
        .spawn(move || listen_loop(file, tx, stop))?;
    Ok((rx, handle))
}

fn listen_loop(mut file: File, tx: Sender<PanelCmd>, stop: Arc<AtomicBool>) {
    let mut buf = [0u8; 256];
    let mut pending = String::new();
    while !stop.load(Ordering::SeqCst) {
        match file.read(&mut buf) {
            Ok(0) => thread::sleep(Duration::from_millis(40)),
            Ok(n) => {
                pending.push_str(&String::from_utf8_lossy(&buf[..n]));
                let (commands, unknown) = parse_commands(&pending);
                pending.clear();
                for bad in unknown {
                    eprintln!("{}: comando FIFO raro ({bad})", ErrorCode::Ipc02);
                }
                for cmd in commands {
                    if tx.send(cmd).is_err() {
                        return;
                    }
                }
            }
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(40));
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(err) => {
                eprintln!("{}: lectura del FIFO ({err})", ErrorCode::Ipc01);
                thread::sleep(Duration::from_millis(120));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::paths::Paths;

    fn temp_paths(root: &Path) -> Paths {
        Paths::from_home(root)
    }

    #[test]
    fn parsea_s_h_t_y_marca_lo_raro() {
        let (cmds, unknown) = parse_commands("S\nH T\nZ\n");
        assert_eq!(cmds, vec![PanelCmd::Show, PanelCmd::Hide, PanelCmd::Toggle]);
        assert_eq!(unknown, vec!["Z".to_string()]);
        let (quit, _) = parse_commands("Q");
        assert_eq!(quit, vec![PanelCmd::Quit]);
    }

    #[test]
    fn fifo_por_defecto_cae_en_screenwriter_home() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = temp_paths(tmp.path());
        let resolved = resolve_fifo_path(&Config::default(), &paths);
        assert_eq!(resolved, tmp.path().join("data/fifo"));
    }

    #[test]
    fn segunda_instancia_ve_el_candado() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = temp_paths(tmp.path());
        fs::create_dir_all(&paths.data_dir).unwrap();
        let config = Config::default();
        let first = match claim(&config, &paths) {
            Claim::Primary(instance) => instance,
            Claim::AlreadyRunning => panic!("la primera debía ser primaria"),
        };
        assert!(first.fifo_path().unwrap().exists());
        match claim(&config, &paths) {
            Claim::AlreadyRunning => {}
            Claim::Primary(_) => panic!("la segunda no debía abrir otro panel"),
        }
        drop(first);
        assert!(!paths.fifo.exists());
    }

    #[test]
    fn fifo_recibe_show_desde_otro_hilo() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = temp_paths(tmp.path());
        fs::create_dir_all(&paths.data_dir).unwrap();
        let mut first = match claim(&Config::default(), &paths) {
            Claim::Primary(instance) => instance,
            Claim::AlreadyRunning => panic!("primaria"),
        };
        let rx = first.take_commands().expect("receptor");
        let fifo = first.fifo_path().unwrap().to_path_buf();
        send_command(&fifo, b'S').unwrap();
        let cmd = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(cmd, PanelCmd::Show);
    }
}
