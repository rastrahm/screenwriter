# Fases de implementación

Las fases de producto siguen siendo A → D → E ([01-ruta.md](01-ruta.md), [12-fases.md](12-fases.md)). Aquí se parte el trabajo de código en entregas cortas.

La IA permanece optativa en todas las fases.

| Fase | Nombre | Qué deja listo | Estado |
|---|---|---|---|
| 0 | Instalación de Rust | Toolchain estable, crate, `cargo build` | Hecha |
| 1 | Cimientos | Config, errores, perfil vacío, arranque | Hecha |
| 2 | Panel | Ventana y cuadrícula sin reconocer | Hecha |
| 3 | Tinta | Trazos de lápiz y ratón | Hecha |
| 4 | Entrenamiento | Muestras y guardado atómico | Hecha |
| 5 | Reconocimiento | Motor local de trazos y candidatos | Hecha |
| 6 | Inyección | Enter hacia la app destino en X11 | Hecha |
| 7 | Control | FIFO e instancia única | Hecha |
| 8 | Hueco de IA | `NullAiAssist`; la escritura no depende de Ollama | Hecha |
| 9 | Fase D | IA optativa, modo texto | Hecha |
| 10 | Fase E | Motor IBus y respaldo autónomo | Pendiente |

Las fases 1 a 8 cierran el producto A. La 9 cierra D. La 10 cierra E.

## Fase 0 — Instalación de Rust

### Objetivo

Dejar un crate `screenwriter` que compile con la toolchain estable fijada en el repositorio.

### Entregables

- `rust-toolchain.toml` (canal `stable`, `rustfmt`, `clippy`)
- `Cargo.toml` / `Cargo.lock`
- `src/main.rs` mínimo
- `rustfmt.toml`
- Instrucciones de comprobación

### Criterios de aceptación

1. `cargo build` termina bien usando la toolchain del proyecto.
2. `cargo run` informa nombre y versión.
3. `cargo fmt --check` y `cargo clippy --all-targets -- -D warnings` pasan.
4. El binario **no** abre todavía el panel ni carga GTK.

### Fuera de esta fase

Ventana, tinta, reconocimiento, inyección, Ollama e IBus.

## Fase 1 — Cimientos

Config TOML, códigos de error, rutas XDG, perfil vacío, proceso que arranca y sale con mensajes claros (E-ARR-*).

### Entregables

- Módulos `error`, `paths`, `config`, `profile`, `app`
- Primer arranque escribe `~/.config/screenwriter/config.toml`
- Sin `DISPLAY` ni `WAYLAND_DISPLAY`: E-ARR-01, salida 2
- Directorios imposibles: E-ARR-02, salida 3
- Config ilegible: E-ARR-04, `config.toml.bad`
- Perfil ausente: E-PER-01
- IA sigue apagada

### Fuera de esta fase

Ventana GTK (fase 2), instancia única / FIFO (fase 7), muestras de entrenamiento (fase 4).

## Fase 2 — Panel

Ventana always-on-top que no roba el foco; cuadrícula vacía.

### Entregables

- Módulos `grid`, `panel`, `x11`
- `cargo run` abre el panel GTK4; `--headless` arranca sin ventana
- Cuadrícula por defecto 12×2, celdas de 48 px, vacías
- Always-on-top en X11 (`_NET_WM_STATE_ABOVE`)
- `steal_focus = false`: el teclado permanece en la aplicación destino
- Fallo del toolkit: E-ARR-06, salida 4
- IA sigue apagada

### Criterios de aceptación

1. El panel muestra 24 celdas vacías y el estado de la fase 2.
2. La ventana queda encima de otras del mismo monitor.
3. Abrir el panel o hacer clic en la cuadrícula no quita el foco de teclado al destino.
4. `cargo test`, `cargo fmt --check` y `cargo clippy --all-targets -- -D warnings` pasan.

### Fuera de esta fase

Tinta (fase 3), reconocimiento, inyección, FIFO e IBus.

## Fase 3 — Tinta

Captura de puntos, presión, rechazo de hover y toques accidentales.

