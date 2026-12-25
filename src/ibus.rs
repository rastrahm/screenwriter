//! Motor IBus: registro, preedit, commit y respaldo al panel autónomo.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, Structure, StructureBuilder, Value};

use crate::error::ErrorCode;

const COMPONENT_NAME: &str = "org.freedesktop.IBus.ScreenWriter";
const FACTORY_PATH: &str = "/org/freedesktop/IBus/Factory";
const IBUS_SERVICE: &str = "org.freedesktop.IBus";
const IBUS_PATH: &str = "/org/freedesktop/IBus";
const PREEDIT_CLEAR: u32 = 0;

/// Estado del demonio y del motor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub daemon: bool,
    pub address: Option<String>,
    pub engine_listed: bool,
}

/// Puente entre el panel GTK y el motor IBus.
#[derive(Clone)]
pub struct EngineHandle {
    inner: Arc<EngineInner>,
}

struct EngineInner {
    enabled: AtomicBool,
    focused: AtomicBool,
    registered: AtomicBool,
    engine_path: Mutex<Option<OwnedObjectPath>>,
    conn: Mutex<Option<zbus::blocking::Connection>>,
    stop: AtomicBool,
    thread: Mutex<Option<JoinHandle<()>>>,
    serial: AtomicU64,
}

/// Fallo al confirmar por IBus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitError {
    pub code: ErrorCode,
    pub message: String,
}

impl EngineHandle {
    fn new() -> Self {
        Self {
            inner: Arc::new(EngineInner {
                enabled: AtomicBool::new(false),
                focused: AtomicBool::new(false),
                registered: AtomicBool::new(false),
                engine_path: Mutex::new(None),
                conn: Mutex::new(None),
                stop: AtomicBool::new(false),
                thread: Mutex::new(None),
                serial: AtomicU64::new(1),
            }),
        }
    }

    /// El motor es dueño del texto: no hay que inyectar por X11.
    pub fn owns_text(&self) -> bool {
        self.inner.enabled.load(Ordering::SeqCst) && self.inner.focused.load(Ordering::SeqCst)
    }

    pub fn set_preedit(&self, text: &str) {
        if !self.owns_text() {
            return;
        }
        let visible = !text.is_empty();
        let cursor = text.chars().count() as u32;
        let _ = self.emit_preedit(text, cursor, visible);
    }

    pub fn hide_preedit(&self) {
        let _ = self.emit_preedit("", 0, false);
    }

    /// Reenvía una tecla al cliente (Retroceso, Enter).
    pub fn forward_key(&self, keyval: u32) -> Result<(), CommitError> {
        if !self.owns_text() {
            return Err(CommitError {
                code: ErrorCode::Ib03,
                message: "el motor IBus no tiene el foco".into(),
            });
        }
        self.emit_forward_key(keyval, 0)
            .and_then(|()| self.emit_forward_key(keyval, 1 << 30))
            .map_err(|err| CommitError {
                code: ErrorCode::Ib03,
                message: err,
            })
    }

    /// Confirma el texto en el cliente IBus.
    pub fn commit(&self, text: &str) -> Result<(), CommitError> {
        if text.is_empty() {
            return Err(CommitError {
                code: ErrorCode::Env09,
                message: "no hay texto para enviar".into(),
            });
        }
        if !self.owns_text() {
            return Err(CommitError {
                code: ErrorCode::Ib03,
                message: "el motor IBus no tiene el foco".into(),
            });
        }
        self.hide_preedit();
        self.emit_commit(text).map_err(|err| CommitError {
            code: ErrorCode::Ib03,
            message: err,
        })?;
        Ok(())
    }

    fn emit_commit(&self, text: &str) -> Result<(), String> {
        let conn = self.connection()?;
        let path = self.engine_path()?;
        let value = ibus_text(text);
        conn.emit_signal(
            None::<&str>,
            path.as_str(),
            "org.freedesktop.IBus.Engine",
            "CommitText",
            &(value,),
        )
        .map_err(|err| err.to_string())
    }

