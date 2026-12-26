//! Configuración TOML (`doc/02-parametros.md`).

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{ErrorCode, Warning};
use crate::paths::expand_user;

/// Configuración completa. Un campo ausente toma el defecto.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub app: AppConfig,
    pub window: WindowConfig,
    pub grid: GridConfig,
    pub ink: InkConfig,
    pub tablet: TabletConfig,
    pub recognize: RecognizeConfig,
    pub train: TrainConfig,
    pub inject: InjectConfig,
    pub ai: AiConfig,
    pub ipc: IpcConfig,
    pub ibus: IbusConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub language: String,
    pub single_instance: bool,
    pub log_level: String,
    pub log_file: String,
    pub start_hidden: bool,
    pub profile_path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    pub always_on_top: bool,
    pub steal_focus: bool,
    pub dock: String,
    pub opacity_idle: f32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub remember_geometry: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GridConfig {
    pub rows: u32,
    pub cols: u32,
    pub cell_size: u32,
    pub line_width: f32,
    pub pressure_width: bool,
    pub advance_on_leave: bool,
    pub recognize_on_pen_up_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InkConfig {
    pub min_stroke_points: u32,
    pub min_stroke_length_px: u32,
    pub max_strokes_per_cell: u32,
    pub max_points_per_stroke: u32,
    pub hover_draws: bool,
    pub palm_reject: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TabletConfig {
    pub prefer_pen: bool,
    pub allow_mouse: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecognizeConfig {
    pub backend: String,
    pub samples_max: u32,
    pub candidates: u32,
    pub low_confidence: u32,
    pub min_strength: u32,
    pub ignore_stroke_count: bool,
    pub word_context: bool,
    pub charset: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrainConfig {
    pub required_on_first_run: bool,
    pub min_samples_per_char: u32,
    pub autosave: bool,
    pub backup_on_save: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InjectConfig {
    pub mode: String,
    pub trailing_space: bool,
    pub restore_clipboard: bool,
    pub delay_ms: u32,
    pub refuse_password_hints: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub enabled: bool,
    pub mode: String,
    pub provider: String,
    pub auto_apply: bool,
    pub trigger: String,
    pub timeout_ms: u32,
    pub ollama_url: String,
    pub text_model: String,
    pub vision_model: String,
    pub external_url: String,
    pub external_model: String,
    pub external_api_key_env: String,
    pub max_chars: u32,
    pub only_if_low_confidence: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IpcConfig {
    pub fifo_path: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IbusConfig {
    pub enabled: bool,
    pub engine_name: String,
    pub standalone_fallback: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: "es".into(),
            single_instance: true,
            log_level: "info".into(),
            log_file: String::new(),
            start_hidden: false,
            profile_path: "~/.local/share/screenwriter/profile".into(),
        }
    }
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            always_on_top: true,
            steal_focus: false,
            dock: "bottom".into(),
            opacity_idle: 1.0,
            x: -1,
            y: -1,
            width: 0,
            height: 0,
            remember_geometry: true,
        }
    }
}

impl Default for GridConfig {
    fn default() -> Self {
        Self {
            rows: 2,
            cols: 12,
            cell_size: 48,
            line_width: 2.5,
            pressure_width: true,
            advance_on_leave: true,
            recognize_on_pen_up_ms: 280,
        }
    }
}

impl Default for InkConfig {
    fn default() -> Self {
        Self {
            min_stroke_points: 3,
            min_stroke_length_px: 6,
            max_strokes_per_cell: 8,
            max_points_per_stroke: 512,
            hover_draws: false,
            palm_reject: true,
        }
    }
}

impl Default for TabletConfig {
    fn default() -> Self {
        Self {
            prefer_pen: true,
            allow_mouse: true,
        }
    }
}

impl Default for RecognizeConfig {
    fn default() -> Self {
        Self {
            backend: "strokes".into(),
            samples_max: 5,
            candidates: 5,
            low_confidence: 55,
            min_strength: 12,
            ignore_stroke_count: false,
            word_context: true,
            charset: "es-basic".into(),
        }
    }
}

impl Default for TrainConfig {
    fn default() -> Self {
        Self {
            required_on_first_run: true,
            min_samples_per_char: 1,
            autosave: true,
            backup_on_save: true,
        }
    }
}

impl Default for InjectConfig {
    fn default() -> Self {
        Self {
            mode: "auto".into(),
            trailing_space: false,
            restore_clipboard: true,
            delay_ms: 20,
            refuse_password_hints: true,
        }
    }
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: "off".into(),
            provider: "ollama".into(),
            auto_apply: false,
            trigger: "word".into(),
            timeout_ms: 4000,
            ollama_url: "http://127.0.0.1:11434".into(),
            text_model: "llama3.1:8b".into(),
            vision_model: "qwen3-vl:4b".into(),
            external_url: String::new(),
            external_model: String::new(),
            external_api_key_env: "SCREENWRITER_AI_KEY".into(),
            max_chars: 240,
            only_if_low_confidence: false,
        }
    }
}

impl Default for IpcConfig {
    fn default() -> Self {
        Self {
            fifo_path: "~/.local/share/screenwriter/fifo".into(),
            enabled: true,
        }
    }
}

impl Default for IbusConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            engine_name: "screenwriter".into(),
            standalone_fallback: true,
        }
    }
}

