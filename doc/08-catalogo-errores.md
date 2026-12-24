# Catálogo de errores

Códigos estables para log y mensajes. El detalle de cada caso de uso está en [03-casos-de-uso.md](03-casos-de-uso.md).

Severidad:

- **fatal**: el proceso no puede seguir.
- **degrada**: sigue en un modo más pobre.
- **celda**: afecta una celda o un envío.
- **aviso**: informativo.

## Arranque

| Código | Severidad | Situación | Acción |
|---|---|---|---|
| E-ARR-01 | fatal | Sin sesión gráfica | Salir 2 |
| E-ARR-02 | fatal | No se pueden crear directorios | Salir 3 |
| E-ARR-03 | degrada | Disco lleno al crear config | Defectos en memoria |
| E-ARR-04 | degrada | Config corrupta | `config.toml.bad` + defectos |
| E-ARR-05 | aviso | Segunda instancia | Activar la primera, salir 0 |
| E-ARR-06 | fatal | Toolkit gráfico no inicia | Salir 4 |

## Perfil

| Código | Severidad | Situación | Acción |
|---|---|---|---|
| E-PER-01 | degrada | Perfil ausente | Primer arranque / tren |
| E-PER-02 | degrada | Perfil corrupto | Intentar `.bak` |
| E-PER-03 | degrada | Versión futura | No pisar el archivo |
| E-PER-04 | celda | Muestras ilegibles de un carácter | Descartar esas muestras |
| E-PER-05 | degrada | Sin permiso de lectura | Tren en memoria |

## Entrenamiento

| Código | Severidad | Situación | Acción |
|---|---|---|---|
| E-ENT-01 | celda | Confirmar celda vacía | Pedir trazo |
| E-ENT-02 | celda | Trazo corto | Descartar |
| E-ENT-03 | aviso | Tope de trazos | Ignorar extra |
| E-ENT-04 | degrada | Guardado fallido | Memoria + reintento |
| E-ENT-05 | aviso | Cierre a mitad | Preguntar |
| E-ENT-06 | aviso | Carácter fuera de juego | No mostrar |
| E-ENT-07 | aviso | Borrar carácter muy usado | Confirmar |

## Tinta

| Código | Severidad | Situación | Acción |
|---|---|---|---|
| E-TIN-01 | degrada | Tableta desconectada | Ratón o pausa |
| E-TIN-02 | aviso | Hover | No pintar |
| E-TIN-03 | celda | Toque accidental | Descartar |
| E-TIN-04 | celda | Trazo fuera de celda | Recortar |
| E-TIN-05 | celda | Trazo cruza celdas | Celda de origen |
| E-TIN-06 | aviso | Demasiados puntos | Submuestrear |
| E-TIN-07 | aviso | Carácter multitrazos | Esperar timeout |
| E-TIN-08 | aviso | Tinta durante reconocimiento | Encolar |
| E-TIN-09 | aviso | Sin presión | Grosor fijo |
| E-TIN-10 | degrada | Calibración / rotación | Matriz del sistema o ratón |

## Reconocimiento

| Código | Severidad | Situación | Acción |
|---|---|---|---|
| E-REC-01 | celda | Sin coincidencia | Celda marcada |
| E-REC-02 | celda | Empate | Dudosa + candidatos |
| E-REC-03 | celda | Motor falló o tardó | Cancelar celda |
| E-REC-04 | degrada | Juego vacío | Ir a tren |
| E-REC-05 | aviso | Dudosas ignoradas | Enviar 1.º candidato |
| E-REC-06 | celda | Candidato fuera de juego | Recalcular |

## Edición

| Código | Severidad | Situación | Acción |
|---|---|---|---|
| E-EDI-01 | aviso | Backspace al inicio | Nada |
| E-EDI-02 | aviso | Línea llena | Siguiente fila o Enter |
| E-EDI-03 | aviso | Deshacer vacío | Nada |

## Envío

