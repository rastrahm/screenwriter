//! Inyección de texto: trait `TextSink` y elección del destino.

use std::env;
use std::fs::OpenOptions;
use std::io::Write;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use gtk4::gdk;
use gtk4::prelude::DisplayExt;

use crate::config::InjectConfig;
use crate::error::ErrorCode;
use crate::x11;

/// Resultado de un envío. El panel limpia la cuadrícula solo si es completo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendOutcome {
    Complete { chars: usize },
    Partial { sent: usize, total: usize },
    Failed { code: ErrorCode, message: String },
}

/// Informe para la barra de estado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendReport {
    pub outcome: SendOutcome,
    pub notices: Vec<String>,
    pub sink: Option<&'static str>,
}

impl SendReport {
    pub fn failed(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            outcome: SendOutcome::Failed {
                code,
                message: message.into(),
            },
            notices: Vec::new(),
            sink: None,
        }
    }

    pub fn complete(&self) -> bool {
        matches!(self.outcome, SendOutcome::Complete { .. })
    }

    pub fn status_line(&self) -> String {
        let mut parts = self.notices.clone();
        match &self.outcome {
            SendOutcome::Complete { chars } => {
                parts.push(format!("enviados {chars} caracteres"));
            }
            SendOutcome::Partial { sent, total } => {
                parts.push(format!(
                    "{}: salieron {sent} de {total} caracteres",
                    ErrorCode::Env11
                ));
            }
            SendOutcome::Failed { code, message } => {
                parts.push(format!("{code}: {message}"));
            }
        }
        parts.join(" · ")
    }
}

/// Destino enchufable. No interpreta la cuadrícula.
pub trait TextSink {
    fn name(&self) -> &'static str;
    fn available(&self) -> bool;
    fn send(&self, text: &str, options: &SendOptions) -> SendOutcome;
}

/// Opciones de un tecleo o pegado.
#[derive(Debug, Clone)]
pub struct SendOptions {
    pub delay_ms: u32,
    pub restore_clipboard: bool,
    pub dest: u32,
}

/// Foto del foco al pulsar Enter.
#[derive(Debug, Clone, Copy)]
pub struct FocusSnapshot {
    pub panel: u32,
    pub last_foreign: u32,
}

/// Destino resuelto, con aviso si el panel había tomado el foco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    pub xid: u32,
    pub restored_focus: bool,
}

/// Elige sinks, comprueba el destino e inyecta.
pub fn deliver(text: &str, focus: FocusSnapshot, config: &InjectConfig) -> SendReport {
    if text.is_empty() {
        return SendReport::failed(ErrorCode::Env09, "no hay texto para enviar");
    }

    let mut notices = Vec::new();
    let dest = match resolve_destination(focus) {
        Ok(dest) => dest,
        Err(report) => return report,
    };
    if dest.restored_focus {
        notices.push(format!(
            "{}: se devolvió el foco al destino",
            ErrorCode::Env02
        ));
    }
    x11::activate_window(dest.xid);

    let settle = u64::from(config.delay_ms).max(50);
    thread::sleep(Duration::from_millis(settle));

    let options = SendOptions {
        delay_ms: config.delay_ms,
        restore_clipboard: config.restore_clipboard,
        dest: dest.xid,
    };

    let sinks = planned_sinks(&config.mode, &mut notices);
    if sinks.is_empty() {
        let mut report = SendReport::failed(
            ErrorCode::Env10,
            "no hay vía de inyección disponible; el texto quedó en la cuadrícula",
        );
        report.notices = notices;
        offer_clipboard_copy(text, &mut report);
        return report;
    }

    let mut last_fail = None;
    for sink in sinks {
        if !sink.available() {
            notices.push(unavailable_notice(sink.name()));
            continue;
        }
        match sink.send(text, &options) {
            SendOutcome::Complete { chars } => {
                if sink.name() == "clipboard" {
                    notices.push(format!(
                        "{}: se pegó desde el portapapeles",
                        ErrorCode::Env08
                    ));
                }
                return SendReport {
                    outcome: SendOutcome::Complete { chars },
                    notices,
                    sink: Some(sink.name()),
                };
            }
            SendOutcome::Partial { sent, total } => {
                return SendReport {
                    outcome: SendOutcome::Partial { sent, total },
                    notices,
                    sink: Some(sink.name()),
                };
            }
            SendOutcome::Failed { code, message } => {
                notices.push(format!("{code}: {message}"));
                last_fail = Some((code, message));
                if config.mode != "auto" {
                    break;
                }
            }
        }
    }

    let (code, message) =
        last_fail.unwrap_or((ErrorCode::Env10, "el destino no recibió el texto".into()));
    let mut report = SendReport {
        outcome: SendOutcome::Failed { code, message },
        notices,
        sink: None,
    };
    offer_clipboard_copy(text, &mut report);
    report
}