/// Resultado de cargar la configuración.
#[derive(Debug, Clone)]
pub struct ConfigLoad {
    pub config: Config,
    pub warnings: Vec<Warning>,
    pub wrote_defaults: bool,
}

impl Config {
    /// La IA solo está activa si el interruptor y el modo lo permiten.
    pub fn ai_active(&self) -> bool {
        self.ai.enabled && self.ai.mode != "off" && self.ai.provider != "none"
    }

    pub fn resolved_profile_path(&self) -> std::path::PathBuf {
        expand_user(&self.app.profile_path)
    }
}

/// Carga `config.toml`. Si no existe, escribe los defectos.
pub fn load_or_create(path: &Path) -> ConfigLoad {
    let mut warnings = Vec::new();

    if !path.exists() {
        let config = Config::default();
        match write_config(path, &config) {
            Ok(()) => {
                return ConfigLoad {
                    config,
                    warnings,
                    wrote_defaults: true,
                };
            }
            Err(err) => {
                warnings.push(Warning::new(
                    ErrorCode::Arr03,
                    format!(
                        "no se pudo escribir la configuración ({err}); se usan defectos en memoria"
                    ),
                ));
                return ConfigLoad {
                    config,
                    warnings,
                    wrote_defaults: false,
                };
            }
        }
    }

    match fs::read_to_string(path) {
        Ok(text) => match toml::from_str::<Config>(&text) {
            Ok(mut config) => {
                warnings.extend(validate(&mut config));
                ConfigLoad {
                    config,
                    warnings,
                    wrote_defaults: false,
                }
            }
            Err(err) => recover_corrupt(path, warnings, err.to_string()),
        },
        Err(err) => recover_corrupt(path, warnings, err.to_string()),
    }
}

fn recover_corrupt(path: &Path, mut warnings: Vec<Warning>, reason: String) -> ConfigLoad {
    let bad = path.with_extension("toml.bad");
    let renamed = fs::rename(path, &bad).is_ok();
    warnings.push(Warning::new(
        ErrorCode::Arr04,
        if renamed {
            format!(
                "configuración ilegible ({reason}); se movió a {}",
                bad.display()
            )
        } else {
            format!("configuración ilegible ({reason}); se usan defectos")
        },
    ));
    let config = Config::default();
    if write_config(path, &config).is_err() {
        warnings.push(Warning::new(
            ErrorCode::Cfg03,
            "no se pudo reescribir config.toml; defectos solo en memoria",
        ));
    }
    ConfigLoad {
        config,
        warnings,
        wrote_defaults: true,
    }
}

/// Valida y escribe `config.toml`.
pub fn save(path: &Path, config: &Config) -> std::io::Result<Config> {
    let mut clean = config.clone();
    let _ = validate(&mut clean);
    write_config(path, &clean)?;
    Ok(clean)
}

fn write_config(path: &Path, config: &Config) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = toml::to_string_pretty(config).map_err(std::io::Error::other)?;
    fs::write(path, text)
}

