# Fases y criterios de aceptación

## Fase A — panel local

### Entregables

- Binario Rust que abre el panel.
- Modo entrenamiento y perfil atómico.
- Cuadrícula, reconocimiento local, candidatos.
- Enter que inyecta en X11.
- FIFO `S`/`H`/`T`.
- IA presente solo como `NullAiAssist`.

### Aceptación

1. Primer arranque sin perfil abre entrenamiento.
2. Tras entrenar `a`, `e`, `n`, `ñ`, `1`, el usuario escribe esas celdas y ve el carácter.
3. Un candidato alternativo se puede elegir a mano.
4. Enter escribe el texto en un editor X11 con foco, incluidos `ñ` y `¿` si están entrenados y en el juego.
5. Cerrar y abrir conserva el entrenamiento.
6. Matar el proceso a mitad de guardado no deja el perfil vacío si existía `.bak`.
7. Con Ollama detenido, el programa escribe igual.
8. Una segunda instancia no abre un segundo panel.

## Fase D — IA optativa

### Entregables

- Interruptor `ai.enabled`.
- Modo `text` contra Ollama.
- Propuesta visible; `auto_apply` por defecto falso.
- Degradación a texto local ante cualquier E-IA-*.

### Aceptación

1. Con IA apagada, no hay tráfico a `11434`.
2. Con IA encendida y `llama3.1:8b`, una palabra local puede recibir propuesta.
3. Timeout o Ollama caído: Enter envía el texto local.
4. Rechazar la propuesta conserva el texto local.
5. Encender modo `vision` sin modelo muestra E-IA-03 y no bloquea la escritura.

El modo `vision` puede llegar en un incremento posterior de D; el mínimo es el modo `text`.

## Fase E — IBus

### Entregables

- Motor `screenwriter` registrado en IBus.
- Commit / preedit.
- Fallback al panel autónomo.

### Aceptación

1. Con el motor seleccionado, el texto confirmado aparece en un cliente IBus.
2. Sin IBus, el panel autónomo sigue inyectando.
3. No hay texto duplicado al cambiar de modo.
4. La IA, si está activa, sigue siendo optativa y degradable.

## Orden de implementación

El desglose de código está en [14-fases-implementacion.md](14-fases-implementacion.md):

0. Instalación de Rust
1. Config, errores, perfil vacío.
2. Ventana y cuadrícula sin reconocer.
3. Tinta.
4. Entrenamiento y persistencia.
5. Reconocedor de trazos.
6. Inyección X11.
7. FIFO e instancia única.
8. Hueco `AiAssist`.
9. Fase D.
10. Fase E.
