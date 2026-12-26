//! Reconocimiento local por trazos entrenados.
//!
//! No compara matrices de píxeles. Cada muestra y cada celda se tratan como
//! polilíneas: se normalizan, se emparejan los trazos y se puntúan con varios
//! motores (puntos clave, distancia media, ángulo medio y, si está activo,
//! contexto de letra). El resultado es un carácter, una confianza 0–100 y
//! una lista de candidatos.

use std::path::Path;

use crate::cnn::{self, CnnRecognizer};
use crate::config::RecognizeConfig;
use crate::dollar::PnRecognizer;
use crate::ink::Stroke;
use crate::profile::{Profile, Sample};

const RESAMPLE: usize = 16;
const MIN_MATCH: u32 = 20;

/// Un candidato ordenado de mayor a menor confianza.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub ch: char,
    pub confidence: u32,
}

/// Salida del reconocedor para una celda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recognition {
    pub best: Option<char>,
    pub candidates: Vec<Candidate>,
    pub confidence: u32,
    pub strength: u32,
    pub doubtful: bool,
    pub empty_profile: bool,
}

impl Recognition {
    pub fn none() -> Self {
        Self {
            best: None,
            candidates: Vec::new(),
            confidence: 0,
            strength: 0,
            doubtful: false,
            empty_profile: false,
        }
    }
}

/// Entrada de una celda lista para reconocer.
pub struct RecognizeInput<'a> {
    pub strokes: &'a [Stroke],
    pub profile: &'a Profile,
    pub prev: Option<char>,
}

/// Contrato del motor. La cuadrícula no depende de cómo se comparan los trazos.
pub trait Recognizer {
    fn name(&self) -> &'static str;
    fn recognize(&self, input: RecognizeInput<'_>) -> Recognition;
}

/// Arma el motor pedido en `recognize.backend`.
pub fn make_recognizer(
    config: &RecognizeConfig,
    profile: &Profile,
    cnn_cache: Option<&Path>,
) -> Box<dyn Recognizer> {
    match config.backend.as_str() {
        "pn" => Box::new(PnRecognizer::from_config(config)),
        "cnn" => Box::new(CnnRecognizer::from_profile(config, profile, cnn_cache)),
        _ => Box::new(StrokeRecognizer::from_config(config)),
    }
}

pub(crate) fn samples_to_compare(profile: &Profile, samples_max: u32) -> Vec<&Sample> {
    let mut out = Vec::new();
    let mut seen: Vec<(char, u32)> = Vec::new();
    for sample in profile.samples.iter().rev() {
        let count = seen
            .iter_mut()
            .find(|(ch, _)| *ch == sample.ch)
            .map(|(_, n)| n);
        match count {
            Some(n) if *n >= samples_max => continue,
            Some(n) => *n += 1,
            None => seen.push((sample.ch, 1)),
        }
        out.push(sample);
    }
    out
}

pub(crate) fn finish_candidates(
    mut best_for_char: Vec<(char, u32)>,
    candidates: u32,
    low_confidence: u32,
    min_strength: u32,
) -> Recognition {
    best_for_char.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let candidates: Vec<Candidate> = best_for_char
        .into_iter()
        .take(candidates as usize)
        .map(|(ch, confidence)| Candidate { ch, confidence })
        .collect();
    let Some(first) = candidates.first() else {
        return Recognition {
            doubtful: true,
            ..Recognition::none()
        };
    };
    let second = candidates.get(1).map(|c| c.confidence).unwrap_or(0);
    let strength = first.confidence.saturating_sub(second);
    let doubtful = first.confidence < low_confidence || strength < min_strength;
    Recognition {
        best: Some(first.ch),
        confidence: first.confidence,
        strength,
        doubtful,
        empty_profile: false,
        candidates,
    }
}

/// Caché de la CNN junto a los datos del usuario.
pub fn cnn_cache_in(data_dir: &Path) -> std::path::PathBuf {
    cnn::cache_path(data_dir)
}

/// Motor de la fase A: compara la tinta con las muestras del perfil.
#[derive(Debug, Clone)]
pub struct StrokeRecognizer {
    samples_max: u32,
    candidates: u32,
    low_confidence: u32,
    min_strength: u32,
    ignore_stroke_count: bool,
    word_context: bool,
}

impl StrokeRecognizer {
    pub fn from_config(config: &RecognizeConfig) -> Self {
        Self {
            samples_max: config.samples_max.max(1),
            candidates: config.candidates.max(2),
            low_confidence: config.low_confidence,
            min_strength: config.min_strength,
            ignore_stroke_count: config.ignore_stroke_count,
            word_context: config.word_context,
        }
    }
}

impl Recognizer for StrokeRecognizer {
    fn name(&self) -> &'static str {
        "strokes"
    }