/// `true` si el título o la clase parecen un campo de clave.
pub fn password_hint(xid: u32) -> bool {
    let mut haystack = String::new();
    if let Some(title) = x11::window_title(xid) {
        haystack.push_str(&title);
        haystack.push(' ');
    }
    if let Some(class) = x11::window_class(xid) {
        haystack.push_str(&class);
    }
    looks_like_password(&haystack)
}

pub fn looks_like_password(text: &str) -> bool {
    let lower = text.to_lowercase();
    const HINTS: &[&str] = &[
        "password",
        "passwd",
        "contraseña",
        "passphrase",
        "pinentry",
        "gcr-prompter",
        "polkit",
        "ssh-askpass",
    ];
    HINTS.iter().any(|hint| lower.contains(hint))
}

pub fn session_is_wayland() -> bool {
    match env::var("XDG_SESSION_TYPE") {
        Ok(kind) if kind.eq_ignore_ascii_case("wayland") => true,
        Ok(kind) if kind.eq_ignore_ascii_case("x11") => false,
        _ => env::var_os("WAYLAND_DISPLAY").is_some() && env::var_os("DISPLAY").is_none(),
    }
}

/// Tecla especial que no es un carácter imprimible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialKey {
    Backspace,
    Enter,
}

/// Inyecta texto o una tecla especial en la ventana destino.
pub fn deliver_key(
    text: Option<&str>,
    special: Option<SpecialKey>,
    focus: FocusSnapshot,
    config: &InjectConfig,
) -> SendReport {
    if text.is_none() && special.is_none() {
        return SendReport::failed(ErrorCode::Env09, "no hay tecla para enviar");
    }
    if let Some(text) = text
        && text.is_empty()
    {
        return SendReport::failed(ErrorCode::Env09, "no hay texto para enviar");
    }

    let mut notices = Vec::new();
    let dest = match resolve_destination(focus) {
        Ok(dest) => dest,
        Err(report) => return report,
    };
    if dest.restored_focus {
        notices.push(format!(
            "{}: se devolvió el foco al destino",
            ErrorCode::Env02
        ));
    }
    if x11::active_window() != Some(dest.xid) {
        x11::activate_window(dest.xid);
        let settle = u64::from(config.delay_ms).max(20);
        thread::sleep(Duration::from_millis(settle));
    }

    if let Some(special) = special {
        return send_special(special, dest.xid, notices);
    }

    let Some(text) = text else {
        return SendReport::failed(ErrorCode::Env09, "no hay texto para enviar");
    };
    let options = SendOptions {
        delay_ms: config.delay_ms,
        restore_clipboard: config.restore_clipboard,
        dest: dest.xid,
    };
    let sinks = planned_sinks(&config.mode, &mut notices);
    send_with_sinks(text, &options, sinks, notices, config.mode.as_str())
}

fn send_special(special: SpecialKey, dest: u32, mut notices: Vec<String>) -> SendReport {
    let _ = dest;
    let name = match special {
        SpecialKey::Backspace => "BackSpace",
        SpecialKey::Enter => "Return",
    };
    if !session_is_wayland() && binary_in_path("xdotool") && env::var_os("DISPLAY").is_some() {
        let mut cmd = Command::new("xdotool");
        cmd.args(["key", "--clearmodifiers", name]);
        return match run_command(&mut cmd) {
            Ok(()) => SendReport {
                outcome: SendOutcome::Complete { chars: 1 },
                notices,
                sink: Some("xdotool"),
            },
            Err(message) => {
                notices.push(format!("{}: {message}", ErrorCode::Env03));
                send_special_ydotool(name, notices)
            }
        };
    }
    send_special_ydotool(name, notices)
}

fn send_special_ydotool(name: &str, mut notices: Vec<String>) -> SendReport {
    if YdoToolSink.available() {
        let mut cmd = Command::new("ydotool");
        cmd.args(["key", name]);
        return match run_command(&mut cmd) {
            Ok(()) => SendReport {
                outcome: SendOutcome::Complete { chars: 1 },
                notices,
                sink: Some("ydotool"),
            },
            Err(message) => SendReport {
                outcome: SendOutcome::Failed {
                    code: ErrorCode::Env04,
                    message,
                },
                notices,
                sink: Some("ydotool"),
            },
        };
    }
    notices.push(unavailable_notice("xdotool"));
    SendReport {
        outcome: SendOutcome::Failed {
            code: ErrorCode::Env10,
            message: "no hay vía para enviar la tecla".into(),
        },
        notices,
        sink: None,
    }
}