### Entregables

- Módulos `ink` y `tablet`
- Cada celda guarda trazos con `x`, `y`, presión, inclinación y tiempo
- El ratón pinta si `tablet.allow_mouse`
- El lápiz se lee por GTK si llega como `Pen`; si X11 no lo entrega, por evdev
- Hover no pinta (`ink.hover_draws = false`)
- Toques cortos se descartan (`E-TIN-03`)
- El trazo pertenece a la celda donde empezó
- IA sigue apagada

### Criterios de aceptación

1. Un arrastre de ratón deja tinta visible en la celda de origen.
2. Un clic corto no deja trazo y avisa `E-TIN-03`.
3. Mover el puntero sin botón no pinta.
4. Si hay tableta de lápiz, el panel la abre por evdev y muestra su nombre.
5. `cargo test`, `cargo fmt --check` y `cargo clippy --all-targets -- -D warnings` pasan.

### Fuera de esta fase

Entrenamiento (fase 4), reconocimiento (fase 5), inyección, FIFO e IBus.

## Fase 4 — Entrenamiento

Modo tren, muestras por carácter, guardado atómico y `.bak`.

### Entregables

- Módulo `train` y perfil con muestras (`SCREENWRITER_PROFILE 1`)
- Primer arranque sin perfil abre el modo entrenamiento
- Matriz `es-basic`, incluida `ñ` y `¿`
- Guardar muestra, limpiar, siguiente, reiniciar carácter
- Escritura atómica: temporal, `.bak`, rename
- Confirmar celda vacía: `E-ENT-01`
- IA sigue apagada

### Criterios de aceptación

1. Sin perfil, el panel abre entrenamiento y muestra la matriz de caracteres.
2. Una muestra de `a` queda en `profile` y el contador sube.
3. Un segundo guardado deja el perfil anterior en `profile.bak`.
4. Confirmar sin trazo no escribe y avisa `E-ENT-01`.
5. Al reabrir, el perfil se carga y el panel entra en modo escritura.
6. `cargo test`, `cargo fmt --check` y `cargo clippy --all-targets -- -D warnings` pasan.

### Fuera de esta fase

Reconocimiento (fase 5), inyección, FIFO e IBus.

## Fase 5 — Reconocimiento

Trait `Recognizer`, motor de trazos, candidatos y celdas dudosas.

### Entregables

- Módulo `recognize`: trait `Recognizer` y `StrokeRecognizer`
- Normalización de trazos, remuestreo y emparejamiento independiente del orden
- Motores de puntos clave, distancia media y ángulo medio
- Contexto de letra optativo (`recognize.word_context`)
- Reconocimiento al vencer `grid.recognize_on_pen_up_ms` o al pasar de celda
- Candidatos con clic derecho; celda dudosa si baja la confianza o la fuerza
- Sin perfil entrenado: `E-REC-04` y vuelta a entrenamiento
- IA sigue apagada

### Criterios de aceptación

1. Una `l` entrenada se reconoce al escribir un trazo vertical parecido.
2. Una `o` no se confunde con la `l`.
3. Una `i` de dos trazos no se toma como `l`.
4. El clic derecho abre candidatos y permite elegir otro carácter.
5. Una forma sin coincidencia marca la celda y avisa `E-REC-01`.
6. `cargo test`, `cargo fmt --check` y `cargo clippy --all-targets -- -D warnings` pasan.

### Fuera de esta fase

Inyección (fase 6), FIFO e IBus.

## Fase 6 — Inyección

`TextSink` y Enter en X11, con Unicode (`ñ`, `¿`).

### Entregables

- Módulo `inject`: trait `TextSink` y sinks `xdotool`, `ydotool` y portapapeles
- `inject.mode=auto`: X11 → `xdotool`; si falla, `ydotool`; último recurso, portapapeles
- Botón Enter: arma el texto, reconoce celdas pendientes y envía al destino
- Unicode con `xdotool type`, no con keycodes (`ñ`, `¿`)
- El panel no toma el foco; si lo tiene, se devuelve al destino
- Fallo o envío parcial: se conserva la cuadrícula (`E-ENV-*`)
- Texto vacío: `E-ENV-09`. Campo de clave: confirmación `E-ENV-07`
- IA sigue apagada

