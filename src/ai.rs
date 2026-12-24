//! IA optativa: trait `AiAssist`, hueco nulo y Ollama en modo texto.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use crate::config::{AiConfig, Config};
use crate::error::{ErrorCode, Warning};

/// Propuesta de corrección.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub text: String,
}

/// Fallo del asistente. El panel conserva el texto local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiError {
    pub code: ErrorCode,
    pub message: String,
}

impl AiError {
    fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// Asistente enchufable. La cuadrícula y Enter no dependen de un proveedor.
pub trait AiAssist: Send + Sync {
    fn name(&self) -> &'static str;
    fn enabled(&self) -> bool;
    fn suggest(&self, text: &str, image: Option<&[u8]>) -> Result<Option<Suggestion>, AiError>;
    fn cancel(&self);
}

/// Resultado de elegir e inspeccionar el proveedor.
pub struct AssistChoice {
    pub assist: Arc<dyn AiAssist>,
    pub warnings: Vec<Warning>,
}

/// No-op: garantiza que la escritura siga sin Ollama ni red.
#[derive(Debug, Default)]
pub struct NullAiAssist;

impl AiAssist for NullAiAssist {
    fn name(&self) -> &'static str {
        "null"
    }

    fn enabled(&self) -> bool {
        false
    }

    fn suggest(&self, _text: &str, _image: Option<&[u8]>) -> Result<Option<Suggestion>, AiError> {
        Ok(None)
    }

    fn cancel(&self) {}
}

/// Corrección de texto contra Ollama.
pub struct OllamaAssist {
    url: String,
    model: String,
    timeout_ms: u32,
    max_chars: u32,
    cancel: AtomicBool,
}

impl OllamaAssist {
    pub fn new(config: &AiConfig) -> Self {
        Self {
            url: trim_slash(&config.ollama_url),
            model: config.text_model.clone(),
            timeout_ms: config.timeout_ms,
            max_chars: config.max_chars,
            cancel: AtomicBool::new(false),
        }
    }
}

impl AiAssist for OllamaAssist {
    fn name(&self) -> &'static str {
        "ollama"
    }

    fn enabled(&self) -> bool {
        true
    }

    fn suggest(&self, text: &str, _image: Option<&[u8]>) -> Result<Option<Suggestion>, AiError> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(AiError::new(ErrorCode::Ia12, "IA cancelada"));
        }
        if text.chars().count() as u32 > self.max_chars {
            return Err(AiError::new(
                ErrorCode::Ia11,
                format!("texto más largo que {} caracteres", self.max_chars),
            ));
        }
        let prompt = format!(
            "Corrige este texto de escritura a mano en español. \
             Devuelve solo el texto corregido, sin comillas ni explicación. \
             No cambies el significado ni agregues saludos.\n\n{text}"
        );
        let body = json!({
            "model": self.model,
            "prompt": prompt,
            "stream": false,
        });
        let response = ureq::AgentBuilder::new()
            .timeout(Duration::from_millis(u64::from(self.timeout_ms)))
            .build()
            .post(&format!("{}/api/generate", self.url))
            .send_json(body)
            .map_err(map_ureq_error)?;
        if self.cancel.load(Ordering::SeqCst) {
            return Err(AiError::new(ErrorCode::Ia12, "IA cancelada"));
        }
        let parsed: GenerateReply = response
            .into_json()
            .map_err(|err| AiError::new(ErrorCode::Ia07, format!("respuesta ilegible ({err})")))?;
        let cleaned = clean_suggestion(&parsed.response);
        if cleaned.is_empty() {
            return Err(AiError::new(ErrorCode::Ia08, "respuesta vacía"));
        }
        if cleaned == text {
            return Ok(None);
        }
        Ok(Some(Suggestion { text: cleaned }))
    }

    fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

#[derive(Debug, Deserialize)]
struct TagsReply {
    models: Vec<TagModel>,
}

#[derive(Debug, Deserialize)]
struct TagModel {
    name: String,
}

#[derive(Debug, Deserialize)]
struct GenerateReply {
    response: String,
}

/// Elige el asistente. Si el proveedor falla, degrada a nulo y avisa.
pub fn choose_assist(config: &Config) -> AssistChoice {
    let mut warnings = Vec::new();
    if !config.ai_active() {
        return AssistChoice {
            assist: Arc::new(NullAiAssist),
            warnings,
        };
    }

    match config.ai.provider.as_str() {
        "none" => AssistChoice {
            assist: Arc::new(NullAiAssist),
            warnings,
        },
        "external" => choose_external(config, &mut warnings),
        _ => choose_ollama(config, &mut warnings),
    }
}

