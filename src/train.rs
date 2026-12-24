//! Modo entrenamiento: juego de caracteres, muestras y confirmación.

use crate::config::TrainConfig;
use crate::ink::Stroke;
use crate::profile::{Profile, Sample};

/// Caracteres de `es-basic`, sin el espacio (celda vacía).
pub fn charset_es_basic() -> Vec<char> {
    let mut chars = Vec::new();
    chars.extend('a'..='z');
    chars.extend('A'..='Z');
    chars.extend([
        'á', 'é', 'í', 'ó', 'ú', 'ü', 'ñ', 'Á', 'É', 'Í', 'Ó', 'Ú', 'Ü', 'Ñ',
    ]);
    chars.extend('0'..='9');
    chars.extend([
        '.', ',', ';', ':', '¿', '?', '¡', '!', '\'', '"', '-', '_', '/', '\\', '(', ')', '[', ']',
        '{', '}', '@', '#', '&', '+', '=', '%', '*',
    ]);
    chars
}

/// Sesión de entrenamiento sobre un perfil en memoria.
#[derive(Debug)]
pub struct Trainer {
    pub profile: Profile,
    pub charset: Vec<char>,
    pub current: char,
    pub dirty: bool,
    min_samples: u32,
    samples_max: u32,
}

impl Trainer {
    pub fn new(
        profile: Profile,
        charset_name: &str,
        config: &TrainConfig,
        samples_max: u32,
    ) -> Self {
        let charset = match charset_name {
            "es-basic" => charset_es_basic(),
            _ => charset_es_basic(),
        };
        let current = charset.first().copied().unwrap_or('a');
        Self {
            profile,
            charset,
            current,
            dirty: false,
            min_samples: config.min_samples_per_char,
            samples_max: samples_max.max(1),
        }
    }

    pub fn begin(&mut self, ch: char) -> bool {
        if !self.charset.contains(&ch) {
            return false;
        }
        self.current = ch;
        true
    }

    pub fn samples_of_current(&self) -> usize {
        self.profile.samples_for(self.current)
    }

    pub fn current_ready(&self) -> bool {
        self.samples_of_current() as u32 >= self.min_samples
    }

    /// Confirma los trazos de la celda como muestra del carácter actual.
    pub fn commit_sample(&mut self, strokes: Vec<Stroke>) -> Result<usize, TrainError> {
        if strokes.is_empty() {
            return Err(TrainError::Empty);
        }
        if self.profile.read_only {
            return Err(TrainError::ReadOnly);
        }
        while self.samples_of_current() as u32 >= self.samples_max {
            if let Some(index) = self
                .profile
                .samples
                .iter()
                .position(|sample| sample.ch == self.current)
            {
                self.profile.samples.remove(index);
            } else {
                break;
            }
        }
        self.profile.push_sample(Sample {
            ch: self.current,
            strokes,
            used: 0,
        });
        self.dirty = true;
        Ok(self.samples_of_current())
    }

    pub fn reset_char(&mut self, ch: char) {
        if self.profile.read_only {
            return;
        }
        self.profile.reset_char(ch);
        self.dirty = true;
    }

    pub fn next_char(&mut self) {
        if let Some(index) = self.charset.iter().position(|ch| *ch == self.current) {
            let next = (index + 1) % self.charset.len();
            self.current = self.charset[next];
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainError {
    Empty,
    ReadOnly,
    OutsideCharset,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TrainConfig;
    use crate::ink::Point;
    use crate::profile::Profile;

    fn stroke() -> Stroke {
        let mut stroke = Stroke::new(false);
        stroke.points.push(Point {
            x: 1.0,
            y: 1.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            t_ms: 0,
        });
        stroke.points.push(Point {
            x: 8.0,
            y: 9.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            t_ms: 10,
        });
        stroke
    }

    #[test]
    fn juego_es_basic_incluye_enie_y_abre_signos() {
        let chars = charset_es_basic();
        assert!(chars.contains(&'ñ'));
        assert!(chars.contains(&'¿'));
        assert!(chars.contains(&'a'));
        assert!(!chars.contains(&' '));
    }

    #[test]
    fn confirmar_vacio_no_guarda() {
        let mut trainer = trainer();
        assert_eq!(trainer.commit_sample(Vec::new()), Err(TrainError::Empty));
        assert_eq!(trainer.profile.sample_count(), 0);
    }

    #[test]
    fn confirmar_muestra_y_reiniciar_caracter() {
        let mut trainer = trainer();
        assert!(trainer.begin('ñ'));
        assert_eq!(trainer.commit_sample(vec![stroke()]).unwrap(), 1);
        assert!(trainer.dirty);
        trainer.reset_char('ñ');
        assert_eq!(trainer.samples_of_current(), 0);
    }

    #[test]
    fn caracter_fuera_de_juego_no_entra() {
        let mut trainer = trainer();
        assert!(!trainer.begin('€'));
        assert_eq!(trainer.current, 'a');
    }

    fn trainer() -> Trainer {
        Trainer::new(Profile::default(), "es-basic", &TrainConfig::default(), 5)
    }
}
