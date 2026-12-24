# Casos de uso

Cada caso indica actor, precondiciones, flujo principal, errores posibles y resultado esperado.

Actores:

- **Usuario**: escribe con lápiz, ratón o teclas del panel.
- **Sistema**: ScreenWriter.
- **Destino**: aplicación con foco (editor, terminal, navegador).
- **Ollama / API**: solo si la IA está activa.
- **IBus**: solo en fase E.

---

## CU-01 Arrancar por primera vez

**Precondiciones:** no existe perfil.

**Flujo:** el sistema crea directorios, escribe configuración por defecto y abre el modo entrenamiento.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-ARR-01 | No hay `DISPLAY` ni sesión gráfica | Sale con código 2 y mensaje claro |
| E-ARR-02 | No se puede crear `~/.config/screenwriter` o `~/.local/share/screenwriter` | Sale con código 3; no arranca a medias |
| E-ARR-03 | Disco lleno al escribir configuración | Aviso; usa defectos en memoria; no finge haber guardado |
| E-ARR-04 | `config.toml` ilegible | Renombra a `config.toml.bad`, carga defectos, avisa |
| E-ARR-05 | Ya hay una instancia | Activa la existente (FIFO `S`) y sale con 0 |
| E-ARR-06 | El toolkit gráfico no inicia | Sale con código 4 |

**Resultado:** el usuario ve la matriz de caracteres a entrenar.

---

## CU-02 Arrancar con perfil existente

**Flujo:** carga perfil, valida muestras y abre la cuadrícula de escritura.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-PER-01 | Perfil ausente a mitad de vida | Trata como primer arranque |
| E-PER-02 | Perfil truncado o corrupto | Intenta `.bak`; si también falla, ofrece reentrenar |
| E-PER-03 | Perfil de versión futura | No lo pisa; abre solo lectura o pide exportar |
| E-PER-04 | Muestras de un carácter ilegibles | Descarta esas muestras; el carácter queda sin entrenar |
| E-PER-05 | Permiso denegado al leer | Aviso y modo entrenamiento en memoria, sin guardar |

---

## CU-03 Entrenar un carácter

**Flujo:** el usuario elige un carácter, dibuja una o más muestras y confirma. El sistema guarda.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-ENT-01 | Celda vacía al confirmar | No guarda; pide un trazo |
| E-ENT-02 | Trazo demasiado corto | Descarta el trazo; no cuenta como muestra |
| E-ENT-03 | Más trazos que `ink.max_strokes_per_cell` | Ignora trazos extra y avisa |
| E-ENT-04 | Guardado falla | Conserva muestras en memoria; reintenta; no borra el perfil anterior |
| E-ENT-05 | El usuario cierra a mitad | Pregunta si guarda lo ya confirmado |
| E-ENT-06 | Carácter fuera del juego activo | No entra en la matriz |

---

## CU-04 Reentrenar o borrar un carácter

**Flujo:** desde entrenamiento, el usuario reinicia un carácter y aporta muestras nuevas.

**Errores:** E-ENT-01 a E-ENT-05. Además:

| ID | Error | Recuperación |
|---|---|---|
| E-ENT-07 | Borrar el último carácter entrenado de una letra muy usada | Pide confirmación |

---

## CU-05 Escribir un carácter en una celda

**Precondiciones:** hay al menos un carácter entrenado; modo escritura.

**Flujo:** el lápiz baja, se capturan puntos (x, y, presión, tiempo), el lápiz sube. Al cambiar de celda o al vencer `grid.recognize_on_pen_up_ms`, el reconocedor propone un carácter y candidatos.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-TIN-01 | Tableta desconectada a mitad | Pasa a ratón si `tablet.allow_mouse`; si no, pausa y avisa |
| E-TIN-02 | Hover de la tableta | No pinta (`ink.hover_draws = false`) |
| E-TIN-03 | Toque accidental / palma | Descarta por longitud, puntos o `palm_reject` |
| E-TIN-04 | Trazo fuera de la celda | Recorta a la celda activa; no escribe en la vecina |
| E-TIN-05 | El trazo cruza dos celdas | Pertenece a la celda donde empezó |
| E-TIN-06 | Demasiados puntos | Submuestrea; no aborta el trazo |
| E-TIN-07 | Caracteres de varios trazos (`á`, `ñ`, `i`, `t`, `=`) | Espera el timeout de lápiz arriba antes de reconocer |
| E-TIN-08 | El usuario escribe mientras se reconoce | Encola el trazo; no pierde tinta |
| E-TIN-09 | Presión ausente | Dibuja con `grid.line_width` fijo |
| E-TIN-10 | Coordenadas invertidas o tableta rotada | Usa la matriz de calibración del sistema; si falla, modo ratón |

---

## CU-06 Reconocer con confianza alta

**Flujo:** el primer candidato supera `recognize.low_confidence` y `recognize.min_strength`. La celda muestra el carácter.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-REC-01 | Ningún carácter entrenado coincide | Deja la celda vacía y marcada; abre candidatos si hay alguno débil |
| E-REC-02 | Empate entre dos caracteres | Marca dudosa; muestra ambos |
| E-REC-03 | El reconocedor entra en pánico o tarda de más | Cancela, marca error de celda, no cierra el programa |
| E-REC-04 | Juego de caracteres vacío | Impide escribir; manda a entrenamiento |