    fn emit_forward_key(&self, keyval: u32, state: u32) -> Result<(), String> {
        let conn = self.connection()?;
        let path = self.engine_path()?;
        conn.emit_signal(
            None::<&str>,
            path.as_str(),
            "org.freedesktop.IBus.Engine",
            "ForwardKeyEvent",
            &(keyval, 0u32, state),
        )
        .map_err(|err| err.to_string())
    }

    fn emit_preedit(&self, text: &str, cursor: u32, visible: bool) -> Result<(), String> {
        let conn = self.connection()?;
        let path = match self.engine_path() {
            Ok(path) => path,
            Err(_) => return Ok(()),
        };
        let value = ibus_text(text);
        conn.emit_signal(
            None::<&str>,
            path.as_str(),
            "org.freedesktop.IBus.Engine",
            "UpdatePreeditText",
            &(value, cursor, visible, PREEDIT_CLEAR),
        )
        .map_err(|err| err.to_string())
    }

    fn connection(&self) -> Result<zbus::blocking::Connection, String> {
        self.inner
            .conn
            .lock()
            .map_err(|_| "candado IBus envenenado".to_string())?
            .clone()
            .ok_or_else(|| "IBus no está conectado".to_string())
    }

    /// Detiene el hilo del motor.
    pub fn shutdown(&self) {
        self.inner.stop.store(true, Ordering::SeqCst);
        if let Ok(mut slot) = self.inner.thread.lock()
            && let Some(handle) = slot.take()
        {
            let _ = handle.join();
        }
    }

    fn engine_path(&self) -> Result<OwnedObjectPath, String> {
        self.inner
            .engine_path
            .lock()
            .map_err(|_| "candado IBus envenenado".to_string())?
            .clone()
            .ok_or_else(|| "el motor IBus todavía no fue creado".to_string())
    }
}

impl Drop for EngineInner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// Arranca el motor y lo deja escuchando en el bus de IBus.
pub fn start_engine(engine_name: &str) -> Result<EngineHandle, String> {
    let address = address().ok_or_else(|| "IBus no está en ejecución".to_string())?;
    let handle = EngineHandle::new();
    let thread_handle = handle.clone();
    let name = engine_name.to_string();
    let join = thread::Builder::new()
        .name("screenwriter-ibus".into())
        .spawn(move || {
            if let Err(err) = serve_engine(&thread_handle, &address, &name) {
                eprintln!("E-IB-01: {err}");
            }
        })
        .map_err(|err| err.to_string())?;
    *handle
        .inner
        .thread
        .lock()
        .map_err(|_| "candado IBus envenenado".to_string())? = Some(join);

    for _ in 0..80 {
        if handle.inner.registered.load(Ordering::SeqCst) {
            return Ok(handle);
        }
        thread::sleep(Duration::from_millis(25));
    }
    handle.shutdown();
    Err("el motor IBus no llegó a registrarse".into())
}

fn serve_engine(handle: &EngineHandle, address: &str, engine_name: &str) -> Result<(), String> {
    let factory = Factory {
        handle: handle.clone(),
        engine_name: engine_name.to_string(),
    };
    let conn = zbus::blocking::connection::Builder::address(address)
        .map_err(|err| err.to_string())?
        .name(COMPONENT_NAME)
        .map_err(|err| err.to_string())?
        .serve_at(FACTORY_PATH, factory)
        .map_err(|err| err.to_string())?
        .build()
        .map_err(|err| err.to_string())?;

    *handle
        .inner
        .conn
        .lock()
        .map_err(|_| "candado IBus envenenado".to_string())? = Some(conn.clone());

    let exec = current_exe()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "screenwriter".into());
    register_component(&conn, &exec, engine_name)?;
    handle.inner.registered.store(true, Ordering::SeqCst);

    while !handle.inner.stop.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(80));
    }
    Ok(())
}