    fn recognize(&self, input: RecognizeInput<'_>) -> Recognition {
        if input.strokes.is_empty() {
            return Recognition::none();
        }
        if input.profile.samples.is_empty() {
            return Recognition {
                empty_profile: true,
                doubtful: true,
                ..Recognition::none()
            };
        }

        let Some(ink) = Glyph::from_strokes(input.strokes) else {
            return Recognition::none();
        };

        let mut best_for_char: Vec<(char, u32)> = Vec::new();
        for sample in samples_to_compare(input.profile, self.samples_max) {
            let Some(glyph) = Glyph::from_strokes(&sample.strokes) else {
                continue;
            };
            if !self.ignore_stroke_count && ink.strokes.len() != glyph.strokes.len() {
                continue;
            }
            let mut score = score_glyphs(&ink, &glyph);
            if self.word_context {
                score = score.saturating_add(context_bonus(input.prev, sample.ch));
                score = score.min(100);
            }
            if score < MIN_MATCH {
                continue;
            }
            match best_for_char.iter_mut().find(|(ch, _)| *ch == sample.ch) {
                Some((_, current)) => {
                    if score > *current {
                        *current = score;
                    }
                }
                None => best_for_char.push((sample.ch, score)),
            }
        }

        best_for_char.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let candidates: Vec<Candidate> = best_for_char
            .into_iter()
            .take(self.candidates as usize)
            .map(|(ch, confidence)| Candidate { ch, confidence })
            .collect();

        let Some(first) = candidates.first() else {
            return Recognition {
                doubtful: true,
                ..Recognition::none()
            };
        };
        let second = candidates.get(1).map(|c| c.confidence).unwrap_or(0);
        let strength = first.confidence.saturating_sub(second);
        let doubtful = first.confidence < self.low_confidence || strength < self.min_strength;
        Recognition {
            best: Some(first.ch),
            confidence: first.confidence,
            strength,
            doubtful,
            empty_profile: false,
            candidates,
        }
    }
}

/// Carácter ya normalizado: origen en el centro de la caja y lado mayor = 1.
#[derive(Debug, Clone)]
struct Glyph {
    strokes: Vec<Poly>,
    aspect: f32,
}

#[derive(Debug, Clone)]
struct Poly {
    points: Vec<(f32, f32)>,
    start: (f32, f32),
    mid: (f32, f32),
    end: (f32, f32),
    center: (f32, f32),
}

impl Glyph {
    fn from_strokes(strokes: &[Stroke]) -> Option<Self> {
        let mut raw: Vec<Vec<(f32, f32)>> = strokes
            .iter()
            .filter(|stroke| !stroke.points.is_empty())
            .map(|stroke| stroke.points.iter().map(|p| (p.x, p.y)).collect())
            .collect();
        if raw.is_empty() {
            return None;
        }

        let (min_x, min_y, max_x, max_y) = bounds(&raw);
        let width = (max_x - min_x).max(1.0);
        let height = (max_y - min_y).max(1.0);
        let scale = width.max(height);
        let aspect = width / height;
        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;

        for stroke in &mut raw {
            for point in stroke.iter_mut() {
                point.0 = (point.0 - cx) / scale;
                point.1 = (point.1 - cy) / scale;
            }
        }

        let strokes = raw.into_iter().map(Poly::from_points).collect();
        Some(Self { strokes, aspect })
    }
}

impl Poly {
    fn from_points(points: Vec<(f32, f32)>) -> Self {
        let resampled = resample(&points, RESAMPLE);
        let start = resampled[0];
        let end = resampled[resampled.len() - 1];
        let mid = resampled[resampled.len() / 2];
        let center = centroid(&resampled);
        Self {
            points: resampled,
            start,
            mid,
            end,
            center,
        }
    }