---

## CU-07 Reconocer con confianza baja

**Flujo:** la celda se marca. El usuario abre candidatos (clic derecho o botón) y elige.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-REC-05 | El usuario ignora la marca | Al enviar, se usa el primer candidato y se avisa cuántas celdas dudosas había |
| E-REC-06 | Candidato elegido ya no está en el juego | Recalcula la lista |

---

## CU-08 Corregir un carácter ya reconocido

**Flujo:** el usuario elige otro candidato o borra la celda y reescribe.

**Errores:** E-TIN-* y E-REC-*. La corrección manual alimenta el perfil solo si `train` implícito está activo (fase A: no reentrena solo; el usuario entra a entrenar).

---

## CU-09 Editar la línea: borrar, espacio, desplazar

**Flujo:** Backspace borra la celda actual o la anterior. Espacio avanza. Las flechas mueven el cursor de celda.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-EDI-01 | Backspace en la primera celda vacía | No hace nada |
| E-EDI-02 | La línea está llena | Avanza a la fila siguiente; si no hay más filas, desplaza o pide Enter |
| E-EDI-03 | Deshacer sin historial | No hace nada |

---

## CU-10 Enviar texto al destino (Enter)

**Precondiciones:** hay texto reconocido; el panel no tiene el foco de teclado del destino.

**Flujo:** se arma la cadena, se inyecta y se limpia la cuadrícula.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-ENV-01 | No hay ventana destino | No inyecta; conserva el texto; avisa |
| E-ENV-02 | El panel robó el foco | Recupera el foco anterior si el sistema lo permite; si no, avisa |
| E-ENV-03 | `xdotool` ausente o falla | Prueba el siguiente modo de `inject.mode=auto` |
| E-ENV-04 | `ydotool` sin `/dev/uinput` o sin demonio | Igual que E-ENV-03 |
| E-ENV-05 | Sesión Wayland con inyección X11 | Detecta la sesión y no usa XTest; pasa a ydotool o portapapeles |
| E-ENV-06 | Caracteres que el layout de teclado no produce (`ñ`, `¿`) | Usa inyección Unicode (keysym / `xdotool type` / pegado), no keycodes crudos |
| E-ENV-07 | Campo de contraseña detectado | Si `inject.refuse_password_hints`, pide confirmación |
| E-ENV-08 | Portapapeles ocupado o restauración fallida | Avisa; el texto ya pudo pegarse |
| E-ENV-09 | Texto vacío | No inyecta |
| E-ENV-10 | Destino no acepta pegado ni teclas sintéticas | Conserva texto; ofrece copiar al portapapeles |
| E-ENV-11 | Inyección a medias (se cortó la cadena) | Informa cuántos caracteres salieron; no borra la cuadrícula |

---

## CU-11 Usar el programa sin tableta

**Flujo:** el ratón dibuja. El reconocimiento local sigue igual.

**Errores:** E-TIN-03 (clic tembloroso). Precisión menor; no es un fallo.

---

## CU-12 Tableta reconectada

**Flujo:** el sistema detecta el dispositivo y vuelve a preferir el lápiz.

**Errores:** E-TIN-01, E-TIN-10. Si el nodo `/dev/input/event*` cambia, se reabre.

---

## CU-13 Mostrar, ocultar y alternar el panel

**Flujo:** icono, atajo o FIFO (`S`/`H`/`T`).

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-IPC-01 | FIFO no se puede crear | Sigue sin IPC; la UI basta |
| E-IPC-02 | Comando FIFO desconocido | Lo ignora y registra |
| E-IPC-03 | Icono de bandeja no disponible en GNOME | El panel se abre desde el lanzador; no bloquea |

---

## CU-14 Cambiar configuración

**Flujo:** el usuario edita tamaño de celda, filas, umbrales o IA. Se aplica en caliente si es seguro.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-CFG-01 | Valor fuera de rango | Rechaza el campo; conserva el anterior |
| E-CFG-02 | Cambio de `grid.rows/cols` con texto pendiente | Pide enviar o descartar |
| E-CFG-03 | No se puede escribir `config.toml` | Aplica en memoria; avisa que no persistió |

---

## CU-15 Activar la IA (fase D)

**Precondiciones:** el usuario pone `ai.enabled = true`.

**Flujo:** el sistema comprueba proveedor y modelo. Si todo está bien, el indicador de IA pasa a activo.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-IA-01 | Ollama no escucha | Deja IA inactiva; el modo local sigue |
| E-IA-02 | Modelo de texto no instalado | Indica el nombre; no descarga sin permiso |
| E-IA-03 | Modo `vision` sin modelo de visión | Igual que E-IA-02 |
| E-IA-04 | URL externa vacía o clave ausente | No activa `external` |
| E-IA-05 | GPU sin memoria | Ollama puede caer a CPU o fallar; se trata como E-IA-07 |

