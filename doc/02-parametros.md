# Parámetros fijados

Los valores viven en `~/.config/screenwriter/config.toml`. Un parámetro ausente toma el valor por defecto de esta tabla. Un valor fuera de rango se rechaza y se usa el defecto, con aviso en el log.

La IA permanece apagada mientras el usuario no la active.

## Aplicación

| Parámetro | Defecto | Rango / valores | Notas |
|---|---|---|---|
| `app.language` | `es` | `es`, `en` | Idioma de la UI y de la corrección |
| `app.single_instance` | `true` | bool | Segunda instancia muestra la primera y sale |
| `app.log_level` | `info` | `error`, `warn`, `info`, `debug`, `trace` | |
| `app.log_file` | vacío | ruta | Vacío = stderr |
| `app.start_hidden` | `false` | bool | Arranca solo con icono / FIFO |
| `app.profile_path` | `~/.local/share/screenwriter/profile` | ruta | Perfil de entrenamiento |

## Ventana

| Parámetro | Defecto | Rango / valores | Notas |
|---|---|---|---|
| `window.always_on_top` | `true` | bool | Como CellWriter |
| `window.steal_focus` | `false` | bool | Debe permanecer `false` para inyectar bien |
| `window.dock` | `bottom` | `none`, `top`, `bottom` | |
| `window.opacity_idle` | `1.0` | `0.3`–`1.0` | Reservado; fase A usa `1.0` |
| `window.x` / `window.y` | `-1` | píxeles o `-1` | `-1` = posición del gestor |
| `window.remember_geometry` | `true` | bool | |

## Cuadrícula

| Parámetro | Defecto | Rango / valores | Notas |
|---|---|---|---|
| `grid.rows` | `2` | `1`–`6` | |
| `grid.cols` | `12` | `4`–`32` | |
| `grid.cell_size` | `48` | `32`–`96` | Píxeles |
| `grid.line_width` | `2.5` | `1.0`–`8.0` | Grosor base del trazo |
| `grid.pressure_width` | `true` | bool | Usa `ABS_PRESSURE` si existe |
| `grid.advance_on_leave` | `true` | bool | Reconoce al pasar a otra celda |
| `grid.recognize_on_pen_up_ms` | `280` | `80`–`1500` | Espera tras levantar el lápiz si la celda sigue activa |

## Tinta y tableta

| Parámetro | Defecto | Rango / valores | Notas |
|---|---|---|---|
| `ink.min_stroke_points` | `3` | `2`–`20` | Menos puntos = toque accidental |
| `ink.min_stroke_length_px` | `6` | `2`–`40` | |
| `ink.max_strokes_per_cell` | `8` | `1`–`16` | `á`, `ñ`, `i`, `t` necesitan varios |
| `ink.max_points_per_stroke` | `512` | `64`–`2048` | |
| `ink.hover_draws` | `false` | bool | El hover de la tableta no pinta |
| `ink.palm_reject` | `true` | bool | Ignora toques anchos si hay lápiz |
| `tablet.prefer_pen` | `true` | bool | Prioriza dispositivo con presión |
| `tablet.allow_mouse` | `true` | bool | Respaldo sin tableta |

## Reconocimiento local

| Parámetro | Defecto | Rango / valores | Notas |
|---|---|---|---|
| `recognize.backend` | `strokes` | `strokes` | Fase A. Más adelante: `cnn` |
| `recognize.samples_max` | `5` | `1`–`20` | Muestras por carácter, como CellWriter |
| `recognize.candidates` | `5` | `2`–`10` | Alternativas en el menú |
| `recognize.low_confidence` | `55` | `1`–`99` | Por debajo, la celda se marca dudosa |
| `recognize.min_strength` | `12` | `0`–`50` | Diferencia mínima 1.º − 2.º |
| `recognize.ignore_stroke_count` | `false` | bool | Si es `true`, compara aunque cambie el número de trazos |
| `recognize.word_context` | `true` | bool | Motor de frecuencia de palabra |
| `recognize.charset` | `es-basic` | ver abajo | |