fn register_component(
    conn: &zbus::blocking::Connection,
    exec: &str,
    engine_name: &str,
) -> Result<(), String> {
    let component = ibus_component(exec, engine_name);
    conn.call_method(
        Some(IBUS_SERVICE),
        IBUS_PATH,
        Some(IBUS_SERVICE),
        "RegisterComponent",
        &(component,),
    )
    .map_err(|err| format!("no se pudo registrar el componente ({err})"))?;
    Ok(())
}

struct Factory {
    handle: EngineHandle,
    engine_name: String,
}

#[interface(name = "org.freedesktop.IBus.Factory")]
impl Factory {
    fn create_engine(&mut self, name: String) -> zbus::fdo::Result<OwnedObjectPath> {
        if name != self.engine_name {
            return Err(zbus::fdo::Error::Failed(format!(
                "motor desconocido: {name}"
            )));
        }
        let serial = self.handle.inner.serial.fetch_add(1, Ordering::SeqCst);
        let path = format!("/org/freedesktop/IBus/Engine/ScreenWriter/{serial}");
        let engine = EngineIface {
            handle: self.handle.clone(),
        };
        let conn = self.wait_connection().map_err(zbus::fdo::Error::Failed)?;
        conn.object_server()
            .at(path.as_str(), engine)
            .map_err(|err| zbus::fdo::Error::Failed(err.to_string()))?;
        let owned = OwnedObjectPath::try_from(path)
            .map_err(|err| zbus::fdo::Error::Failed(err.to_string()))?;
        if let Ok(mut slot) = self.handle.inner.engine_path.lock() {
            *slot = Some(owned.clone());
        }
        self.handle.inner.enabled.store(true, Ordering::SeqCst);
        Ok(owned)
    }
}

impl Factory {
    fn wait_connection(&self) -> Result<zbus::blocking::Connection, String> {
        for _ in 0..50 {
            if let Ok(conn) = self.handle.connection() {
                return Ok(conn);
            }
            thread::sleep(Duration::from_millis(20));
        }
        self.handle.connection()
    }
}

struct EngineIface {
    handle: EngineHandle,
}

#[interface(name = "org.freedesktop.IBus.Engine")]
impl EngineIface {
    fn process_key_event(&self, _keyval: u32, _keycode: u32, _state: u32) -> bool {
        false
    }

    fn set_cursor_location(&self, _x: i32, _y: i32, _w: i32, _h: i32) {}

    fn process_hand_writing_event(&self, _coordinates: Vec<f64>) {}

    fn cancel_hand_writing(&self, _n_strokes: u32) {}

    fn set_capabilities(&self, _caps: u32) {}

    fn property_activate(&self, _name: &str, _state: u32) {}

    fn property_show(&self, _name: &str) {}

    fn property_hide(&self, _name: &str) {}

    fn candidate_clicked(&self, _index: u32, _button: u32, _state: u32) {}

    fn focus_in(&self) {
        self.handle.inner.focused.store(true, Ordering::SeqCst);
        self.handle.inner.enabled.store(true, Ordering::SeqCst);
    }

    fn focus_in_id(&self, _object_path: &str, _client: &str) {
        self.focus_in();
    }

    fn focus_out(&self) {
        self.handle.inner.focused.store(false, Ordering::SeqCst);
        self.handle.hide_preedit();
    }

    fn focus_out_id(&self, _object_path: &str) {
        self.focus_out();
    }

    fn reset(&self) {
        self.handle.hide_preedit();
    }

    fn enable(&self) {
        self.handle.inner.enabled.store(true, Ordering::SeqCst);
    }

    fn disable(&self) {
        self.handle.inner.enabled.store(false, Ordering::SeqCst);
        self.handle.inner.focused.store(false, Ordering::SeqCst);
        self.handle.hide_preedit();
    }