---

## CU-16 Corregir una palabra con IA

**Precondiciones:** IA activa; hay una palabra local.

**Flujo:** se envía el texto local. La IA devuelve una propuesta. Si `ai.auto_apply` es falso, el usuario acepta o rechaza.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-IA-06 | Timeout | Conserva texto local |
| E-IA-07 | Error HTTP o modelo caído | Conserva texto local; marca IA degradada |
| E-IA-08 | Respuesta vacía | Conserva texto local |
| E-IA-09 | La IA añade o quita palabras | Se muestra como propuesta; no se aplica sola si `auto_apply` es falso |
| E-IA-10 | La IA cambia el significado | El usuario rechaza |
| E-IA-11 | Texto más largo que `ai.max_chars` | Se parte por palabras o se omite la IA en ese envío |
| E-IA-12 | El usuario desactiva la IA a mitad | Cancela la petición en curso |
| E-IA-13 | Red caída en proveedor externo | Conserva texto local |
| E-IA-14 | Límite de tasa del proveedor | Conserva texto local; espera el siguiente disparo |

---

## CU-17 Revisar una celda dudosa con visión (fase D, modo `vision`)

**Flujo:** se rasteriza la celda y se pide el carácter al modelo de visión. El resultado entra como candidato extra.

**Errores:** E-IA-01 a E-IA-08. Además:

| ID | Error | Recuperación |
|---|---|---|
| E-IA-15 | Imagen vacía | No llama al modelo |
| E-IA-16 | El modelo devuelve más de un carácter | Toma el primero solo si es un único grafema; si no, descarta |
| E-IA-17 | Confusión `0/O`, `1/l`, `5/S` | El usuario elige entre local y visión |

---

## CU-18 Trabajar con la IA apagada

**Flujo:** todos los casos CU-01 a CU-14 funcionan. Ninguna llamada de red.

**Errores:** ninguno específico de IA. Este es el modo por defecto.

---

## CU-19 Fallo de IA durante un envío

**Flujo:** el usuario pulsa Enter con IA activa. La corrección falla. Se envía el texto local.

**Resultado:** el destino recibe el texto local. El log guarda E-IA-06 o E-IA-07.

---

## CU-20 Usar el motor IBus (fase E)

**Precondiciones:** IBus en ejecución; motor `screenwriter` seleccionado.

**Flujo:** el usuario escribe en el panel IBus. Al confirmar, IBus hace commit en el cliente.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-IB-01 | IBus no está en ejecución | Si `ibus.standalone_fallback`, abre el panel autónomo |
| E-IB-02 | Motor no registrado | Mensaje de instalación; no deja el escritorio sin teclado |
| E-IB-03 | El cliente no acepta commit | Conserva el preedit; avisa |
| E-IB-04 | Cambio de foco a mitad de palabra | Cancela o confirma según política IBus; no duplica texto |
| E-IB-05 | Preedit y panel autónomo activos a la vez | Un solo dueño del texto; el otro se oculta |

---

## CU-21 Cerrar el programa

**Flujo:** guarda perfil y configuración, borra o deja el FIFO, sale.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-CIE-01 | Guardado de perfil falla | Reintenta; si falla, deja `.bak` intacto y avisa antes de salir |
| E-CIE-02 | Hay texto sin enviar | Pregunta: enviar, descartar o cancelar el cierre |
| E-CIE-03 | Señal `SIGTERM` | Guardado de emergencia; sale |

---

## CU-22 Recuperar un perfil dañado

**Flujo:** el arranque detecta E-PER-02, carga `.bak` y avisa.

**Errores:** si `.bak` también falla, ofrece exportar el archivo roto y reentrenar.

---

## CU-23 Escribir en una terminal o en un atajo de teclado

**Flujo:** la inyección envía caracteres. En terminal, Enter del panel no debe mandar un salto extra salvo que el usuario lo pida.

**Errores:** E-ENV-06, E-ENV-10. En terminales que ignoran pegado, se usa tecleo Unicode.

---

## CU-24 Varios monitores o escala HiDPI

**Flujo:** la cuadrícula usa píxeles lógicos del toolkit. La tableta se mapea al monitor donde está el panel.

**Errores:**

| ID | Error | Recuperación |
|---|---|---|
| E-UI-01 | El panel queda fuera de pantalla al cambiar monitores | Recoloca al monitor primario |
| E-UI-02 | Escala 200 % y celdas demasiado chicas | Respeta `grid.cell_size` mínimo |
| E-UI-03 | Dock inferior tapado por la barra de GNOME | Recalcula el strut o pasa a `dock=none` |

---

## Mapa de cobertura

| Área | Casos |
|---|---|
| Arranque y perfil | CU-01, CU-02, CU-22 |
| Entrenamiento | CU-03, CU-04 |
| Tinta y reconocimiento | CU-05 a CU-08, CU-11, CU-12 |
| Edición y envío | CU-09, CU-10, CU-23 |
| UI y control | CU-13, CU-14, CU-24 |
| IA optativa | CU-15 a CU-19 |
| IBus | CU-20 |
| Cierre | CU-21 |
