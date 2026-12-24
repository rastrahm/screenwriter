# Entorno verificado

Fecha de verificación: 24 de diciembre de 2026.

## Este PC

| Elemento | Valor |
|---|---|
| Sistema | Ubuntu 24.04.5 LTS (noble) |
| Escritorio | GNOME, sesión **X11** (`DISPLAY=:1`) |
| Rust | 1.96.0-nightly |
| Ollama | 0.12.10, servicio activo |
| GPU | NVIDIA GeForce RTX 5060 Laptop, 8151 MiB |
| RAM | 30 GiB |
| Tableta | UGTABLET 4 inch PenTablet, `/dev/input/event23` |
| Ejes de la tableta | `ABS_X`, `ABS_Y`, `ABS_PRESSURE`, `ABS_TILT_X`, `ABS_TILT_Y` |
| Grupo `input` | el usuario `rolando` pertenece |
| Inyección disponible | `xdotool`, `ydotool`, `/dev/uinput` |
| IBus | instalado; motor actual `xkb:us::eng` |
| GTK | GTK3 y GTK4 presentes; GTK2 runtime/dev también presente |
| CellWriter | no instalado; paquete ausente en noble |

## Modelos Ollama presentes

- `llama3:latest`
- `llama3.1:8b` (solo texto: completion y tools)
- `starcoder2`, `qwen2.5-coder:1.5b-base`, `codellama`
- `nomic-embed-text`
- `nemotron-3-ultra:cloud`, `minimax-m3:cloud`

No hay modelo de visión instalado. `llama3.1:8b` sirve para el modo `ai.mode = text` de la fase D. El modo `vision` exige descargar, por ejemplo, `qwen3-vl:4b` o `glm-ocr`, y solo si el usuario lo pide.

## CellWriter (proyecto citado)

| Elemento | Valor |
|---|---|
| Repositorio | https://github.com/risujin/cellwriter |
| Autor | Michael Levin |
| Lenguaje | C |
| Licencia | GPL-2.0 |
| Versión | 1.3.6 |
| Último commit | 8 nov 2017 (README) |
| Último cambio de código | 29 sep 2016 |
| UI | GTK+ 2, X11, XTest |
| Reconocimiento | muestras entrenadas; motores de puntos, distancia, ángulo y contexto |
| Estado | sin mantenimiento; issues abiertos de Wayland, perfil olvidado y crash de historial |
| Ubuntu | presente hasta 22.04 / 23.04; retirado desde 23.10 |
| Debian | retirado en 2023, bug #1035579 |

## Implicaciones para ScreenWriter

- La primera prueba de inyección puede hacerse con `xdotool` en esta sesión X11.
- El diseño no debe asumir X11 para siempre: Wayland está reportado como roto en CellWriter.
- La tableta de 4 pulgadas basta para una cuadrícula; las celdas de 48 px son un punto de partida.
- La IA local de texto ya es posible; la de visión requiere un pull explícito.