fn validate(config: &mut Config) -> Vec<Warning> {
    let defaults = Config::default();
    let mut warnings = Vec::new();

    check_enum(
        &mut config.app.language,
        &defaults.app.language,
        &["es", "en"],
        "app.language",
        &mut warnings,
    );
    check_enum(
        &mut config.app.log_level,
        &defaults.app.log_level,
        &["error", "warn", "info", "debug", "trace"],
        "app.log_level",
        &mut warnings,
    );
    check_enum(
        &mut config.window.dock,
        &defaults.window.dock,
        &["none", "top", "bottom"],
        "window.dock",
        &mut warnings,
    );
    check_range_f32(
        &mut config.window.opacity_idle,
        defaults.window.opacity_idle,
        0.3,
        1.0,
        "window.opacity_idle",
        &mut warnings,
    );
    check_range_u32(
        &mut config.grid.rows,
        defaults.grid.rows,
        1,
        6,
        "grid.rows",
        &mut warnings,
    );
    check_range_u32(
        &mut config.grid.cols,
        defaults.grid.cols,
        4,
        32,
        "grid.cols",
        &mut warnings,
    );
    check_range_u32(
        &mut config.grid.cell_size,
        defaults.grid.cell_size,
        32,
        192,
        "grid.cell_size",
        &mut warnings,
    );
    check_range_f32(
        &mut config.grid.line_width,
        defaults.grid.line_width,
        1.0,
        8.0,
        "grid.line_width",
        &mut warnings,
    );
    check_range_u32(
        &mut config.grid.recognize_on_pen_up_ms,
        defaults.grid.recognize_on_pen_up_ms,
        80,
        1500,
        "grid.recognize_on_pen_up_ms",
        &mut warnings,
    );
    check_range_u32(
        &mut config.ink.min_stroke_points,
        defaults.ink.min_stroke_points,
        2,
        20,
        "ink.min_stroke_points",
        &mut warnings,
    );
    check_range_u32(
        &mut config.ink.min_stroke_length_px,
        defaults.ink.min_stroke_length_px,
        2,
        40,
        "ink.min_stroke_length_px",
        &mut warnings,
    );
    check_range_u32(
        &mut config.ink.max_strokes_per_cell,
        defaults.ink.max_strokes_per_cell,
        1,
        16,
        "ink.max_strokes_per_cell",
        &mut warnings,
    );
    check_range_u32(
        &mut config.ink.max_points_per_stroke,
        defaults.ink.max_points_per_stroke,
        64,
        2048,
        "ink.max_points_per_stroke",
        &mut warnings,
    );
    check_enum(
        &mut config.recognize.backend,
        &defaults.recognize.backend,
        &["strokes", "pn", "cnn"],
        "recognize.backend",
        &mut warnings,
    );
    check_range_u32(
        &mut config.recognize.samples_max,
        defaults.recognize.samples_max,
        1,
        20,
        "recognize.samples_max",
        &mut warnings,
    );
    check_range_u32(
        &mut config.recognize.candidates,
        defaults.recognize.candidates,
        2,
        10,
        "recognize.candidates",
        &mut warnings,
    );
    check_range_u32(
        &mut config.recognize.low_confidence,
        defaults.recognize.low_confidence,
        1,
        99,
        "recognize.low_confidence",
        &mut warnings,
    );
    check_range_u32(
        &mut config.recognize.min_strength,
        defaults.recognize.min_strength,
        0,
        50,
        "recognize.min_strength",
        &mut warnings,
    );
    check_enum(
        &mut config.recognize.charset,
        &defaults.recognize.charset,
        &["es-basic"],
        "recognize.charset",
        &mut warnings,
    );
    check_range_u32(
        &mut config.train.min_samples_per_char,
        defaults.train.min_samples_per_char,
        1,
        5,
        "train.min_samples_per_char",
        &mut warnings,
    );
    check_enum(
        &mut config.inject.mode,
        &defaults.inject.mode,
        &["auto", "xdotool", "ydotool", "clipboard", "ibus"],
        "inject.mode",
        &mut warnings,
    );
    check_range_u32(
        &mut config.inject.delay_ms,
        defaults.inject.delay_ms,
        0,
        200,
        "inject.delay_ms",
        &mut warnings,
    );
    check_enum(
        &mut config.ai.mode,
        &defaults.ai.mode,
        &["off", "text", "vision"],
        "ai.mode",
        &mut warnings,
    );
    check_enum(
        &mut config.ai.provider,
        &defaults.ai.provider,
        &["none", "ollama", "external"],
        "ai.provider",
        &mut warnings,
    );
    check_enum(
        &mut config.ai.trigger,
        &defaults.ai.trigger,
        &["word", "enter", "manual"],
        "ai.trigger",
        &mut warnings,
    );
    check_range_u32(
        &mut config.ai.timeout_ms,
        defaults.ai.timeout_ms,
        500,
        20000,
        "ai.timeout_ms",
        &mut warnings,
    );
    check_range_u32(
        &mut config.ai.max_chars,
        defaults.ai.max_chars,
        16,
        2000,
        "ai.max_chars",
        &mut warnings,
    );

    if !config.ai.enabled {
        config.ai.mode = "off".into();
    }

    warnings
}

fn check_enum(
    value: &mut String,
    default: &str,
    allowed: &[&str],
    name: &str,
    warnings: &mut Vec<Warning>,
) {
    if !allowed.contains(&value.as_str()) {
        warnings.push(Warning::new(
            ErrorCode::Cfg01,
            format!("{name}={value} fuera de rango; se usa {default}"),
        ));
        *value = default.to_string();
    }
}

fn check_range_u32(
    value: &mut u32,
    default: u32,
    min: u32,
    max: u32,
    name: &str,
    warnings: &mut Vec<Warning>,
) {
    if *value < min || *value > max {
        warnings.push(Warning::new(
            ErrorCode::Cfg01,
            format!("{name}={value} fuera de rango; se usa {default}"),
        ));
        *value = default;
    }
}

fn check_range_f32(
    value: &mut f32,
    default: f32,
    min: f32,
    max: f32,
    name: &str,
    warnings: &mut Vec<Warning>,
) {
    if *value < min || *value > max {
        warnings.push(Warning::new(
            ErrorCode::Cfg01,
            format!("{name}={value} fuera de rango; se usa {default}"),
        ));
        *value = default;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defectos_dejan_ia_apagada() {
        let config = Config::default();
        assert!(!config.ai.enabled);
        assert!(!config.ai_active());
        assert_eq!(config.grid.rows, 2);
        assert_eq!(config.grid.cols, 12);
    }

    #[test]
    fn valor_fuera_de_rango_vuelve_al_defecto() {
        let mut config = Config::default();
        config.grid.rows = 99;
        let warnings = validate(&mut config);
        assert_eq!(config.grid.rows, 2);
        assert_eq!(warnings[0].code, ErrorCode::Cfg01);
    }

    #[test]
    fn ida_y_vuelta_toml() {
        let config = Config::default();
        let text = toml::to_string_pretty(&config).unwrap();
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed, config);
    }
}
