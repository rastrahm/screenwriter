# Inyección de texto

CellWriter enviaba teclas con `XTestFakeKeyEvent`. Eso ata el programa a X11 y falla en Wayland. ScreenWriter separa el armado del texto del destino.

## Destinos

| Sink | Sesión | Mecanismo | Unicode (`ñ`, `¿`) |
|---|---|---|---|
| `XdoToolSink` | X11 | `xdotool type` | sí, si se usa `type` y no keycodes |
| `YdoToolSink` | X11 / Wayland | uinput | depende del layout; preferir pegado si falla |
| `ClipboardSink` | ambas | copiar + pegar + restaurar | sí |
| `IbusSink` | ambas, fase E | commit IBus | sí |

## Elección automática

Ver `inject.mode = auto` en [02-parametros.md](02-parametros.md).

## Foco

El panel se declara always-on-top y **no** toma el foco. Antes de inyectar, `FocusTracker` comprueba que exista un destino distinto del propio panel.

Si el destino es el propio ScreenWriter, no se inyecta (E-ENV-01 / E-ENV-02).

## Campos de contraseña

La detección es heurística e incompleta. Si hay indicios, y `inject.refuse_password_hints = true`, se pide confirmación (E-ENV-07). El usuario puede desactivar esa guarda.

## Fallos

Cualquier fallo conserva la cuadrícula. Un envío parcial no limpia (E-ENV-11). El detalle está en el catálogo E-ENV-*.

## Fase E

Con IBus activo, el sink autónomo no se usa para el mismo texto. Evita duplicados (E-IB-05).