/// Compatibilidad con el arranque de la fase 8.
pub fn assist_for(config: &Config) -> Arc<dyn AiAssist> {
    choose_assist(config).assist
}

fn choose_ollama(config: &Config, warnings: &mut Vec<Warning>) -> AssistChoice {
    let url = trim_slash(&config.ai.ollama_url);
    let tags = match fetch_tags(&url, config.ai.timeout_ms.min(1500)) {
        Ok(tags) => tags,
        Err(err) => {
            warnings.push(Warning::new(
                ErrorCode::Ia01,
                format!("Ollama no escucha ({err}); modo local"),
            ));
            return AssistChoice {
                assist: Arc::new(NullAiAssist),
                warnings: warnings.clone(),
            };
        }
    };

    if config.ai.mode == "vision" && !has_model(&tags, &config.ai.vision_model) {
        warnings.push(Warning::new(
            ErrorCode::Ia03,
            format!(
                "falta el modelo de visión {}; no se descarga solo",
                config.ai.vision_model
            ),
        ));
    }

    if !has_model(&tags, &config.ai.text_model) {
        warnings.push(Warning::new(
            ErrorCode::Ia02,
            format!(
                "falta el modelo de texto {}; no se descarga solo",
                config.ai.text_model
            ),
        ));
        return AssistChoice {
            assist: Arc::new(NullAiAssist),
            warnings: warnings.clone(),
        };
    }

    AssistChoice {
        assist: Arc::new(OllamaAssist::new(&config.ai)),
        warnings: warnings.clone(),
    }
}

fn choose_external(config: &Config, warnings: &mut Vec<Warning>) -> AssistChoice {
    let key_ok = std::env::var(&config.ai.external_api_key_env)
        .map(|value| !value.is_empty())
        .unwrap_or(false);
    if config.ai.external_url.trim().is_empty()
        || config.ai.external_model.trim().is_empty()
        || !key_ok
    {
        warnings.push(Warning::new(
            ErrorCode::Ia04,
            "proveedor externo incompleto; no se activa",
        ));
        return AssistChoice {
            assist: Arc::new(NullAiAssist),
            warnings: warnings.clone(),
        };
    }
    warnings.push(Warning::new(
        ErrorCode::Ia04,
        "el proveedor externo queda para un incremento posterior; modo local",
    ));
    AssistChoice {
        assist: Arc::new(NullAiAssist),
        warnings: warnings.clone(),
    }
}

fn fetch_tags(url: &str, timeout_ms: u32) -> Result<Vec<String>, String> {
    let response = ureq::AgentBuilder::new()
        .timeout(Duration::from_millis(u64::from(timeout_ms.max(200))))
        .build()
        .get(&format!("{url}/api/tags"))
        .call()
        .map_err(|err| err.to_string())?;
    let parsed: TagsReply = response.into_json().map_err(|err| err.to_string())?;
    Ok(parsed.models.into_iter().map(|model| model.name).collect())
}

fn has_model(tags: &[String], wanted: &str) -> bool {
    tags.iter().any(|name| {
        name == wanted
            || name.strip_suffix(":latest") == Some(wanted)
            || wanted.strip_suffix(":latest") == Some(name.as_str())
    })
}

fn map_ureq_error(err: ureq::Error) -> AiError {
    match err {
        ureq::Error::Status(404, _) => AiError::new(ErrorCode::Ia02, "modelo no encontrado"),
        ureq::Error::Status(code, _) => AiError::new(ErrorCode::Ia07, format!("HTTP {code}")),
        ureq::Error::Transport(transport) => {
            let text = transport.to_string();
            if text.contains("timed out") || text.contains("Timeout") {
                AiError::new(ErrorCode::Ia06, "timeout")
            } else {
                AiError::new(ErrorCode::Ia01, text)
            }
        }
    }
}

