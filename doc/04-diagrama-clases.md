# Diagrama de clases

Nombres en inglés en el código; la documentación describe cada tipo.

La IA y IBus aparecen como implementaciones enchufables. En la fase A existen los traits y las variantes nulas (`NullAiAssist`, sin motor IBus).

## Núcleo

```mermaid
classDiagram
    direction TB

    class App {
        +run()
        +shutdown()
    }

    class Config {
        +load(path)
        +save(path)
        +validate()
    }

    class Profile {
        +load(path)
        +save_atomic(path)
        +samples_for(ch)
        +train(sample)
        +untrain(ch)
    }

    class MainWindow {
        +show()
        +hide()
        +toggle()
        +set_mode(mode)
    }

    class Grid {
        +cells
        +cursor
        +recognize_cell(i)
        +text() String
        +clear()
    }

    class Cell {
        +strokes
        +recognized
        +candidates
        +confidence
        +doubtful
        +clear()
    }

    class Stroke {
        +points
        +length_px()
        +is_accidental()
    }

    class Point {
        +x
        +y
        +pressure
        +tilt_x
        +tilt_y
        +t_ms
    }

    class InkCollector {
        +on_pen_down(p)
        +on_pen_move(p)
        +on_pen_up()
        +hover_ignored
    }

    class Sample {
        +ch
        +strokes
        +used
    }

    class Recognition {
        +best
        +candidates
        +confidence
        +strength
    }

    class Trainer {
        +begin(ch)
        +commit_sample()
        +reset_char(ch)
    }

    App --> Config
    App --> Profile
    App --> MainWindow
    App --> InkCollector
    App --> Trainer
    MainWindow --> Grid
    Grid "1" *-- "many" Cell
    Cell "1" *-- "many" Stroke
    Stroke "1" *-- "many" Point
    Profile "1" *-- "many" Sample
    Sample "1" *-- "many" Stroke
    Trainer --> Profile
    Trainer --> Grid
```

## Traits y destinos

```mermaid
classDiagram
    direction TB

    class Recognizer {
        <<trait>>
        +recognize(cell, profile) Recognition
        +name()
    }

    class StrokeRecognizer {
        +engines
    }

    class CnnRecognizer {
        +model_path
    }

    class AiAssist {
        <<trait>>
        +enabled() bool
        +suggest(text, image) Suggestion
        +cancel()
    }

    class NullAiAssist {
        +enabled() false
    }

    class OllamaAssist {
        +url
        +text_model
        +vision_model
        +timeout_ms
    }

    class ExternalAssist {
        +url
        +model
        +key_env
    }

    class TextSink {
        <<trait>>
        +send(text) Result
        +available() bool
    }

    class XdoToolSink
    class YdoToolSink
    class ClipboardSink
    class IbusSink

    class Injector {
        +mode
        +pick_sink() TextSink
        +send(text)
    }

    class Suggestion {
        +original
        +proposed
        +applied
    }

    Recognizer <|.. StrokeRecognizer
    Recognizer <|.. CnnRecognizer
    AiAssist <|.. NullAiAssist
    AiAssist <|.. OllamaAssist
    AiAssist <|.. ExternalAssist
    TextSink <|.. XdoToolSink
    TextSink <|.. YdoToolSink
    TextSink <|.. ClipboardSink
    TextSink <|.. IbusSink
    Injector --> TextSink
    OllamaAssist --> Suggestion
    ExternalAssist --> Suggestion
```

## Control, sesión e IBus

```mermaid
classDiagram
    direction LR

    class SessionGuard {
        +acquire()
        +notify_existing()
    }

    class FifoControl {
        +path
        +poll()
        +on_command(c)
    }

    class FocusTracker {
        +remember_target()
        +restore_target()
        +looks_like_password()
    }

    class IbusEngine {
        +preedit
        +commit()
        +cancel()
        +focus_in()
        +focus_out()
    }

    class ErrorCode {
        <<enumeration>>
        ARR
        PER
        ENT
        TIN
        REC
        ENV
        IA
        IB
        CIE
    }

    SessionGuard --> FifoControl
    FocusTracker --> Injector
    IbusEngine --> Grid
    IbusEngine --> Recognizer
    IbusEngine --> AiAssist
    App --> SessionGuard
    App --> FifoControl
    App --> Injector
    App --> Recognizer
    App --> AiAssist
    App --> FocusTracker
```

## Responsabilidades

| Tipo | Fase | Responsabilidad |
|---|---|---|
| `StrokeRecognizer` | A | Comparar la celda con muestras del perfil |
| `NullAiAssist` | A | No-op; garantiza que la IA pueda estar ausente |
| `OllamaAssist` | D | Corrección local por HTTP a Ollama |
| `ExternalAssist` | D | Mismo contrato, proveedor remoto |
| `XdoToolSink` | A | Inyección en X11 |
| `YdoToolSink` | A/D | Inyección vía uinput, útil en Wayland |
| `ClipboardSink` | A | Último recurso |
| `IbusEngine` + `IbusSink` | E | Método de entrada del escritorio |
| `CnnRecognizer` | posterior | Sustituye o complementa trazos, mismo trait |