fn send_with_sinks(
    text: &str,
    options: &SendOptions,
    sinks: Vec<Box<dyn TextSink>>,
    mut notices: Vec<String>,
    mode: &str,
) -> SendReport {
    if sinks.is_empty() {
        let mut report = SendReport::failed(
            ErrorCode::Env10,
            "no hay vía de inyección disponible; el texto quedó en la cuadrícula",
        );
        report.notices = notices;
        offer_clipboard_copy(text, &mut report);
        return report;
    }

    let mut last_fail = None;
    for sink in sinks {
        if !sink.available() {
            notices.push(unavailable_notice(sink.name()));
            continue;
        }
        match sink.send(text, options) {
            SendOutcome::Complete { chars } => {
                if sink.name() == "clipboard" {
                    notices.push(format!(
                        "{}: se pegó desde el portapapeles",
                        ErrorCode::Env08
                    ));
                }
                return SendReport {
                    outcome: SendOutcome::Complete { chars },
                    notices,
                    sink: Some(sink.name()),
                };
            }
            SendOutcome::Partial { sent, total } => {
                return SendReport {
                    outcome: SendOutcome::Partial { sent, total },
                    notices,
                    sink: Some(sink.name()),
                };
            }
            SendOutcome::Failed { code, message } => {
                notices.push(format!("{code}: {message}"));
                last_fail = Some((code, message));
                if mode != "auto" {
                    break;
                }
            }
        }
    }

    let (code, message) =
        last_fail.unwrap_or((ErrorCode::Env10, "el destino no recibió el texto".into()));
    let mut report = SendReport {
        outcome: SendOutcome::Failed { code, message },
        notices,
        sink: None,
    };
    offer_clipboard_copy(text, &mut report);
    report
}

pub fn prepare_text(text: &str, trailing_space: bool) -> String {
    if trailing_space && !text.is_empty() && !text.ends_with(' ') {
        format!("{text} ")
    } else {
        text.to_string()
    }
}

fn resolve_destination(focus: FocusSnapshot) -> Result<Destination, SendReport> {
    let active = x11::active_window().unwrap_or(0);
    if active != 0 && active != focus.panel && x11::window_exists(active) {
        return Ok(Destination {
            xid: active,
            restored_focus: false,
        });
    }

    if focus.last_foreign != 0
        && focus.last_foreign != focus.panel
        && x11::window_exists(focus.last_foreign)
    {
        x11::activate_window(focus.last_foreign);
        return Ok(Destination {
            xid: focus.last_foreign,
            restored_focus: active == focus.panel || active == 0,
        });
    }

    if active == focus.panel {
        Err(SendReport::failed(
            ErrorCode::Env02,
            "el panel tiene el foco y no hay destino anterior",
        ))
    } else {
        Err(SendReport::failed(
            ErrorCode::Env01,
            "no hay ventana destino",
        ))
    }
}

fn planned_sinks(mode: &str, notices: &mut Vec<String>) -> Vec<Box<dyn TextSink>> {
    match mode {
        "xdotool" => {
            if session_is_wayland() {
                notices.push(format!(
                    "{}: sesión Wayland; no se usa xdotool",
                    ErrorCode::Env05
                ));
                Vec::new()
            } else {
                vec![Box::new(XdoToolSink)]
            }
        }
        "ydotool" => vec![Box::new(YdoToolSink)],
        "clipboard" => vec![Box::new(ClipboardSink)],
        "ibus" => {
            notices.push(format!(
                "{}: IBus no está activo; se usa el respaldo autónomo",
                ErrorCode::Ib01
            ));
            auto_sinks(notices)
        }
        _ => auto_sinks(notices),
    }
}

fn auto_sinks(notices: &mut Vec<String>) -> Vec<Box<dyn TextSink>> {
    let mut sinks: Vec<Box<dyn TextSink>> = Vec::new();
    if session_is_wayland() {
        notices.push(format!(
            "{}: sesión Wayland; se omite la vía X11",
            ErrorCode::Env05
        ));
    } else {
        sinks.push(Box::new(XdoToolSink));
    }
    sinks.push(Box::new(YdoToolSink));
    sinks.push(Box::new(ClipboardSink));
    sinks
}

fn unavailable_notice(name: &str) -> String {
    match name {
        "xdotool" => format!("{}: xdotool no está disponible", ErrorCode::Env03),
        "ydotool" => format!(
            "{}: ydotool o /dev/uinput no están disponibles",
            ErrorCode::Env04
        ),
        other => format!("{other} no está disponible"),
    }
}

