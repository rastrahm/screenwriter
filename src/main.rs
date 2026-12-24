//! ScreenWriter — fase 2: cimientos y panel con cuadrícula vacía.

use std::env;
use std::process::ExitCode;

use screenwriter::app::{bootstrap, format_report};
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
        Args::Run => match bootstrap() {
            Ok(report) => {
                print!("{}", format_report(&report));
                match panel::run(report) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(err) => {
                        eprintln!("{err}");
                        exit_code(err.exit_code())
                    }
                }
            }
            Err(err) => {
                eprintln!("{err}");
                exit_code(err.exit_code())
            }
        },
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
    Help,
    Version,
    Unknown(String),
}

fn parse_args(args: impl Iterator<Item = String>) -> Args {
    let mut args = args;
    match args.next().as_deref() {
        None => Args::Run,
        Some("--headless") => Args::Headless,
        Some("-h" | "--help") => Args::Help,
        Some("-V" | "--version") => Args::Version,
        Some(other) => Args::Unknown(other.to_string()),
    }
}

fn print_help() {
    println!(
        "\
{name} {version}
Panel de escritura a mano (fase 2: cuadrícula vacía).

Uso:
  screenwriter [--help | --version | --headless]

  --headless   arranca sin abrir la ventana

Variables:
  SCREENWRITER_HOME   redirige config y datos (pruebas)
  DISPLAY / WAYLAND_DISPLAY   sesión gráfica
",
        name = env!("CARGO_PKG_NAME"),
        version = env!("CARGO_PKG_VERSION")
    );
}
