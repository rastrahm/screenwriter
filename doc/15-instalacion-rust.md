# Instalación de Rust (fase 0)

## Qué hay en este PC

Verificado el 24 de diciembre de 2026:

| Herramienta | Valor |
|---|---|
| rustup | 1.29.0 |
| stable | rustc 1.94.0 |
| nightly (default del usuario) | rustc 1.96.0-nightly |
| rustfmt / clippy en stable | instalados |
| GTK4 de desarrollo | 4.14.5 (en uso desde la fase 2) |

El proyecto **no** usa la nightly por defecto de esta máquina. `rust-toolchain.toml` fija el canal `stable` (hoy, rustc 1.94.0).

## Si Rust no está instalado

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup toolchain install stable --component rustfmt --component clippy
```

En la raíz del repositorio, rustup lee `rust-toolchain.toml` e instala esa versión si falta.

## Comprobar la fase 0

```bash
cd /home/rolando/Programacion/screenwriter
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo run
```

Salida esperada de `cargo run`:

```text
screenwriter 0.1.0
Fase 0: entorno Rust listo.
```

## Dependencias de sistema para fases posteriores

La fase 0 no enlazaba GTK. El panel de la fase 2 necesita:

```bash
sudo apt install libgtk-4-dev pkg-config
```

En este PC `libgtk-4-dev` ya está instalado.
