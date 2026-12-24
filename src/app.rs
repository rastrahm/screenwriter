//! Arranque: sesión, directorios, config y perfil. El panel se abre después.

use std::env;

use crate::ai;
use crate::config::{self, Config};
use crate::error::{Error, Warning};
use crate::ibus;
use crate::paths::Paths;
use crate::profile::{self, ProfileLoad, ProfileState};

/// Informe de un arranque correcto.
#[derive(Debug)]
pub struct BootReport {
    pub paths: Paths,
    pub config: Config,
    pub profile: ProfileLoad,
    pub warnings: Vec<Warning>,
    pub wrote_config: bool,
    pub ai_on: bool,
    pub ibus_daemon: bool,
    pub ibus_engine: bool,
}

impl BootReport {
    pub fn first_run(&self) -> bool {
        self.profile.first_run()
    }
}

/// Comprueba `DISPLAY` o `WAYLAND_DISPLAY`.
pub fn require_display() -> Result<(), Error> {
    let display = env::var("DISPLAY").unwrap_or_default();
    let wayland = env::var("WAYLAND_DISPLAY").unwrap_or_default();
    if display.is_empty() && wayland.is_empty() {
        Err(Error::NoDisplay)
    } else {
        Ok(())
    }
}

/// Arranque de cimientos. No abre GTK.
pub fn bootstrap() -> Result<BootReport, Error> {
    require_display()?;
    bootstrap_with_paths(Paths::resolve()?)
}

pub fn bootstrap_with_paths(paths: Paths) -> Result<BootReport, Error> {
    paths.ensure_dirs()?;

    let config_load = config::load_or_create(&paths.config_file);
    let profile_path = if config_load.config.app.profile_path == Config::default().app.profile_path
    {
        paths.profile_file.clone()
    } else {
        config_load.config.resolved_profile_path()
    };
    let backup = profile_path.with_extension("bak");
    let profile = profile::load(&profile_path, &backup);

    let mut warnings = config_load.warnings;
    warnings.extend(profile.warnings.clone());
    let ai_choice = ai::choose_assist(&config_load.config);
    warnings.extend(ai_choice.warnings);
    let ibus_probe = ibus::probe(&config_load.config.ibus.engine_name);
    if config_load.config.ibus.enabled && !ibus_probe.daemon {
        warnings.push(Warning::new(
            crate::error::ErrorCode::Ib01,
            "IBus no está en ejecución; panel autónomo",
        ));
    } else if config_load.config.ibus.enabled && ibus_probe.daemon && !ibus_probe.engine_listed {
        warnings.push(Warning::new(
            crate::error::ErrorCode::Ib02,
            "el motor screenwriter no está registrado en IBus",
        ));
    }

    Ok(BootReport {
        paths,
        config: config_load.config,
        profile,
        warnings,
        wrote_config: config_load.wrote_defaults,
        ai_on: ai_choice.assist.enabled(),
        ibus_daemon: ibus_probe.daemon,
        ibus_engine: ibus_probe.engine_listed,
    })
}

/// Texto de estado para stdout.
pub fn format_report(report: &BootReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "{} {}\n",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION")
    ));
    out.push_str("Fase 10: motor IBus y respaldo autónomo.\n");
    out.push_str(&format!("config: {}\n", report.paths.config_file.display()));
    out.push_str(&format!(
        "perfil: {} ({})\n",
        report.paths.profile_file.display(),
        profile_label(&report.profile.state)
    ));
    out.push_str(&format!(
        "IA: {}\n",
        if report.ai_on { "activa" } else { "apagada" }
    ));
    out.push_str(&format!(
        "IBus: {}\n",
        if report.ibus_engine {
            "motor registrado"
        } else if report.ibus_daemon {
            "demonio activo"
        } else {
            "ausente"
        }
    ));
    if report.first_run() {
        out.push_str("primer arranque: se abre el modo entrenamiento.\n");
    }
    if report.wrote_config {
        out.push_str("se escribió config.toml con los valores por defecto.\n");
    }
    for warning in &report.warnings {
        out.push_str(&format!("aviso {warning}\n"));
    }
    out
}

fn profile_label(state: &ProfileState) -> String {
    match state {
        ProfileState::Missing => "ausente".into(),
        ProfileState::Empty { version } => format!("vacío, versión {version}"),
        ProfileState::Present { version, samples } => {
            format!("{samples} muestras, versión {version}")
        }
        ProfileState::Future { version } => format!("versión futura {version}"),
    }
}