fn offer_clipboard_copy(text: &str, report: &mut SendReport) {
    if set_clipboard_text(text) {
        report.notices.push(format!(
            "{}: el texto se copió al portapapeles",
            ErrorCode::Env10
        ));
    }
}

struct XdoToolSink;

impl TextSink for XdoToolSink {
    fn name(&self) -> &'static str {
        "xdotool"
    }

    fn available(&self) -> bool {
        !session_is_wayland() && binary_in_path("xdotool") && env::var_os("DISPLAY").is_some()
    }

    fn send(&self, text: &str, _options: &SendOptions) -> SendOutcome {
        type_chars(
            text,
            |chunk| {
                let mut cmd = Command::new("xdotool");
                cmd.args(["type", "--clearmodifiers", "--delay", "1", "--", chunk]);
                run_command(&mut cmd)
            },
            ErrorCode::Env03,
        )
    }
}

struct YdoToolSink;

impl TextSink for YdoToolSink {
    fn name(&self) -> &'static str {
        "ydotool"
    }

    fn available(&self) -> bool {
        binary_in_path("ydotool") && uinput_writable()
    }

    fn send(&self, text: &str, options: &SendOptions) -> SendOutcome {
        if needs_unicode_paste(text) {
            return paste_via_clipboard(text, options, PasteKeys::YdoTool);
        }
        type_chars(
            text,
            |chunk| {
                let mut cmd = Command::new("ydotool");
                cmd.args(["type", "--key-delay", "1", "--", chunk]);
                run_command(&mut cmd)
            },
            ErrorCode::Env04,
        )
    }
}

struct ClipboardSink;

impl TextSink for ClipboardSink {
    fn name(&self) -> &'static str {
        "clipboard"
    }

    fn available(&self) -> bool {
        clipboard_writable()
    }

    fn send(&self, text: &str, options: &SendOptions) -> SendOutcome {
        let keys = if YdoToolSink.available() && session_is_wayland() {
            PasteKeys::YdoTool
        } else {
            PasteKeys::XdoTool
        };
        paste_via_clipboard(text, options, keys)
    }
}

#[derive(Clone, Copy)]
enum PasteKeys {
    XdoTool,
    YdoTool,
}

fn paste_via_clipboard(text: &str, options: &SendOptions, keys: PasteKeys) -> SendOutcome {
    let previous = if options.restore_clipboard {
        clipboard_text()
    } else {
        None
    };
    if !set_clipboard_text(text) {
        return SendOutcome::Failed {
            code: ErrorCode::Env08,
            message: "no se pudo escribir el portapapeles".into(),
        };
    }
    thread::sleep(Duration::from_millis(30));
    let pasted = match keys {
        PasteKeys::XdoTool => paste_xdotool(options.dest),
        PasteKeys::YdoTool => paste_ydotool(),
    };
    if options.restore_clipboard {
        thread::sleep(Duration::from_millis(40));
        if let Some(old) = previous {
            let _ = set_clipboard_text(&old);
        }
    }
    match pasted {
        Ok(()) => SendOutcome::Complete {
            chars: text.chars().count(),
        },
        Err(message) => SendOutcome::Failed {
            code: ErrorCode::Env10,
            message,
        },
    }
}

fn paste_xdotool(_dest: u32) -> Result<(), String> {
    if !binary_in_path("xdotool") {
        return Err("xdotool no está para pegar".into());
    }
    let mut cmd = Command::new("xdotool");
    cmd.args(["key", "--clearmodifiers", "ctrl+v"]);
    run_command(&mut cmd)
}

fn paste_ydotool() -> Result<(), String> {
    let mut cmd = Command::new("ydotool");
    cmd.args(["key", "ctrl+v"]);
    run_command(&mut cmd)
}

fn type_chars(
    text: &str,
    mut emit: impl FnMut(&str) -> Result<(), String>,
    fail_code: ErrorCode,
) -> SendOutcome {
    let chars: Vec<char> = text.chars().collect();
    let total = chars.len();
    for (index, ch) in chars.iter().enumerate() {
        let chunk = ch.to_string();
        if let Err(message) = emit(&chunk) {
            if index == 0 {
                return SendOutcome::Failed {
                    code: fail_code,
                    message,
                };
            }
            return SendOutcome::Partial { sent: index, total };
        }
    }
    SendOutcome::Complete { chars: total }
}

fn needs_unicode_paste(text: &str) -> bool {
    !text.is_ascii()
}

