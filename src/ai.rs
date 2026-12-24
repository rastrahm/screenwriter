//! Hueco de IA: trait `AiAssist` y la implementación nula de la fase A.

use crate::config::Config;

/// Propuesta de corrección. La fase A nunca la produce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub text: String,
}

/// Fallo del asistente. El panel conserva el texto local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiError {
    pub message: String,
}

/// Asistente enchufable. La cuadrícula y Enter no dependen de un proveedor.
pub trait AiAssist {
    fn name(&self) -> &'static str;
    fn enabled(&self) -> bool;
    fn suggest(&self, text: &str, image: Option<&[u8]>) -> Result<Option<Suggestion>, AiError>;
    fn cancel(&self);
}

/// No-op: garantiza que la escritura siga sin Ollama ni red.
#[derive(Debug, Default, Clone, Copy)]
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

/// Elige el asistente. En la fase 8 siempre es el nulo, aunque la config pida IA.
pub fn assist_for(config: &Config) -> Box<dyn AiAssist> {
    let _ = config;
    Box::new(NullAiAssist)
}

/// Texto local listo para inyectar. Si el asistente está apagado, no lo toca.
pub fn maybe_suggest(assist: &dyn AiAssist, local: &str) -> String {
    if !assist.enabled() {
        return local.to_string();
    }
    match assist.suggest(local, None) {
        Ok(Some(suggestion)) if !suggestion.text.is_empty() => suggestion.text,
        _ => local.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn nulo_apagado_no_sugiere() {
        let assist = NullAiAssist;
        assert!(!assist.enabled());
        assert_eq!(assist.suggest("hola", None).unwrap(), None);
        assert_eq!(maybe_suggest(&assist, "hola"), "hola");
    }

    #[test]
    fn defecto_elige_el_hueco_nulo() {
        let assist = assist_for(&Config::default());
        assert_eq!(assist.name(), "null");
        assert!(!assist.enabled());
    }

    #[test]
    fn aunque_pidan_ia_la_fase_8_sigue_nula() {
        let mut config = Config::default();
        config.ai.enabled = true;
        config.ai.mode = "text".into();
        let assist = assist_for(&config);
        assert!(!assist.enabled());
        assert_eq!(maybe_suggest(assist.as_ref(), "ñandú"), "ñandú");
    }
}