### Criterios de aceptación

1. Enter escribe el texto reconocido en una ventana X11 con foco.
2. `ñ` y `¿` llegan enteros al destino.
3. Enter sin texto no envía y avisa `E-ENV-09`.
4. Un envío correcto limpia la cuadrícula; un fallo la conserva.
5. `cargo test`, `cargo fmt --check` y `cargo clippy --all-targets -- -D warnings` pasan.

### Fuera de esta fase

FIFO e instancia única (fase 7), hueco de IA e IBus.

## Fase 7 — Control

Instancia única y FIFO `S`/`H`/`T`.

### Entregables

- Módulo `ipc`: candado de instancia y FIFO
- Segunda instancia: escribe `S`, avisa `E-ARR-05` y sale con 0
- FIFO en `~/.local/share/screenwriter/fifo` (`S` mostrar, `H` ocultar, `T` alternar)
- Comando desconocido: `E-IPC-02`, se ignora
- FIFO imposible: `E-IPC-01`, el panel sigue solo
- Al salir se suelta el candado y se borra el FIFO; si queda uno de un corte anterior, se reutiliza
- IA sigue apagada

### Criterios de aceptación

1. `echo H` / `S` / `T` oculta, muestra y alterna el panel.
2. Una segunda instancia no abre otro panel y deja visible el primero.
3. Un comando raro no cierra el proceso.
4. `cargo test`, `cargo fmt --check` y `cargo clippy --all-targets -- -D warnings` pasan.

### Fuera de esta fase

Hueco de IA (fase 8), Ollama e IBus. La bandeja del sistema queda para más adelante (`E-IPC-03`).

## Fase 8 — Hueco de IA

Trait `AiAssist` con implementación nula. Cierra la fase de producto A.

### Entregables

- Módulo `ai`: trait `AiAssist` y `NullAiAssist`
- Enter arma el texto local y consulta el asistente; el nulo no cambia nada
- Aunque `ai.enabled=true`, esta fase sigue en nulo: no hay HTTP ni Ollama
- El informe de arranque sigue diciendo `IA: apagada`
- IA real (Ollama) queda para la fase 9

### Criterios de aceptación

1. Con la config por defecto, el asistente es `NullAiAssist` y `enabled()` es falso.
2. `suggest` del nulo no propone texto y Enter envía el texto local.
3. Pedir IA en config no abre tráfico a Ollama ni bloquea el arranque.
4. `cargo test`, `cargo fmt --check` y `cargo clippy --all-targets -- -D warnings` pasan.

### Fuera de esta fase

Ollama, modo texto, propuesta visible e IBus.

## Fase 9 — IA optativa

Ollama en modo texto, propuesta visible, degradación a texto local.

### Entregables

- `OllamaAssist` detrás de `AiAssist`
- Arranque: si `ai.enabled` y modo `text`, comprueba Ollama y `llama3.1:8b`
- Enter consulta la IA en un hilo; la UI no se congela
- Propuesta visible; `auto_apply` por defecto falso
- Timeout, Ollama caído o respuesta vacía: se envía el texto local
- Modo `vision` sin modelo: `E-IA-03`; la escritura sigue
- Con IA apagada no hay tráfico a `11434`

### Criterios de aceptación

1. Config por defecto: `IA: apagada` y ninguna llamada a Ollama.
2. Con IA encendida y `llama3.1:8b`, una palabra puede recibir propuesta.
3. Timeout o Ollama caído: Enter envía el texto local.
4. Rechazar la propuesta conserva el texto local.
5. `cargo test`, `cargo fmt --check` y `cargo clippy --all-targets -- -D warnings` pasan.

### Fuera de esta fase

IBus (fase 10) y el modo visión completo.

## Fase 10 — IBus

Motor `screenwriter`, commit y respaldo al panel autónomo.