    fn reversed(&self) -> Self {
        let mut points = self.points.clone();
        points.reverse();
        Self::from_points(points)
    }
}

fn bounds(strokes: &[Vec<(f32, f32)>]) -> (f32, f32, f32, f32) {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for stroke in strokes {
        for &(x, y) in stroke {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    (min_x, min_y, max_x, max_y)
}

fn resample(points: &[(f32, f32)], count: usize) -> Vec<(f32, f32)> {
    if points.is_empty() {
        return vec![(0.0, 0.0); count];
    }
    if points.len() == 1 {
        return vec![points[0]; count];
    }
    let mut lengths = vec![0.0];
    for pair in points.windows(2) {
        let dx = pair[1].0 - pair[0].0;
        let dy = pair[1].1 - pair[0].1;
        lengths.push(lengths.last().copied().unwrap_or(0.0) + dx.hypot(dy));
    }
    let total = *lengths.last().unwrap_or(&0.0);
    if total <= f32::EPSILON {
        return vec![points[0]; count];
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let target = total * (i as f32) / ((count - 1) as f32);
        let mut j = 1;
        while j < lengths.len() && lengths[j] < target {
            j += 1;
        }
        let j = j.min(points.len() - 1);
        let prev = j - 1;
        let span = (lengths[j] - lengths[prev]).max(f32::EPSILON);
        let t = ((target - lengths[prev]) / span).clamp(0.0, 1.0);
        out.push((
            points[prev].0 + (points[j].0 - points[prev].0) * t,
            points[prev].1 + (points[j].1 - points[prev].1) * t,
        ));
    }
    out
}

fn centroid(points: &[(f32, f32)]) -> (f32, f32) {
    let n = points.len().max(1) as f32;
    let (sx, sy) = points
        .iter()
        .fold((0.0, 0.0), |acc, p| (acc.0 + p.0, acc.1 + p.1));
    (sx / n, sy / n)
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Empareja cada trazo de entrada con el de la muestra más cercano.
/// El orden de los trazos puede cambiar; también se prueba el sentido inverso.
fn map_strokes(input: &Glyph, sample: &Glyph) -> Vec<(Poly, Poly)> {
    let mut used = vec![false; sample.strokes.len()];
    let mut pairs = Vec::new();
    let mut order: Vec<usize> = (0..input.strokes.len()).collect();
    order.sort_by(|&a, &b| {
        stroke_span(&input.strokes[b])
            .partial_cmp(&stroke_span(&input.strokes[a]))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for index in order {
        let ink = &input.strokes[index];
        let mut best: Option<(usize, bool, f32)> = None;
        for (j, sample_stroke) in sample.strokes.iter().enumerate() {
            if used[j] && sample.strokes.len() == input.strokes.len() {
                continue;
            }
            let forward = dist(ink.center, sample_stroke.center);
            let reverse_stroke = sample_stroke.reversed();
            let reverse = dist(ink.start, reverse_stroke.start) + dist(ink.end, reverse_stroke.end);
            let forward_ends =
                dist(ink.start, sample_stroke.start) + dist(ink.end, sample_stroke.end);
            let (rev, score) = if reverse < forward_ends {
                (true, forward + reverse * 0.15)
            } else {
                (false, forward + forward_ends * 0.15)
            };
            if best.map(|(_, _, current)| score < current).unwrap_or(true) {
                best = Some((j, rev, score));
            }
        }
        if let Some((j, rev, _)) = best {
            used[j] = true;
            let mapped = if rev {
                sample.strokes[j].reversed()
            } else {
                sample.strokes[j].clone()
            };
            pairs.push((ink.clone(), mapped));
        }
    }
    pairs
}

fn stroke_span(stroke: &Poly) -> f32 {
    stroke
        .points
        .windows(2)
        .map(|pair| dist(pair[0], pair[1]))
        .sum()
}

fn score_glyphs(input: &Glyph, sample: &Glyph) -> u32 {
    let pairs = map_strokes(input, sample);
    if pairs.is_empty() {
        return 0;
    }
    let prep = engine_prep(input, sample, &pairs);
    let distance = engine_distance(&pairs);
    let angle = engine_angle(&pairs);
    let unmatched = input.strokes.len().abs_diff(sample.strokes.len()) as u32;
    let penalty = unmatched.saturating_mul(8);
    let raw = (prep * 25 + distance * 45 + angle * 30) / 100;
    raw.saturating_sub(penalty)
}

fn engine_prep(input: &Glyph, sample: &Glyph, pairs: &[(Poly, Poly)]) -> u32 {
    let mut acc = 0.0;
    for (ink, mapped) in pairs {
        acc += dist(ink.start, mapped.start);
        acc += dist(ink.mid, mapped.mid);
        acc += dist(ink.end, mapped.end);
    }
    let mean = acc / (pairs.len() as f32 * 3.0);
    let aspect = (input.aspect - sample.aspect).abs() / input.aspect.max(sample.aspect).max(0.2);
    score_from_error(mean + aspect * 0.25, 0.55)
}

fn engine_distance(pairs: &[(Poly, Poly)]) -> u32 {
    let mut acc = 0.0;
    let mut n = 0.0_f32;
    for (ink, mapped) in pairs {
        for (a, b) in ink.points.iter().zip(mapped.points.iter()) {
            acc += dist(*a, *b);
            n += 1.0;
        }
    }
    score_from_error(acc / n.max(1.0), 0.42)
}

fn engine_angle(pairs: &[(Poly, Poly)]) -> u32 {
    let mut acc = 0.0;
    let mut n = 0.0_f32;
    for (ink, mapped) in pairs {
        for i in 0..ink.points.len().saturating_sub(1) {
            let a = segment_angle(ink.points[i], ink.points[i + 1]);
            let b = segment_angle(mapped.points[i], mapped.points[i + 1]);
            acc += angle_delta(a, b);
            n += 1.0;
        }
    }
    let mean = acc / n.max(1.0);
    ((1.0 - mean / std::f32::consts::PI).clamp(0.0, 1.0) * 100.0).round() as u32
}

fn segment_angle(a: (f32, f32), b: (f32, f32)) -> f32 {
    (b.1 - a.1).atan2(b.0 - a.0)
}

fn angle_delta(a: f32, b: f32) -> f32 {
    let mut d = (a - b).abs();
    if d > std::f32::consts::PI {
        d = std::f32::consts::TAU - d;
    }
    d
}

fn score_from_error(error: f32, scale: f32) -> u32 {
    ((1.0 - error / scale).clamp(0.0, 1.0) * 100.0).round() as u32
}

/// Prior suave de español. Solo desempata; no pisa una forma clara.
fn context_bonus(prev: Option<char>, ch: char) -> u32 {
    let letter = ch.to_lowercase().next().unwrap_or(ch);
    let unigram = match letter {
        'e' | 'a' | 'o' | 's' | 'n' | 'r' => 4,
        'i' | 'l' | 'd' | 't' | 'c' | 'u' => 3,
        'm' | 'p' | 'b' | 'g' | 'y' | 'q' => 2,
        'h' | 'f' | 'v' | 'j' | 'ñ' | 'z' => 1,
        _ => 0,
    };
    let bigram = match (prev.map(|c| c.to_lowercase().next().unwrap_or(c)), letter) {
        (Some('d'), 'e')
        | (Some('e'), 'n')
        | (Some('e'), 'l')
        | (Some('l'), 'a')
        | (Some('e'), 's')
        | (Some('q'), 'u')
        | (Some('u'), 'e')
        | (Some('o'), 's')
        | (Some('a'), 's')
        | (Some('c'), 'i')
        | (Some('n'), 't') => 6,
        _ => 0,
    };
    unigram + bigram
}

/// Construye un trazo de prueba a partir de puntos (x, y).
#[cfg(test)]
pub fn stroke_from_xy(points: &[(f32, f32)]) -> Stroke {
    let mut stroke = Stroke::new(false);
    for (i, &(x, y)) in points.iter().enumerate() {
        stroke.points.push(crate::ink::Point {
            x,
            y,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            t_ms: i as u32 * 8,
        });
    }
    stroke
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::RecognizeConfig;
    use crate::profile::{Profile, Sample};

    fn recognizer() -> StrokeRecognizer {
        StrokeRecognizer::from_config(&RecognizeConfig {
            word_context: false,
            ..RecognizeConfig::default()
        })
    }

    fn line(x0: f32, y0: f32, x1: f32, y1: f32) -> Stroke {
        let mut pts = Vec::new();
        for i in 0..12 {
            let t = i as f32 / 11.0;
            pts.push((x0 + (x1 - x0) * t, y0 + (y1 - y0) * t));
        }
        stroke_from_xy(&pts)
    }

    fn circle(cx: f32, cy: f32, r: f32) -> Stroke {
        let mut pts = Vec::new();
        for i in 0..20 {
            let a = std::f32::consts::TAU * (i as f32) / 19.0;
            pts.push((cx + r * a.cos(), cy + r * a.sin()));
        }
        stroke_from_xy(&pts)
    }

    fn profile_lo() -> Profile {
        let mut profile = Profile::default();
        profile.push_sample(Sample {
            ch: 'l',
            strokes: vec![line(20.0, 8.0, 22.0, 40.0)],
            used: 0,
        });
        profile.push_sample(Sample {
            ch: 'o',
            strokes: vec![circle(24.0, 24.0, 12.0)],
            used: 0,
        });
        profile.push_sample(Sample {
            ch: 'i',
            strokes: vec![line(20.0, 16.0, 21.0, 40.0), line(20.0, 8.0, 21.0, 10.0)],
            used: 0,
        });
        profile
    }

    #[test]
    fn misma_forma_reconoce_ele() {
        let rec = recognizer();
        let ink = vec![line(30.0, 10.0, 31.0, 42.0)];
        let out = rec.recognize(RecognizeInput {
            strokes: &ink,
            profile: &profile_lo(),
            prev: None,
        });
        assert_eq!(out.best, Some('l'));
        assert!(out.confidence >= 55, "confianza {}", out.confidence);
        assert!(!out.doubtful);
    }

    #[test]
    fn circulo_no_se_confunde_con_ele() {
        let rec = recognizer();
        let ink = vec![circle(40.0, 30.0, 10.0)];
        let out = rec.recognize(RecognizeInput {
            strokes: &ink,
            profile: &profile_lo(),
            prev: None,
        });
        assert_eq!(out.best, Some('o'));
    }

    #[test]
    fn i_pide_dos_trazos() {
        let rec = recognizer();
        let ink = vec![line(18.0, 18.0, 19.0, 40.0), line(18.0, 8.0, 19.0, 11.0)];
        let out = rec.recognize(RecognizeInput {
            strokes: &ink,
            profile: &profile_lo(),
            prev: None,
        });
        assert_eq!(out.best, Some('i'));
    }

    #[test]
    fn perfil_vacio_marca_e_rec_04() {
        let rec = recognizer();
        let ink = vec![line(10.0, 10.0, 12.0, 30.0)];
        let out = rec.recognize(RecognizeInput {
            strokes: &ink,
            profile: &Profile::default(),
            prev: None,
        });
        assert!(out.empty_profile);
        assert!(out.best.is_none());
    }

    #[test]
    fn celda_vacia_no_inventa_caracter() {
        let rec = recognizer();
        let out = rec.recognize(RecognizeInput {
            strokes: &[],
            profile: &profile_lo(),
            prev: None,
        });
        assert!(out.best.is_none());
        assert!(!out.empty_profile);
    }

    #[test]
    fn candidatos_salen_ordenados() {
        let rec = recognizer();
        let ink = vec![line(20.0, 8.0, 22.0, 40.0)];
        let out = rec.recognize(RecognizeInput {
            strokes: &ink,
            profile: &profile_lo(),
            prev: None,
        });
        assert!(!out.candidates.is_empty());
        assert_eq!(out.candidates[0].ch, 'l');
        for pair in out.candidates.windows(2) {
            assert!(pair[0].confidence >= pair[1].confidence);
        }
    }

    #[test]
    fn ignora_el_numero_de_trazos_si_se_pide() {
        let rec = StrokeRecognizer::from_config(&RecognizeConfig {
            ignore_stroke_count: true,
            word_context: false,
            low_confidence: 1,
            min_strength: 0,
            ..RecognizeConfig::default()
        });
        let ink = vec![line(20.0, 8.0, 22.0, 40.0)];
        let out = rec.recognize(RecognizeInput {
            strokes: &ink,
            profile: &profile_lo(),
            prev: None,
        });
        assert!(out.best.is_some());
    }
}