fn run_command(cmd: &mut Command) -> Result<(), String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    match cmd.output() {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if err.is_empty() {
                Err(format!("el comando terminó con {}", output.status))
            } else {
                Err(err)
            }
        }
        Err(err) => Err(err.to_string()),
    }
}

fn binary_in_path(name: &str) -> bool {
    env::var_os("PATH")
        .map(|paths| env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
        .unwrap_or(false)
}

fn uinput_writable() -> bool {
    OpenOptions::new().write(true).open("/dev/uinput").is_ok()
}

fn clipboard_writable() -> bool {
    binary_in_path("xclip")
        || binary_in_path("xsel")
        || (gtk4::is_initialized() && gdk::Display::default().is_some())
}

fn clipboard_text() -> Option<String> {
    read_clipboard_tool()
}

fn set_clipboard_text(text: &str) -> bool {
    if write_clipboard_tool(text) {
        return true;
    }
    gtk_set_clipboard(text)
}

fn read_clipboard_tool() -> Option<String> {
    if binary_in_path("xclip") {
        return command_stdout("xclip", &["-selection", "clipboard", "-o"]);
    }
    if binary_in_path("xsel") {
        return command_stdout("xsel", &["--clipboard", "--output"]);
    }
    None
}

fn write_clipboard_tool(text: &str) -> bool {
    if binary_in_path("xclip") {
        return write_stdin("xclip", &["-selection", "clipboard"], text);
    }
    if binary_in_path("xsel") {
        return write_stdin("xsel", &["--clipboard", "--input"], text);
    }
    false
}

fn command_stdout(bin: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(bin).args(args).output().ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        None
    }
}

fn write_stdin(bin: &str, args: &[&str], text: &str) -> bool {
    let mut child = match Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return false,
    };
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(text.as_bytes()).is_err()
    {
        return false;
    }
    child.wait().map(|status| status.success()).unwrap_or(false)
}

fn gtk_clipboard() -> Option<gdk::Clipboard> {
    if !gtk4::is_initialized() {
        return None;
    }
    Some(gdk::Display::default()?.clipboard())
}

fn gtk_set_clipboard(text: &str) -> bool {
    let Some(clipboard) = gtk_clipboard() else {
        return false;
    };
    clipboard.set_text(text);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::InjectConfig;

    #[test]
    fn texto_vacio_no_se_prepara_con_espacio_si_no_hay_nada() {
        assert_eq!(prepare_text("", true), "");
        assert_eq!(prepare_text("hola", true), "hola ");
        assert_eq!(prepare_text("hola ", true), "hola ");
        assert_eq!(prepare_text("hola", false), "hola");
    }

    #[test]
    fn unicode_pide_pegado_en_ydotool() {
        assert!(!needs_unicode_paste("hola"));
        assert!(needs_unicode_paste("ñ"));
        assert!(needs_unicode_paste("¿qué?"));
    }

    #[test]
    fn heuristica_de_clave() {
        assert!(looks_like_password("Unlock password"));
        assert!(looks_like_password("Gcr-Prompter"));
        assert!(looks_like_password("Introduce la contraseña"));
        assert!(!looks_like_password("Texto sin título"));
    }

    #[test]
    fn sesion_x11_de_este_entorno_no_es_wayland_forzada() {
        // No afirma el valor real; solo que la función responde.
        let _ = session_is_wayland();
        let config = InjectConfig::default();
        assert_eq!(config.mode, "auto");
    }

    #[test]
    fn xdotool_esta_en_este_pc() {
        assert!(binary_in_path("xdotool"));
        assert!(XdoToolSink.available() || session_is_wayland());
    }

    #[test]
    fn informe_de_fallo_nombra_el_codigo() {
        let report = SendReport::failed(ErrorCode::Env09, "vacío");
        assert!(report.status_line().contains("E-ENV-09"));
        assert!(!report.complete());
    }

    struct FakeSink {
        result: SendOutcome,
    }

    impl TextSink for FakeSink {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn available(&self) -> bool {
            true
        }
        fn send(&self, text: &str, _options: &SendOptions) -> SendOutcome {
            match &self.result {
                SendOutcome::Complete { .. } => SendOutcome::Complete {
                    chars: text.chars().count(),
                },
                other => other.clone(),
            }
        }
    }

    #[test]
    fn sink_falso_cuenta_unicode() {
        let sink = FakeSink {
            result: SendOutcome::Complete { chars: 0 },
        };
        let options = SendOptions {
            delay_ms: 0,
            restore_clipboard: false,
            dest: 0,
        };
        assert_eq!(
            sink.send("ñ¿", &options),
            SendOutcome::Complete { chars: 2 }
        );
    }
}
