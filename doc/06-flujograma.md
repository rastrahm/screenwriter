# Flujogramas

Flujogramas de decisión. El flujo de datos está en [05-diagrama-flujo.md](05-diagrama-flujo.md).

## 1. Arranque

```mermaid
flowchart TD
    A([Inicio]) --> B{Hay sesión gráfica?}
    B -->|no| Z1([Salir código 2])
    B -->|sí| C{Otra instancia?}
    C -->|sí| C1[FIFO S a la existente]
    C1 --> Z0([Salir código 0])
    C -->|no| D[Cargar config]
    D --> E{Config válida?}
    E -->|no| E1[Defectos + aviso]
    E -->|sí| F[Cargar perfil]
    E1 --> F
    F --> G{Perfil usable?}
    G -->|no, hay .bak| G1[Cargar .bak]
    G -->|no, sin .bak| H[Modo entrenamiento]
    G -->|sí| I{Hay muestras?}
    G1 --> I
    I -->|no| H
    I -->|sí| J[Modo escritura]
    H --> K[Mostrar panel]
    J --> K
    K --> L{ai.enabled?}
    L -->|no| M([Listo, IA apagada])
    L -->|sí| N{Proveedor disponible?}
    N -->|sí| O([Listo, IA activa])
    N -->|no| P[IA degradada, modo local]
    P --> M
```

## 2. Captura de un trazo

```mermaid
flowchart TD
    A([Evento de puntero]) --> B{Es hover?}
    B -->|sí| Z([Ignorar])
    B -->|no| C{Palma y hay lápiz?}
    C -->|sí| Z
    C -->|no| D{Dentro de una celda?}
    D -->|no| Z
    D -->|sí| E[Empezar Stroke]
    E --> F[Añadir puntos]
    F --> G{Lápiz arriba?}
    G -->|no| F
    G -->|sí| H{Puntos y longitud mínimos?}
    H -->|no| I[Descartar accidental]
    I --> Z
    H -->|sí| J{Cabe otro trazo en la celda?}
    J -->|no| K[Avisar y no añadir]
    K --> Z
    J -->|sí| L[Guardar trazo en la celda]
    L --> M([Esperar más trazos o reconocer])
```

## 3. Reconocimiento de celda

```mermaid
flowchart TD
    A([Celda lista para reconocer]) --> B{Hay tinta?}
    B -->|no| Z([Celda vacía])
    B -->|sí| C{Hay perfil entrenado?}
    C -->|no| D[Ir a entrenamiento]
    C -->|sí| E[Ejecutar Recognizer]
    E --> F{Hubo candidatos?}
    F -->|no| G[Marcar celda sin resultado]
    F -->|sí| H{Confianza y strength suficientes?}
    H -->|sí| I[Mostrar carácter]
    H -->|no| J[Marcar dudosa y ofrecer candidatos]
    I --> K{Usuario abre candidatos?}
    J --> K
    K -->|sí| L[Usuario elige]
    K -->|no| M([Celda confirmada de hecho])
    L --> M
    G --> K
```

## 4. Enter / envío

```mermaid
flowchart TD
    A([Enter]) --> B{Hay texto?}
    B -->|no| Z([Nada])
    B -->|sí| C{Celdas dudosas sin revisar?}
    C -->|sí| C1[Avisar; usar primer candidato]
    C -->|no| D{IA activa?}
    C1 --> D
    D -->|sí| E[Pedir sugerencia]
    E --> F{Sugerencia a tiempo?}
    F -->|sí| G{auto_apply o usuario acepta?}
    G -->|sí| H[Texto = propuesta]
    G -->|no| I[Texto = local]
    F -->|no| I
    D -->|no| I
    H --> J{Destino válido?}
    I --> J
    J -->|no| K[Conservar cuadrícula]
    J -->|sí| L{Parece campo de clave?}
    L -->|sí y refuse_password| M{Usuario confirma?}
    M -->|no| K
    M -->|sí| N[Inyectar]
    L -->|no| N
    N --> O{Inyección completa?}
    O -->|sí| P[Limpiar cuadrícula]
    O -->|no| K
    P --> Z2([Fin])
    K --> Z2
```

## 5. Activar o usar IA

```mermaid
flowchart TD
    A([Usuario enciende IA]) --> B{provider?}
    B -->|none| C[Dejar apagada]
    B -->|ollama| D{Ollama responde?}
    D -->|no| E[Aviso E-IA-01; modo local]
    D -->|sí| F{Modelo del modo instalado?}
    F -->|no| G[Aviso E-IA-02/03; no descargar solo]
    F -->|sí| H([IA lista])
    B -->|external| I{URL y clave presentes?}
    I -->|no| J[Aviso E-IA-04]
    I -->|sí| H
    H --> K[Uso: palabra / Enter / manual]
    K --> L{Timeout o error?}
    L -->|sí| M[Texto local]
    L -->|no| N[Propuesta visible]
```

## 6. Cierre

```mermaid
flowchart TD
    A([Cerrar]) --> B{Texto sin enviar?}
    B -->|sí| C{Enviar, descartar o cancelar?}
    C -->|cancelar| Z([Seguir abierto])
    C -->|enviar| D[Flujo Enter]
    C -->|descartar| E[Guardar perfil]
    B -->|no| E
    D --> E
    E --> F{Guardado ok?}
    F -->|no| G[Avisar; .bak intacto]
    F -->|sí| H[Cerrar FIFO y salir]
    G --> I{Usuario fuerza salida?}
    I -->|no| Z
    I -->|sí| H
```

## 7. Fase E: elegir modo de salida

```mermaid
flowchart TD
    A([Confirmar texto]) --> B{ibus.enabled y motor activo?}
    B -->|sí| C[Commit IBus]
    C --> D{Commit ok?}
    D -->|sí| Z([Listo])
    D -->|no| E[Conservar preedit]
    B -->|no| F{standalone_fallback?}
    F -->|sí| G[Inyección del panel]
    F -->|no| H[Avisar E-IB-01]
    G --> Z
    E --> Z
    H --> Z
```
