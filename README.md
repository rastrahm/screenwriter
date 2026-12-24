# ScreenWriter

Uno de los programas que más he extrañado es [CellWriter](https://github.com/risujin/cellwriter). De vez en cuando extraño escribir a mano; sí, lo sé, soy algo chapado a la antigua. Con la ayuda de la IA (en Cursor, antes de que lo pregunten) he creado este sistema. No uso agentes tal como están estipulando hoy en día: dejan demasiado a la automatización. Sigo leyendo y verificando los cambios paso a paso. Ya he enfrentado demasiadas alucinaciones; seguro mató la confianza.

## Estado

Fase 2: el programa abre un panel always-on-top con la cuadrícula vacía. Todavía no captura tinta ni reconoce caracteres.

## Compilar

Hace falta [rustup](https://rustup.rs/). El repositorio fija la toolchain en `rust-toolchain.toml`.

```bash
cargo build
cargo test
cargo run
```

El primer `cargo run` crea `~/.config/screenwriter/config.toml` y abre el panel. `cargo run -- --headless` arranca sin ventana. La IA queda apagada.

Detalle: [doc/15-instalacion-rust.md](doc/15-instalacion-rust.md).
