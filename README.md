# ScreenWriter

Uno de los programas que más he extrañado es [CellWriter](https://github.com/risujin/cellwriter). De vez en cuando extraño escribir a mano; sí, lo sé, soy algo chapado a la antigua. Con la ayuda de la IA (en Cursor, antes de que lo pregunten) he creado este sistema. No uso agentes tal como están estipulando hoy en día: dejan demasiado a la automatización. Sigo leyendo y verificando los cambios paso a paso. Ya he enfrentado demasiadas alucinaciones; seguro mató la confianza.

## Estado

Fase 9: la IA es optativa. Con `ai.enabled = true` y modo `text`, Ollama puede proponer una corrección; si falla o se rechaza, se envía el texto local. Por defecto sigue apagada.

## Compilar

Hace falta [rustup](https://rustup.rs/). El repositorio fija la toolchain en `rust-toolchain.toml`.

```bash
cargo build
cargo test
cargo run
```

El primer `cargo run` crea `~/.config/screenwriter/config.toml` y abre el panel. `cargo run -- --headless` arranca sin ventana. La IA queda apagada.

Con el panel en marcha:

```bash
echo H > ~/.local/share/screenwriter/fifo   # ocultar
echo S > ~/.local/share/screenwriter/fifo   # mostrar
echo T > ~/.local/share/screenwriter/fifo   # alternar
```

Detalle: [doc/15-instalacion-rust.md](doc/15-instalacion-rust.md).
