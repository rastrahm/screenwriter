# Decisiones

Registro de lo acordado el 24 de diciembre de 2026.

| ID | Decisión | Motivo |
|---|---|---|
| D1 | Reimplementar en Rust, sin portar el C de CellWriter | CellWriter está abandonado, depende de GTK2 y XTest, y Debian/Ubuntu lo retiraron |
| D2 | Ruta A → D → E | Primero un panel usable; después IA optativa; al final IBus |
| D3 | La IA es optativa y apagada por defecto | El usuario lo pidió de forma explícita; además Ollama en este PC no tiene modelo de visión |
| D4 | El motor de la fase A es local por trazos entrenados | CellWriter reconocía en ~21 ms; un VLM tarda segundos por imagen |
| D5 | Trait `Recognizer` y trait `AiAssist` | Permite cambiar motor y proveedor sin tocar la cuadrícula |
| D6 | Trait `TextSink` | X11, Wayland, portapapeles e IBus son destinos distintos |
| D7 | El panel no roba el foco | Si el panel toma el foco, el texto no llega a la aplicación destino |
| D8 | Español y signos `¿¡` en el juego base | El uso previsto es escritura en español |
| D9 | Perfil con guardado atómico y respaldo | CellWriter tenía reportes de entrenamiento perdido |
| D10 | Fase C (lienzo libre) fuera de esta ruta | El usuario eligió A-D-E |
| D11 | Primera prueba en X11 | Este PC está en sesión X11 GNOME |
| D12 | Documentación primero | Esta entrega fija ruta, parámetros, casos y diagramas antes de escribir código |
| D13 | Secretos solo por variable de entorno | Evita claves en el repositorio |
| D14 | `Cargo.lock` se versiona | Es una aplicación binaria |

## Pendiente de confirmación (no bloquea la fase A)

- Nombre visible del programa: se usa **ScreenWriter** por el nombre del workspace.
- Licencia definitiva al publicar.
- Toolkit de UI: GTK4 es el candidato por integración GNOME; egui queda como alternativa si GTK4 complica el “no robar foco”.
- Si el modo `vision` de la fase D se implementa en la primera entrega de D o se deja para un incremento posterior. El modo `text` es el mínimo de D.