    fn page_up(&self) {}
    fn page_down(&self) {}
    fn cursor_up(&self) {}
    fn cursor_down(&self) {}

    fn set_surrounding_text(&self, _text: Value<'_>, _cursor: u32, _anchor: u32) {}

    fn panel_extension_received(&self, _event: Value<'_>) {}

    fn panel_extension_register_keys(&self, _data: Value<'_>) {}

    #[zbus(property)]
    fn content_type(&self) -> (u32, u32) {
        (0, 0)
    }

    #[zbus(property)]
    fn set_content_type(&self, _value: (u32, u32)) {}

    #[zbus(property)]
    fn focus_id(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn active_surrounding_text(&self) -> bool {
        false
    }

    #[zbus(signal)]
    async fn commit_text(emitter: &SignalEmitter<'_>, text: Value<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn forward_key_event(
        emitter: &SignalEmitter<'_>,
        keyval: u32,
        keycode: u32,
        state: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn update_preedit_text(
        emitter: &SignalEmitter<'_>,
        text: Value<'_>,
        cursor_pos: u32,
        visible: bool,
        mode: u32,
    ) -> zbus::Result<()>;
}

/// Dirección D-Bus de ibus-daemon, si está vivo.
pub fn address() -> Option<String> {
    if let Ok(value) = env::var("IBUS_ADDRESS")
        && !value.is_empty()
    {
        return Some(value);
    }
    let path = socket_path()?;
    parse_address_file(&fs::read_to_string(path).ok()?)
}

fn socket_path() -> Option<PathBuf> {
    if let Ok(path) = env::var("IBUS_ADDRESS_FILE")
        && !path.is_empty()
    {
        return Some(PathBuf::from(path));
    }
    let display = env::var("DISPLAY").ok().filter(|v| !v.is_empty());
    let wayland = env::var("WAYLAND_DISPLAY").ok().filter(|v| !v.is_empty());
    let machine = machine_id();
    let file = if let Some(wayland) = wayland.filter(|_| display.is_none()) {
        format!("{machine}-unix-{wayland}")
    } else {
        let display = display.unwrap_or_else(|| ":0".into());
        let (host, rest) = display.split_once(':').unwrap_or(("unix", "0"));
        let host = if host.is_empty() { "unix" } else { host };
        let number = rest.split('.').next().unwrap_or("0");
        format!("{machine}-{host}-{number}")
    };
    Some(config_home()?.join("ibus").join("bus").join(file))
}

fn parse_address_file(contents: &str) -> Option<String> {
    let mut address = None;
    let mut pid = None;
    for line in contents.lines() {
        if let Some(value) = line.strip_prefix("IBUS_ADDRESS=") {
            address = Some(value.trim().to_string());
        }
        if let Some(value) = line.strip_prefix("IBUS_DAEMON_PID=") {
            pid = value.trim().parse::<i32>().ok();
        }
    }
    let address = address.filter(|value| !value.is_empty())?;
    if let Some(pid) = pid
        && !pid_alive(pid)
    {
        return None;
    }
    Some(address)
}

fn pid_alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

fn machine_id() -> String {
    fs::read_to_string("/var/lib/dbus/machine-id")
        .or_else(|_| fs::read_to_string("/etc/machine-id"))
        .map(|text| text.trim().to_string())
        .unwrap_or_else(|_| "machine-id".into())
}

fn config_home() -> Option<PathBuf> {
    if let Ok(value) = env::var("XDG_CONFIG_HOME")
        && !value.is_empty()
    {
        return Some(PathBuf::from(value));
    }
    env::var_os("HOME").map(|home| PathBuf::from(home).join(".config"))
}

fn data_home() -> Option<PathBuf> {
    if let Ok(root) = env::var("SCREENWRITER_HOME") {
        return Some(PathBuf::from(root).join("data"));
    }
    if let Ok(value) = env::var("XDG_DATA_HOME")
        && !value.is_empty()
    {
        return Some(PathBuf::from(value));
    }
    env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("share"))
}

/// Directorio de componentes de usuario que lee IBus.
pub fn component_dir() -> Option<PathBuf> {
    data_home().map(|root| root.join("ibus").join("component"))
}

/// Escribe el XML del motor. Devuelve la ruta del archivo.
pub fn install_component(exec: &Path, engine_name: &str) -> io::Result<PathBuf> {
    let dir = component_dir().ok_or_else(|| io::Error::other("no hay directorio de datos"))?;
    install_component_in(&dir, exec, engine_name)
}

/// Escribe el XML en un directorio concreto (pruebas).
pub fn install_component_in(dir: &Path, exec: &Path, engine_name: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = dir.join("screenwriter.xml");
    fs::write(&path, component_xml(exec, engine_name))?;
    Ok(path)
}

pub fn component_xml(exec: &Path, engine_name: &str) -> String {
    format!(
        "\
<?xml version=\"1.0\" encoding=\"utf-8\"?>
<component>
  <name>{COMPONENT_NAME}</name>
  <description>ScreenWriter</description>
  <exec>{} --ibus</exec>
  <version>{}</version>
  <author>ScreenWriter</author>
  <license>GPL-2.0-or-later</license>
  <homepage></homepage>
  <textdomain>screenwriter</textdomain>
  <engines>
    <engine>
      <name>{engine_name}</name>
      <language>es</language>
      <license>GPL-2.0-or-later</license>
      <author>ScreenWriter</author>
      <icon></icon>
      <layout>default</layout>
      <longname>ScreenWriter</longname>
      <description>Panel de escritura a mano</description>
      <rank>50</rank>
      <symbol>SW</symbol>
    </engine>
  </engines>
</component>
",
        exec.display(),
        env!("CARGO_PKG_VERSION")
    )
}

/// Consulta demonio y, si se puede, si el motor ya figura en IBus.
pub fn probe(engine_name: &str) -> Probe {
    let address = address();
    let daemon = address.is_some();
    let engine_listed = component_installed()
        || address
            .as_deref()
            .map(|addr| {
                engine_is_listed(addr, engine_name).unwrap_or(false) || component_running(addr)
            })
            .unwrap_or(false);
    Probe {
        daemon,
        address,
        engine_listed,
    }
}

fn component_installed() -> bool {
    let user = component_dir()
        .map(|dir| dir.join("screenwriter.xml").is_file())
        .unwrap_or(false);
    user || Path::new("/usr/share/ibus/component/screenwriter.xml").is_file()
}

fn component_running(address: &str) -> bool {
    let Ok(conn) = zbus::blocking::connection::Builder::address(address).and_then(|b| b.build())
    else {
        return false;
    };
    conn.call_method(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        Some("org.freedesktop.DBus"),
        "NameHasOwner",
        &(COMPONENT_NAME,),
    )
    .ok()
    .and_then(|reply| reply.body().deserialize::<bool>().ok())
    .unwrap_or(false)
}

fn engine_is_listed(address: &str, engine_name: &str) -> zbus::Result<bool> {
    let conn = zbus::blocking::connection::Builder::address(address)?.build()?;
    let reply = conn.call_method(
        Some(IBUS_SERVICE),
        IBUS_PATH,
        Some(IBUS_SERVICE),
        "GetEnginesByNames",
        &(vec![engine_name.to_string()],),
    )?;
    let body = reply.body();
    let engines: Vec<Value> = body.deserialize().unwrap_or_default();
    Ok(!engines.is_empty())
}

/// Variante IBusEngineDesc.
pub fn ibus_engine_desc(engine_name: &str) -> Value<'static> {
    let body = StructureBuilder::new()
        .append_field("IBusEngineDesc".into())
        .append_field(HashMap::<String, Value<'static>>::new().into())
        .append_field(engine_name.to_string().into())
        .append_field("ScreenWriter".into())
        .append_field("Panel de escritura a mano".into())
        .append_field("es".into())
        .append_field("GPL-2.0-or-later".into())
        .append_field("ScreenWriter".into())
        .append_field("".into())
        .append_field("default".into())
        .append_field(50u32.into())
        .append_field("".into())
        .append_field("SW".into())
        .append_field("".into())
        .append_field("".into())
        .append_field("".into())
        .append_field(env!("CARGO_PKG_VERSION").into())
        .append_field("screenwriter".into())
        .append_field("".into())
        .build()
        .expect("IBusEngineDesc");
    Value::from(body)
}

/// Variante IBusComponent para RegisterComponent.
pub fn ibus_component(exec: &str, engine_name: &str) -> Value<'static> {
    let engines = vec![ibus_engine_desc(engine_name)];
    let observed: Vec<Value<'static>> = Vec::new();
    let body = Structure::from((
        "IBusComponent",
        HashMap::<String, Value<'static>>::new(),
        COMPONENT_NAME.to_string(),
        "ScreenWriter".to_string(),
        env!("CARGO_PKG_VERSION").to_string(),
        "GPL-2.0-or-later".to_string(),
        "ScreenWriter".to_string(),
        String::new(),
        format!("{exec} --ibus"),
        "screenwriter".to_string(),
        observed,
        engines,
    ));
    Value::from(body)
}

/// Variante IBusText lista para CommitText / UpdatePreeditText.
pub fn ibus_text(text: &str) -> Value<'static> {
    let attrs = Structure::from((
        "IBusAttrList",
        HashMap::<String, Value<'static>>::new(),
        Vec::<Value<'static>>::new(),
    ));
    let body = Structure::from((
        "IBusText",
        HashMap::<String, Value<'static>>::new(),
        text.to_string(),
        Value::from(attrs),
    ));
    Value::from(body)
}

/// Ruta del ejecutable actual, para el XML del componente.
pub fn current_exe() -> io::Result<PathBuf> {
    env::current_exe()
}

#[allow(dead_code)]
fn _keep_object_path(_: ObjectPath<'_>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_direccion_si_el_pid_vive() {
        let pid = std::process::id();
        let text = format!("IBUS_ADDRESS=unix:path=/tmp/ibus-test\nIBUS_DAEMON_PID={pid}\n");
        assert_eq!(
            parse_address_file(&text).as_deref(),
            Some("unix:path=/tmp/ibus-test")
        );
    }

    #[test]
    fn ignora_direccion_si_el_pid_murio() {
        let text = "IBUS_ADDRESS=unix:path=/tmp/ibus-test\nIBUS_DAEMON_PID=999999\n";
        assert_eq!(parse_address_file(text), None);
    }

    #[test]
    fn xml_nombra_el_motor() {
        let xml = component_xml(Path::new("/tmp/screenwriter"), "screenwriter");
        assert!(xml.contains("<name>screenwriter</name>"));
        assert!(xml.contains("/tmp/screenwriter --ibus"));
        assert!(xml.contains(COMPONENT_NAME));
    }

    #[test]
    fn ibus_text_tiene_firma_serializable() {
        let value = ibus_text("ñ");
        assert_eq!(value.value_signature(), "(sa{sv}sv)");
    }

    #[test]
    fn ibus_component_tiene_firma_serializable() {
        let value = ibus_component("/tmp/screenwriter", "screenwriter");
        assert_eq!(value.value_signature(), "(sa{sv}ssssssssavav)");
    }

    #[test]
    fn xml_se_escribe_en_el_directorio_pedido() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("ibus/component");
        let path =
            install_component_in(&dir, Path::new("/tmp/screenwriter"), "screenwriter").unwrap();
        assert!(path.ends_with("screenwriter.xml"));
        let text = fs::read_to_string(path).unwrap();
        assert!(text.contains("ScreenWriter"));
    }
}
