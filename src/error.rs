//! Códigos estables del catálogo (`doc/08-catalogo-errores.md`).

use std::fmt;
use std::path::PathBuf;

/// Severidad del catálogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Fatal,
    Degrade,
    Cell,
    Notice,
}

/// Código `E-*-*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    Arr01,
    Arr02,
    Arr03,
    Arr04,
    Arr05,
    Arr06,
    Per01,
    Per02,
    Per03,
    Per04,
    Per05,
    Ent01,
    Ent02,
    Ent03,
    Ent04,
    Ent05,
    Ent06,
    Ent07,
    Rec01,
    Rec02,
    Rec03,
    Rec04,
    Rec05,
    Rec06,
    Env01,
    Env02,
    Env03,
    Env04,
    Env05,
    Env06,
    Env07,
    Env08,
    Env09,
    Env10,
    Env11,
    Cie02,
    Ipc01,
    Ipc02,
    Ipc03,
    Ia01,
    Ia02,
    Ia03,
    Ia04,
    Ia05,
    Ia06,
    Ia07,
    Ia08,
    Ia09,
    Ia10,
    Ia11,
    Ia12,
    Ia13,
    Ia14,
    Ia15,
    Ia16,
    Ia17,
    Ib01,
    Ib02,
    Ib03,
    Ib04,
    Ib05,
    Cfg01,
    Cfg03,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Arr01 => "E-ARR-01",
            Self::Arr02 => "E-ARR-02",
            Self::Arr03 => "E-ARR-03",
            Self::Arr04 => "E-ARR-04",
            Self::Arr05 => "E-ARR-05",
            Self::Arr06 => "E-ARR-06",
            Self::Per01 => "E-PER-01",
            Self::Per02 => "E-PER-02",
            Self::Per03 => "E-PER-03",
            Self::Per04 => "E-PER-04",
            Self::Per05 => "E-PER-05",
            Self::Ent01 => "E-ENT-01",
            Self::Ent02 => "E-ENT-02",
            Self::Ent03 => "E-ENT-03",
            Self::Ent04 => "E-ENT-04",
            Self::Ent05 => "E-ENT-05",
            Self::Ent06 => "E-ENT-06",
            Self::Ent07 => "E-ENT-07",
            Self::Rec01 => "E-REC-01",
            Self::Rec02 => "E-REC-02",
            Self::Rec03 => "E-REC-03",
            Self::Rec04 => "E-REC-04",
            Self::Rec05 => "E-REC-05",
            Self::Rec06 => "E-REC-06",
            Self::Env01 => "E-ENV-01",
            Self::Env02 => "E-ENV-02",
            Self::Env03 => "E-ENV-03",
            Self::Env04 => "E-ENV-04",
            Self::Env05 => "E-ENV-05",
            Self::Env06 => "E-ENV-06",
            Self::Env07 => "E-ENV-07",
            Self::Env08 => "E-ENV-08",
            Self::Env09 => "E-ENV-09",
            Self::Env10 => "E-ENV-10",
            Self::Env11 => "E-ENV-11",
            Self::Cie02 => "E-CIE-02",
            Self::Ipc01 => "E-IPC-01",
            Self::Ipc02 => "E-IPC-02",
            Self::Ipc03 => "E-IPC-03",
            Self::Ia01 => "E-IA-01",
            Self::Ia02 => "E-IA-02",
            Self::Ia03 => "E-IA-03",
            Self::Ia04 => "E-IA-04",
            Self::Ia05 => "E-IA-05",
            Self::Ia06 => "E-IA-06",
            Self::Ia07 => "E-IA-07",
            Self::Ia08 => "E-IA-08",
            Self::Ia09 => "E-IA-09",
            Self::Ia10 => "E-IA-10",
            Self::Ia11 => "E-IA-11",
            Self::Ia12 => "E-IA-12",
            Self::Ia13 => "E-IA-13",
            Self::Ia14 => "E-IA-14",
            Self::Ia15 => "E-IA-15",
            Self::Ia16 => "E-IA-16",
            Self::Ia17 => "E-IA-17",
            Self::Ib01 => "E-IB-01",
            Self::Ib02 => "E-IB-02",
            Self::Ib03 => "E-IB-03",
            Self::Ib04 => "E-IB-04",
            Self::Ib05 => "E-IB-05",
            Self::Cfg01 => "E-CFG-01",
            Self::Cfg03 => "E-CFG-03",
        }
    }

    pub fn severity(self) -> Severity {
        match self {
            Self::Arr01 | Self::Arr02 | Self::Arr06 => Severity::Fatal,
            Self::Arr03
            | Self::Per01
            | Self::Per02
            | Self::Per03
            | Self::Per05
            | Self::Cfg03
            | Self::Ipc01
            | Self::Ia01
            | Self::Ia02
            | Self::Ia03
            | Self::Ia04
            | Self::Ia05
            | Self::Ib01
            | Self::Ib02
            | Self::Ib05 => Severity::Degrade,
            Self::Per04
            | Self::Ent01
            | Self::Ent02
            | Self::Rec01
            | Self::Rec02
            | Self::Rec03
            | Self::Rec06
            | Self::Env01
            | Self::Env06
            | Self::Env10
            | Self::Env11
            | Self::Ia06
            | Self::Ia07
            | Self::Ia08
            | Self::Ia13
            | Self::Ia15
            | Self::Ia16
            | Self::Ia17
            | Self::Ib03 => Severity::Cell,
            Self::Arr04
            | Self::Arr05
            | Self::Cfg01
            | Self::Ent03
            | Self::Ent05
            | Self::Ent06
            | Self::Ent07
            | Self::Rec05
            | Self::Env07
            | Self::Env08
            | Self::Env09
            | Self::Cie02
            | Self::Ipc02
            | Self::Ipc03
            | Self::Ia09
            | Self::Ia10
            | Self::Ia11
            | Self::Ia12
            | Self::Ia14
            | Self::Ib04 => Severity::Notice,
            Self::Ent04 | Self::Rec04 | Self::Env02 | Self::Env03 | Self::Env04 | Self::Env05 => {
                Severity::Degrade
            }
        }
    }

    /// Código de salida del proceso, si el error es fatal.
    pub fn exit_code(self) -> i32 {
        match self {
            Self::Arr01 => 2,
            Self::Arr02 => 3,
            Self::Arr06 => 4,
            _ => 5,
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Aviso no fatal acumulado durante el arranque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub code: ErrorCode,
    pub message: String,
}

impl Warning {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

/// Error fatal de arranque.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("E-ARR-01: no hay sesión gráfica (faltan DISPLAY y WAYLAND_DISPLAY)")]
    NoDisplay,

    #[error("E-ARR-02: no se pueden crear los directorios de usuario ({path}): {source}")]
    Directories {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("E-ARR-02: no se pudo resolver HOME ni XDG_CONFIG_HOME / XDG_DATA_HOME")]
    NoHome,

    #[error("E-ARR-06: el toolkit gráfico no inició ({message})")]
    Toolkit { message: String },

    #[error("{code}: {message}")]
    Fatal { code: ErrorCode, message: String },
}

impl Error {
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::NoDisplay => ErrorCode::Arr01,
            Self::Directories { .. } | Self::NoHome => ErrorCode::Arr02,
            Self::Toolkit { .. } => ErrorCode::Arr06,
            Self::Fatal { code, .. } => *code,
        }
    }

    pub fn exit_code(&self) -> i32 {
        self.code().exit_code()
    }
}
