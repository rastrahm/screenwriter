# Arquitectura

## Principios

1. El reconocedor local resuelve cada celda.
2. La IA es un asistente enchufable, apagado por defecto.
3. La inyección es un destino enchufable.
4. El perfil se guarda de forma atómica.
5. Un solo proceso dueño del panel.

## Módulos previstos

```text
screenwriter/
  src/
    main.rs
    app.rs              arranque, ciclo, cierre
    config.rs           TOML y validación
    profile.rs          muestras, carga, guardado atómico
    ink/                Point, Stroke, InkCollector
    grid/               Cell, Grid, edición
    recognize/          trait Recognizer, motor de trazos
    train.rs            modo entrenamiento
    ai/                 trait AiAssist, Null, Ollama, External
    inject/             trait TextSink, xdotool, ydotool, clipboard
    focus.rs            recordar destino, no robar foco
    ipc.rs              FIFO y single instance
    ibus/               fase E
    error.rs            códigos E-*
  doc/
```

La fase A puede vivir en un solo crate binario. Si IBus exige un ejecutable aparte (`ibus-engine-screenwriter`), se extrae una biblioteca `screenwriter-core` en la fase E.

## Contratos

### `Recognizer`

Entrada: tinta de una celda + perfil.  
Salida: carácter, confianza 0–100, lista de candidatos.

Debe ser síncrono y breve. El trabajo pesado no bloquea la captura de tinta: se reconoce en el hilo de UI solo si termina en pocos milisegundos; si no, en un worker.

### `AiAssist`

Entrada: texto local y, en modo visión, imagen.  
Salida: sugerencia o error.  
Siempre con timeout. `NullAiAssist` implementa el modo apagado.

### `TextSink`

Entrada: cadena Unicode.  
Salida: éxito, éxito parcial o error.  
No interpreta la cuadrícula.

## Hilos

| Hilo | Trabajo |
|---|---|
| UI | Ventana, celdas, menús |
| Tinta | Eventos de tableta si se leen por evdev |
| Reconocimiento | Motor local si deja de ser trivial |
| IA | HTTP a Ollama o API; cancelable |
| IPC | Lectura del FIFO |

La UI nunca espera a la IA para seguir dibujando.

## Persistencia

| Dato | Ruta |
|---|---|
| Configuración | `~/.config/screenwriter/config.toml` |
| Perfil | `~/.local/share/screenwriter/profile` |
| Respaldo | `~/.local/share/screenwriter/profile.bak` |
| FIFO | `~/.local/share/screenwriter/fifo` |
| Log | stderr o `app.log_file` |

Formato de perfil de la fase A: texto versionado (`SCREENWRITER_PROFILE 1`), un bloque por muestra, puntos enteros. Fácil de inspeccionar y de recuperar a mano.

## UI

Candidato: GTK4 (`gtk4-rs`), sesión GNOME de este PC.

Requisitos de ventana:

- Always on top.
- No aceptar foco de teclado (`steal_focus = false`).
- Celdas dibujadas con Cairo o el equivalente GTK.
- Menú de candidatos por celda.

Si GTK4 impide el “no robar foco” de forma fiable, se reevalúa egui antes de cerrar la fase A. Esa reevaluación no cambia traits ni parámetros.

## Tableta

Orden de preferencia:

1. Eventos del toolkit sobre el dispositivo de lápiz.
2. Lectura evdev de `/dev/input/event*` si el toolkit no entrega presión. Este usuario ya está en el grupo `input`.
3. Ratón.

Hover: no pinta. Contacto: botón de punta o presión por encima de un umbral.

## Relación con CellWriter

Se conserva el modelo mental (cuadrícula, tren, Enter, FIFO). No se enlaza código C ni el perfil binario/texto antiguo, salvo que más adelante se escriba un importador explícito.
