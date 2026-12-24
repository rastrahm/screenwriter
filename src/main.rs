//! ScreenWriter — fase 10: motor IBus y respaldo autónomo.

use std::env;
use std::process::ExitCode;

use screenwriter::app::{bootstrap, format_report};
use screenwriter::ibus;
use screenwriter::ipc::{self, Claim};
use screenwriter::panel;

fn main() -> ExitCode {
    match parse_args(env::args().skip(1)) {
        Args::Help => {
            print_help();
            ExitCode::SUCCESS
        }
        Args::Version => {
            println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Args::Unknown(flag) => {
            eprintln!("opción desconocida: {flag}");
            print_help();
            ExitCode::from(5)
        }
        Args::Headless => run_headless(),
        Args::InstallIbus => run_install_ibus(),
        Args::Ibus => run_ibus(),
        Args::Run => run_standalone(),
    }
}

fn run_standalone() -> ExitCode {
    match bootstrap() {
        Ok(report) => {
            print!("{}", format_report(&report));
            if report.config.ibus.enabled
                && !report.ibus_daemon
                && !report.config.ibus.standalone_fallback
            {
                eprintln!("E-IB-01: IBus no está en ejecución y el respaldo autónomo está apagado");
                return ExitCode::from(5);
            }
            open_panel(report, false, None)
        }
        Err(err) => {
            eprintln!("{err}");
            exit_code(err.exit_code())
        }
    }
}

fn run_ibus() -> ExitCode {
    match bootstrap() {
        Ok(report) => {
            print!("{}", format_report(&report));
            if let Ok(exe) = ibus::current_exe()
                && let Err(err) = ibus::install_component(&exe, &report.config.ibus.engine_name)
            {
                eprintln!("E-IB-02: no se pudo registrar el motor ({err})");
            }
            if !report.ibus_daemon {
                if report.config.ibus.standalone_fallback {
                    eprintln!("E-IB-01: IBus no está en ejecución; se abre el panel autónomo");
                    return open_panel(report, false, None);
                }
                eprintln!("E-IB-01: IBus no está en ejecución");
                return ExitCode::from(5);
            }
            match ibus::start_engine(&report.config.ibus.engine_name) {
                Ok(handle) => open_panel(report, true, Some(handle)),
                Err(err) => {
                    eprintln!("E-IB-01: {err}");
                    if report.config.ibus.standalone_fallback {
                        open_panel(report, false, None)
                    } else {
                        ExitCode::from(5)
                    }
                }
            }
        }
        Err(err) => {
            eprintln!("{err}");
            exit_code(err.exit_code())
        }
    }
}

fn run_install_ibus() -> ExitCode {
    match ibus::current_exe()
        .map_err(|err| err.to_string())
        .and_then(|exe| {
            ibus::install_component(&exe, "screenwriter").map_err(|err| err.to_string())
        }) {
        Ok(path) => {
            println!("motor IBus registrado en {}", path.display());
            println!("después: ibus engine screenwriter");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("E-IB-02: {err}");
            ExitCode::from(5)
        }
    }
}

fn open_panel(
    report: screenwriter::app::BootReport,
    ibus_mode: bool,
    engine: Option<ibus::EngineHandle>,
) -> ExitCode {
    let claim = if ibus_mode {
        ipc::claim_for_ibus(&report.config, &report.paths)
    } else {
        ipc::claim(&report.config, &report.paths)
    };
    match claim {
        Claim::AlreadyRunning => {
            if ibus_mode {
                eprintln!("E-IB-05: ya hay un panel; no se abre otro dueño del texto");
            } else {
                println!("E-ARR-05: ya hay una instancia; se muestra ese panel.");
            }
            if let Some(engine) = engine {
                engine.shutdown();
            }
            ExitCode::SUCCESS
        }
        Claim::Primary(instance) => {
            for warning in instance.warnings() {
                eprintln!("aviso {warning}");
            }
            let result = panel::run(report, instance, engine.clone());
            if let Some(engine) = engine {
                engine.shutdown();
            }
            match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("{err}");
                    exit_code(err.exit_code())
                }
            }
        }
    }
}

fn run_headless() -> ExitCode {
    match bootstrap() {
        Ok(report) => {
            print!("{}", format_report(&report));
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("{err}");
            exit_code(err.exit_code())
        }
    }
}

fn exit_code(code: i32) -> ExitCode {
    u8::try_from(code)
        .map(ExitCode::from)
        .unwrap_or(ExitCode::from(5))
}

enum Args {
    Run,
    Headless,
    Ibus,
    InstallIbus,
    Help,
    Version,
    Unknown(String),
}

fn parse_args(args: impl Iterator<Item = String>) -> Args {
    let mut args = args;
    match args.next().as_deref() {
        None => Args::Run,
        Some("--headless") => Args::Headless,
        Some("--ibus") => Args::Ibus,
        Some("--install-ibus") => Args::InstallIbus,
        Some("-h" | "--help") => Args::Help,
        Some("-V" | "--version") => Args::Version,
        Some(other) => Args::Unknown(other.to_string()),
    }
}

fn print_help() {
    println!(
        "\
{name} {version}
Panel de escritura a mano (fase 10: motor IBus).

Uso:
  screenwriter [--help | --version | --headless | --ibus | --install-ibus]

  --headless       arranca sin abrir la ventana
  --ibus           modo motor IBus (lo usa ibus-daemon)
  --install-ibus   registra el motor en ~/.local/share/ibus/component

FIFO:
  S  mostrar    H  ocultar    T  alternar
  echo T > ~/.local/share/screenwriter/fifo

Variables:
  SCREENWRITER_HOME   redirige config y datos (pruebas)
  DISPLAY / WAYLAND_DISPLAY   sesión gráfica
",
        name = env!("CARGO_PKG_NAME"),
        version = env!("CARGO_PKG_VERSION")
    );
}
