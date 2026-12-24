# Diagrama de flujo

Flujo de datos entre componentes. Las decisiones de usuario están en [06-flujograma.md](06-flujograma.md).

## Vista general

```mermaid
flowchart LR
    subgraph entrada [Entrada]
        PEN[Lápiz / tableta]
        MOUSE[Ratón]
        FIFO[FIFO S/H/T]
    end

    subgraph nucleo [Núcleo ScreenWriter]
        INK[InkCollector]
        GRID[Grid / Cell]
        REC[Recognizer local]
        PROF[Profile]
        AI{AiAssist<br/>optativa}
        INJ[Injector / TextSink]
    end

    subgraph salida [Salida]
        DEST[App destino]
        IBUS[IBus commit]
        UI[Panel: carácter y candidatos]
    end

    PEN --> INK
    MOUSE --> INK
    FIFO --> GRID
    INK --> GRID
    GRID --> REC
    PROF --> REC
    REC --> UI
    REC --> GRID
    GRID --> AI
    AI -->|sugerencia o texto local| INJ
    GRID -->|IA apagada| INJ
    INJ --> DEST
    INJ --> IBUS
```

## Escritura de una celda

```mermaid
flowchart TD
    A[Lápiz baja en celda i] --> B[InkCollector acumula Point]
    B --> C{Lápiz sigue abajo?}
    C -->|sí| B
    C -->|no| D{Trazo accidental?}
    D -->|sí| E[Descartar trazo]
    D -->|no| F[Añadir Stroke a Cell i]
    F --> G{Cambia de celda o vence timeout?}
    G -->|no, otro trazo| A
    G -->|sí| H[Recognizer.recognize]
    H --> I[Profile: muestras entrenadas]
    I --> H
    H --> J[Cell.recognized + candidates]
    J --> K[Mostrar carácter en la celda]
```

## Envío con IA apagada (defecto)

```mermaid
flowchart TD
    A[Usuario pulsa Enter] --> B[Grid.text]
    B --> C{Texto vacío?}
    C -->|sí| D[No enviar]
    C -->|no| E[FocusTracker: hay destino?]
    E -->|no| F[Conservar cuadrícula y avisar]
    E -->|sí| G[Injector.pick_sink]
    G --> H[TextSink.send]
    H --> I{Éxito completo?}
    I -->|sí| J[Limpiar cuadrícula]
    I -->|parcial o fallo| K[Conservar texto y avisar]
```

## Envío con IA activa (fase D)

```mermaid
flowchart TD
    A[Palabra completa o Enter] --> B[Texto local]
    B --> C{ai.enabled y modo distinto de off?}
    C -->|no| D[Seguir a Injector]
    C -->|sí| E[AiAssist.suggest con timeout]
    E --> F{Respuesta útil a tiempo?}
    F -->|no| D
    F -->|sí| G{auto_apply?}
    G -->|sí| H[Usar propuesta]
    G -->|no| I[Mostrar propuesta]
    I --> J{Usuario acepta?}
    J -->|sí| H
    J -->|no| D
    H --> K[Injector]
    D --> K
```

## Entrenamiento

```mermaid
flowchart TD
    A[Modo tren] --> B[Usuario elige carácter]
    B --> C[Dibuja muestra]
    C --> D{Muestra válida?}
    D -->|no| C
    D -->|sí| E[Profile.train]
    E --> F[Profile.save_atomic]
    F --> G{Quedan caracteres?}
    G -->|sí| B
    G -->|no| H[Pasar a modo escritura]
```

## Fase E: dos dueños posibles del texto

```mermaid
flowchart TD
    A[Texto confirmado] --> B{Motor IBus activo?}
    B -->|sí| C[IbusSink / commit]
    B -->|no| D[Injector autónomo]
    C --> E[Cliente IBus]
    D --> F[App con foco]
```

## Persistencia

```mermaid
flowchart LR
    MEM[Profile en memoria] --> TMP[Escribir archivo temporal]
    TMP --> BAK[Renombrar perfil actual a .bak]
    BAK --> REN[Renombrar temporal al perfil]
    REN --> OK[Perfil nuevo]
    TMP -->|fallo| KEEP[Conservar perfil anterior]
```