fn clean_suggestion(raw: &str) -> String {
    raw.trim()
        .trim_matches('"')
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

fn trim_slash(url: &str) -> String {
    url.trim().trim_end_matches('/').to_string()
}

/// `true` si la propuesta cambia la cantidad de palabras.
pub fn word_count_changed(local: &str, proposal: &str) -> bool {
    local.split_whitespace().count() != proposal.split_whitespace().count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn nulo_apagado_no_sugiere() {
        let assist = NullAiAssist;
        assert!(!assist.enabled());
        assert_eq!(assist.suggest("hola", None).unwrap(), None);
    }

    #[test]
    fn defecto_elige_el_hueco_nulo() {
        let assist = assist_for(&Config::default());
        assert_eq!(assist.name(), "null");
        assert!(!assist.enabled());
    }

    #[test]
    fn ollama_caido_degrada_a_nulo() {
        let mut config = Config::default();
        config.ai.enabled = true;
        config.ai.mode = "text".into();
        config.ai.ollama_url = "http://127.0.0.1:9".into();
        config.ai.timeout_ms = 500;
        let choice = choose_assist(&config);
        assert!(!choice.assist.enabled());
        assert!(choice.warnings.iter().any(|w| w.code == ErrorCode::Ia01));
    }

    #[test]
    fn modelo_ausente_avisa_e_ia_02() {
        let server = MockOllama::start(MockPlan {
            tags: vec!["otro:1b".into()],
            generate: "hola".into(),
            delay_ms: 0,
        });
        let mut config = Config::default();
        config.ai.enabled = true;
        config.ai.mode = "text".into();
        config.ai.ollama_url = server.url.clone();
        let choice = choose_assist(&config);
        assert!(!choice.assist.enabled());
        assert!(choice.warnings.iter().any(|w| w.code == ErrorCode::Ia02));
    }

    #[test]
    fn vision_sin_modelo_avisa_y_puede_seguir_en_texto() {
        let server = MockOllama::start(MockPlan {
            tags: vec!["llama3.1:8b".into()],
            generate: "hola".into(),
            delay_ms: 0,
        });
        let mut config = Config::default();
        config.ai.enabled = true;
        config.ai.mode = "vision".into();
        config.ai.ollama_url = server.url.clone();
        let choice = choose_assist(&config);
        assert!(choice.assist.enabled());
        assert!(choice.warnings.iter().any(|w| w.code == ErrorCode::Ia03));
    }

    #[test]
    fn ollama_propone_texto() {
        let server = MockOllama::start(MockPlan {
            tags: vec!["llama3.1:8b".into()],
            generate: "ñandú".into(),
            delay_ms: 0,
        });
        let mut config = Config::default();
        config.ai.enabled = true;
        config.ai.mode = "text".into();
        config.ai.ollama_url = server.url.clone();
        let choice = choose_assist(&config);
        assert!(choice.assist.enabled());
        let suggestion = choice
            .assist
            .suggest("nandu", None)
            .unwrap()
            .expect("propuesta");
        assert_eq!(suggestion.text, "ñandú");
    }

    #[test]
    fn ollama_real_propone_si_esta_escuchando() {
        let mut config = Config::default();
        config.ai.enabled = true;
        config.ai.mode = "text".into();
        config.ai.timeout_ms = 20000;
        let choice = choose_assist(&config);
        if !choice.assist.enabled() {
            return;
        }
        let result = choice.assist.suggest("ola ke ase", None);
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn timeout_conserva_el_error() {
        let server = MockOllama::start(MockPlan {
            tags: vec!["llama3.1:8b".into()],
            generate: "tarde".into(),
            delay_ms: 800,
        });
        let mut config = Config::default();
        config.ai.enabled = true;
        config.ai.mode = "text".into();
        config.ai.timeout_ms = 500;
        config.ai.ollama_url = server.url.clone();
        let assist = OllamaAssist::new(&config.ai);
        let err = assist.suggest("hola", None).unwrap_err();
        assert_eq!(err.code, ErrorCode::Ia06);
    }

    #[test]
    fn respuesta_vacia_es_e_ia_08() {
        let server = MockOllama::start(MockPlan {
            tags: vec!["llama3.1:8b".into()],
            generate: "   ".into(),
            delay_ms: 0,
        });
        let mut config = Config::default();
        config.ai.ollama_url = server.url.clone();
        let assist = OllamaAssist::new(&config.ai);
        let err = assist.suggest("hola", None).unwrap_err();
        assert_eq!(err.code, ErrorCode::Ia08);
    }

    struct MockPlan {
        tags: Vec<String>,
        generate: String,
        delay_ms: u64,
    }

    struct MockOllama {
        url: String,
    }

    impl MockOllama {
        fn start(plan: MockPlan) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            thread::spawn(move || {
                for stream in listener.incoming().take(8) {
                    let mut stream = stream.unwrap();
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if plan.delay_ms > 0 && req.contains("/api/generate") {
                        thread::sleep(Duration::from_millis(plan.delay_ms));
                    }
                    let body = if req.contains("/api/tags") {
                        let models: Vec<_> = plan
                            .tags
                            .iter()
                            .map(|name| json!({ "name": name }))
                            .collect();
                        json!({ "models": models }).to_string()
                    } else {
                        json!({ "response": plan.generate }).to_string()
                    };
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(reply.as_bytes());
                }
            });
            Self { url }
        }
    }
}
