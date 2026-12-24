# Documentación de ScreenWriter

ScreenWriter es un panel de escritura a mano en Rust, inspirado en el flujo de uso de [CellWriter](https://github.com/risujin/cellwriter): se escribe con lápiz en una cuadrícula, cada celda se reconoce como carácter y el texto se envía a la aplicación con foco.

La IA es **optativa**. El camino crítico (trazo → carácter → inyección) funciona sin Ollama, sin red y sin modelo de visión.

## Índice

| Documento | Contenido |
|---|---|
| [01-ruta.md](01-ruta.md) | Ruta A → D → E, alcance, ideas y criterios de cada fase |
| [02-parametros.md](02-parametros.md) | Parámetros fijados, valores por defecto y rangos |
| [03-casos-de-uso.md](03-casos-de-uso.md) | Casos de uso y errores conocidos |
| [04-diagrama-clases.md](04-diagrama-clases.md) | Diagrama de clases del núcleo y de las fases D y E |
| [05-diagrama-flujo.md](05-diagrama-flujo.md) | Flujo de datos entre componentes |
| [06-flujograma.md](06-flujograma.md) | Flujogramas de decisión (arranque, escritura, envío, IA, IBus) |
| [07-arquitectura.md](07-arquitectura.md) | Módulos, traits, persistencia e inyección |
| [08-catalogo-errores.md](08-catalogo-errores.md) | Catálogo de errores, códigos y recuperación |
| [09-entorno.md](09-entorno.md) | Entorno verificado de este PC y del proyecto CellWriter |
| [10-decisiones.md](10-decisiones.md) | Decisiones tomadas en esta conversación |
| [11-inyeccion-texto.md](11-inyeccion-texto.md) | Envío de texto a otras aplicaciones |
| [12-fases.md](12-fases.md) | Entregables y criterios de aceptación por fase |
| [13-glosario.md](13-glosario.md) | Términos del dominio |
| [14-fases-implementacion.md](14-fases-implementacion.md) | Fases de código 0–10 |
| [15-instalacion-rust.md](15-instalacion-rust.md) | Toolchain, comprobación y dependencias de sistema |

## Orden de lectura sugerido

1. Ruta y decisiones
2. Parámetros y arquitectura
3. Casos de uso y catálogo de errores
4. Diagramas
5. Fases y criterios de aceptación

## Estado actual

Fase 6 deja el envío del texto reconocido a la aplicación X11 con foco, con Unicode (`ñ`, `¿`). El FIFO y la instancia única llegan en la fase 7.