| Código | Severidad | Situación | Acción |
|---|---|---|---|
| E-ENV-01 | celda | Sin destino | Conservar texto |
| E-ENV-02 | degrada | Panel robó el foco | Restaurar o avisar |
| E-ENV-03 | degrada | xdotool falla | Siguiente sink |
| E-ENV-04 | degrada | ydotool / uinput falla | Siguiente sink |
| E-ENV-05 | degrada | Wayland + vía X11 | No usar XTest |
| E-ENV-06 | celda | Layout sin `ñ`/`¿` | Inyección Unicode |
| E-ENV-07 | aviso | Posible campo de clave | Confirmar |
| E-ENV-08 | aviso | Portapapeles | Avisar |
| E-ENV-09 | aviso | Texto vacío | No enviar |
| E-ENV-10 | celda | Destino sordo | Ofrecer copiar |
| E-ENV-11 | celda | Envío parcial | No limpiar cuadrícula |

## Configuración e IPC

| Código | Severidad | Situación | Acción |
|---|---|---|---|
| E-CFG-01 | aviso | Valor fuera de rango | Conservar anterior |
| E-CFG-02 | aviso | Rejilla cambia con texto | Enviar o descartar |
| E-CFG-03 | degrada | Config no persistió | Seguir en memoria |
| E-IPC-01 | degrada | FIFO imposible | UI sola |
| E-IPC-02 | aviso | Comando FIFO raro | Ignorar |
| E-IPC-03 | aviso | Sin bandeja | Lanzador |

## IA

| Código | Severidad | Situación | Acción |
|---|---|---|---|
| E-IA-01 | degrada | Ollama caído | Modo local |
| E-IA-02 | degrada | Falta modelo de texto | Avisar; no descargar solo |
| E-IA-03 | degrada | Falta modelo de visión | Igual |
| E-IA-04 | degrada | Externo incompleto | No activar |
| E-IA-05 | degrada | GPU sin memoria | Tratar como fallo de IA |
| E-IA-06 | celda | Timeout | Texto local |
| E-IA-07 | celda | HTTP / modelo | Texto local |
| E-IA-08 | celda | Respuesta vacía | Texto local |
| E-IA-09 | aviso | IA altera longitud | Propuesta visible |
| E-IA-10 | aviso | IA cambia sentido | Usuario rechaza |
| E-IA-11 | aviso | Texto largo | Partir u omitir IA |
| E-IA-12 | aviso | IA apagada a mitad | Cancelar |
| E-IA-13 | celda | Red externa caída | Texto local |
| E-IA-14 | celda | Rate limit | Texto local |
| E-IA-15 | celda | Imagen vacía | No llamar |
| E-IA-16 | celda | Visión devuelve varios chars | Descartar si no es un grafema |
| E-IA-17 | celda | Confusión 0/O 1/l | Usuario elige |

## IBus

| Código | Severidad | Situación | Acción |
|---|---|---|---|
| E-IB-01 | degrada | IBus ausente | Panel autónomo si fallback |
| E-IB-02 | degrada | Motor no registrado | Mensaje de instalación |
| E-IB-03 | celda | Commit rechazado | Conservar preedit |
| E-IB-04 | aviso | Cambio de foco | Política IBus; no duplicar |
| E-IB-05 | degrada | Doble dueño del texto | Un solo modo visible |

## Cierre e UI

| Código | Severidad | Situación | Acción |
|---|---|---|---|
| E-CIE-01 | degrada | Perfil no guardó | Avisar; `.bak` |
| E-CIE-02 | aviso | Texto pendiente | Preguntar |
| E-CIE-03 | aviso | SIGTERM | Guardado de emergencia |
| E-UI-01 | aviso | Panel fuera de pantalla | Recolocar |
| E-UI-02 | aviso | HiDPI / celda mínima | Respetar mínimo |
| E-UI-03 | aviso | Dock tapado | Recalcular o undock |

## Códigos de salida del proceso

| Código | Significado |
|---|---|
| 0 | Cierre normal o segunda instancia atendida |
| 2 | Sin sesión gráfica |
| 3 | Directorios de usuario imposibles |
| 4 | UI no inicia |
| 5 | Error interno no recuperable |