### Juego de caracteres `es-basic`

- Letras: `a`–`z`, `A`–`Z`
- Español: `áéíóúüñÁÉÍÓÚÜÑ`
- Dígitos: `0`–`9`
- Puntuación: `.,;:¿?¡!'"-_/\\()[]{}@#&+=%*`
- Espacio: celda vacía confirmada o tecla espacio del panel

Cada carácter del juego debe poder entrenarse. Un carácter sin muestras no se propone.

## Entrenamiento

| Parámetro | Defecto | Rango / valores | Notas |
|---|---|---|---|
| `train.required_on_first_run` | `true` | bool | Sin perfil, abre entrenamiento |
| `train.min_samples_per_char` | `1` | `1`–`5` | |
| `train.autosave` | `true` | bool | Guarda al salir del modo tren |
| `train.backup_on_save` | `true` | bool | Escritura atómica + `.bak` |

## Inyección de texto

| Parámetro | Defecto | Rango / valores | Notas |
|---|---|---|---|
| `inject.mode` | `auto` | `auto`, `xdotool`, `ydotool`, `clipboard`, `ibus` | `ibus` se usa en fase E |
| `inject.trailing_space` | `false` | bool | |
| `inject.restore_clipboard` | `true` | bool | Si el modo usa el portapapeles |
| `inject.delay_ms` | `20` | `0`–`200` | Pausa antes de teclear |
| `inject.refuse_password_hints` | `true` | bool | Si el destino parece campo de clave, pide confirmación |

`auto` elige:

1. `ibus` si el motor IBus de ScreenWriter está activo (fase E).
2. `xdotool` si `XDG_SESSION_TYPE=x11`.
3. `ydotool` si hay `/dev/uinput` usable.
4. `clipboard` como último recurso, avisando al usuario.

## IA (optativa)

| Parámetro | Defecto | Rango / valores | Notas |
|---|---|---|---|
| `ai.enabled` | `false` | bool | Interruptor maestro |
| `ai.mode` | `off` | `off`, `text`, `vision` | Si `enabled=false`, se trata como `off` |
| `ai.provider` | `ollama` | `none`, `ollama`, `external` | |
| `ai.auto_apply` | `false` | bool | `false` = el usuario acepta la sugerencia |
| `ai.trigger` | `word` | `word`, `enter`, `manual` | |
| `ai.timeout_ms` | `4000` | `500`–`20000` | |
| `ai.ollama_url` | `http://127.0.0.1:11434` | URL | |
| `ai.text_model` | `llama3.1:8b` | nombre Ollama | Ya presente en este PC |
| `ai.vision_model` | `qwen3-vl:4b` | nombre Ollama | Hay que descargarlo; no está instalado |
| `ai.external_url` | vacío | URL | Solo modo `external` |
| `ai.external_model` | vacío | texto | |
| `ai.external_api_key_env` | `SCREENWRITER_AI_KEY` | nombre de variable | La clave no se guarda en el TOML |
| `ai.max_chars` | `240` | `16`–`2000` | Tope del texto enviado al corrector |
| `ai.only_if_low_confidence` | `false` | bool | Si es `true`, solo corrige cuando hubo celdas dudosas |

## Control externo

| Parámetro | Defecto | Notas |
|---|---|---|
| `ipc.fifo_path` | `~/.local/share/screenwriter/fifo` | Compatible en espíritu con CellWriter: `S` mostrar, `H` ocultar, `T` alternar |
| `ipc.enabled` | `true` | |

## IBus (fase E)

| Parámetro | Defecto | Notas |
|---|---|---|
| `ibus.enabled` | `false` | Pasa a `true` al instalar el motor |
| `ibus.engine_name` | `screenwriter` | |
| `ibus.standalone_fallback` | `true` | Si IBus no está, usa el panel e inyección directa |

## Archivos de ejemplo

Cuando exista el binario, el primer arranque escribirá un `config.toml` con estos defectos. Hasta entonces, esta tabla es la fuente de verdad.
