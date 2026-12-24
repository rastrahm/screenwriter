# Ruta a seguir: A → D → E

Este documento fija el camino derivado de la conversación del 24 de diciembre de 2026.

## Objetivo

Construir en Rust un programa similar a CellWriter:

- Entrada con lápiz o tableta.
- Reconocimiento de escritura.
- Envío del texto a la aplicación activa.
- IA disponible como ayuda, nunca como requisito.

## Ruta elegida

```text
Fase A  CellWriter moderno
   │    cuadrícula, entrenamiento local, reconocimiento en milisegundos,
   │    candidatos, Enter, inyección de texto
   ▼
Fase D  Híbrida, IA optativa
   │    el reconocedor local sigue siendo el motor;
   │    si el usuario activa la IA, se corrige la palabra o la línea
   ▼
Fase E  Motor IBus
        el mismo núcleo se ofrece como método de entrada del escritorio
```

La fase C (lienzo libre + OCR de línea) queda **fuera de esta ruta**. Puede retomarse más adelante como modo extra, sin bloquear A, D ni E.

## Fase A — CellWriter moderno

### Qué se copia de CellWriter

- Ventana siempre encima, que **no roba el foco**.
- Cuadrícula: un carácter por celda.
- Reconocimiento al pasar a la celda siguiente o al levantar el lápiz.
- Lista de candidatos si el resultado es dudoso.
- Botón Enter para enviar el texto.
- Modo entrenamiento por usuario.
- Perfil persistente en disco.
- Control externo mínimo (mostrar / ocultar / alternar).

### Qué se rehace

- Código C + GTK2 + XTest.
- Inyección atada a X11.
- Dependencia de un único motor de trazos.
- Perfil frágil (CellWriter tenía reportes de entrenamiento olvidado).

### Motor de la fase A

Reconocedor local por **muestras de trazos entrenadas por el usuario**, detrás del trait `Recognizer`. Así el programa arranca sin descargar modelos.

Un clasificador preentrenado (CNN de caracteres) puede entrar después por el mismo trait, sin cambiar la UI.

### IA en la fase A

Apagada. El código deja el hueco (`AiAssist` desactivado) para no reescribir el núcleo en la fase D.

## Fase D — Híbrida, IA optativa

El reconocedor local sigue resolviendo cada celda al instante.

Si `ai.enabled = true`:

1. Al completar una palabra, o al pulsar Enter, se arma el texto local.
2. Se pide una corrección de contexto (tildes, `rn`/`m`, `0`/`O`, `1`/`l`).
3. Se muestra la sugerencia. El usuario acepta o conserva el texto local.
4. Si la IA falla, se envía el texto local y se registra el aviso.

Modos de IA previstos:

| Modo | Entrada | Cuándo usarlo |
|---|---|---|
| `off` | — | Valor por defecto |
| `text` | Texto ya reconocido | Corrección de palabra/línea; puede usar `llama3.1:8b` ya instalado |
| `vision` | Imagen de celda o de línea | Celdas dudosas o revisión; requiere modelo de visión en Ollama |

Proveedores:

| Proveedor | Requisito |
|---|---|
| `none` | Ninguno |
| `ollama` | Ollama en `http://127.0.0.1:11434` y el modelo configurado |
| `external` | URL, modelo y clave en entorno; nunca en el repositorio |

Reglas de la IA:

- Timeout corto y cancelable.
- La IA **propone**; el envío automático de una corrección solo ocurre si `ai.auto_apply = true`.
- Si Ollama no responde, el programa sigue en modo local.
- Ningún trazo sale del equipo salvo que el usuario elija un proveedor externo.

## Fase E — Motor IBus

El núcleo (tinta, reconocedor, perfil, IA optativa) se reutiliza.

La ventana deja de inyectar teclas por su cuenta cuando el motor IBus está activo: IBus confirma el texto (`commit`) en la aplicación cliente.

La inyección directa (fase A/D) permanece como modo autónomo, para escritorios sin IBus o para uso como panel flotante.

## Ideas fijadas

1. Latencia primero: un carácter debe resolverse en el orden de milisegundos.
2. Español de primera: `áéíóúüñÁÉÍÓÚÜÑ¿¡`.
3. Tableta con presión e inclinación; el ratón sigue siendo un respaldo.
4. El panel no debe quitar el foco a la aplicación destino.
5. Perfil con escritura atómica y copia de respaldo.
6. Un solo proceso (`single instance`).
7. Sesión actual de este PC: X11. El diseño de inyección contempla Wayland desde el día uno, aunque la primera prueba sea X11.
8. Licencia prevista: GPL-2.0-or-later, alineada con CellWriter, salvo que se decida otra cosa antes de publicar.

## Fuera de alcance inicial

- Reescritura del motor C de CellWriter.
- Entrenar un modelo propio de visión.
- OCR de páginas o documentos escaneados.
- Reconocimiento de cursiva libre como modo principal.
- Envío de telemetría.

## Criterio para pasar de fase

| De | A | Condición |
|---|---|---|
| A | D | La cuadrícula reconoce, entrena, corrige candidatos e inyecta texto en X11 sin IA |
| D | E | La IA se puede encender y apagar en caliente; un fallo de IA no impide escribir |
| E | — | IBus confirma texto; el modo panel autónomo sigue disponible |
