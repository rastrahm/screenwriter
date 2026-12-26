//! Reconocedores $P y $N sobre las muestras del perfil.
//!
//! $P compara nubes de puntos. $N arma unistrazos con permutaciones de
//! orden y sentido, y los puntúa con $1. No se rota: en letras, `n` y `u`
//! tienen que seguir siendo distintas.

use crate::config::RecognizeConfig;
use crate::ink::Stroke;
use crate::recognize::{
    Recognition, RecognizeInput, Recognizer, finish_candidates, samples_to_compare,
};

const CLOUD_N: usize = 32;
const UNI_N: usize = 64;
const MIN_MATCH: u32 = 20;
const N_MAX_STROKES: usize = 3;

/// Motor $P / $N. Usa el mismo perfil entrenado que el motor actual.
#[derive(Debug, Clone)]
pub struct PnRecognizer {
    samples_max: u32,
    candidates: u32,
    low_confidence: u32,
    min_strength: u32,
}

impl PnRecognizer {
    pub fn from_config(config: &RecognizeConfig) -> Self {
        Self {
            samples_max: config.samples_max.max(1),
            candidates: config.candidates.max(2),
            low_confidence: config.low_confidence,
            min_strength: config.min_strength,
        }
    }
}

impl Recognizer for PnRecognizer {
    fn name(&self) -> &'static str {
        "pn"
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

        let Some(cloud) = Cloud::from_strokes(input.strokes) else {
            return Recognition::none();
        };
        let unistrokes = if input.strokes.len() <= N_MAX_STROKES {
            unistrokes_from(input.strokes)
        } else {
            Vec::new()
        };

        let mut best_for_char: Vec<(char, u32)> = Vec::new();
        for sample in samples_to_compare(input.profile, self.samples_max) {
            let Some(sample_cloud) = Cloud::from_strokes(&sample.strokes) else {
                continue;
            };
            let mut score = cloud_score(&cloud, &sample_cloud);
            if sample.strokes.len() <= N_MAX_STROKES && !unistrokes.is_empty() {
                let n_score = n_best(&unistrokes, &sample.strokes);
                score = score.max(n_score);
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

        finish_candidates(
            best_for_char,
            self.candidates,
            self.low_confidence,
            self.min_strength,
        )
    }
}

#[derive(Clone)]
struct Cloud {
    points: Vec<(f32, f32, u8)>,
}

impl Cloud {
    fn from_strokes(strokes: &[Stroke]) -> Option<Self> {
        let mut raw: Vec<(f32, f32, u8)> = Vec::new();
        for (id, stroke) in strokes.iter().enumerate() {
            if stroke.points.is_empty() {
                continue;
            }
            let sid = id.min(255) as u8;
            if stroke.points.len() == 1 {
                let p = &stroke.points[0];
                raw.push((p.x, p.y, sid));
                continue;
            }
            for point in &stroke.points {
                raw.push((point.x, point.y, sid));
            }
        }
        if raw.is_empty() {
            return None;
        }
        let resampled = resample_cloud(&raw, CLOUD_N);
        Some(Self {
            points: normalize_cloud(&resampled),
        })
    }
}

fn resample_cloud(points: &[(f32, f32, u8)], n: usize) -> Vec<(f32, f32, u8)> {
    if points.is_empty() {
        return vec![(0.0, 0.0, 0); n];
    }
    let length = cloud_path_length(points);
    if length <= f32::EPSILON {
        return vec![points[0]; n];
    }
    let interval = length / (n.saturating_sub(1).max(1) as f32);
    let mut work = points.to_vec();
    let mut out = vec![work[0]];
    let mut acc = 0.0;
    let mut i = 1;
    while i < work.len() && out.len() < n {
        if work[i].2 != work[i - 1].2 {
            out.push(work[i]);
            acc = 0.0;
            i += 1;
            continue;
        }
        let d = dist2(work[i - 1], work[i]);
        if acc + d >= interval && d > f32::EPSILON {
            let t = (interval - acc) / d;
            let q = (
                work[i - 1].0 + t * (work[i].0 - work[i - 1].0),
                work[i - 1].1 + t * (work[i].1 - work[i - 1].1),
                work[i].2,
            );
            out.push(q);
            work[i - 1] = q;
            acc = 0.0;
            continue;
        }
        acc += d;
        i += 1;
    }
    while out.len() < n {
        out.push(*work.last().unwrap_or(&work[0]));
    }
    out.truncate(n);
    out
}

fn cloud_path_length(points: &[(f32, f32, u8)]) -> f32 {
    let mut length = 0.0;
    for i in 1..points.len() {
        if points[i].2 == points[i - 1].2 {
            length += dist2(points[i - 1], points[i]);
        }
    }
    length
}

fn normalize_cloud(points: &[(f32, f32, u8)]) -> Vec<(f32, f32, u8)> {
    let (min_x, min_y, max_x, max_y) = bounds_cloud(points);
    let size = (max_x - min_x).max(max_y - min_y).max(1.0);
    let mut scaled: Vec<(f32, f32, u8)> = points
        .iter()
        .map(|p| ((p.0 - min_x) / size, (p.1 - min_y) / size, p.2))
        .collect();
    let (cx, cy) = centroid_cloud(&scaled);
    for point in &mut scaled {
        point.0 -= cx;
        point.1 -= cy;
    }
    scaled
}

fn bounds_cloud(points: &[(f32, f32, u8)]) -> (f32, f32, f32, f32) {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for &(x, y, _) in points {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    (min_x, min_y, max_x, max_y)
}

fn centroid_cloud(points: &[(f32, f32, u8)]) -> (f32, f32) {
    let n = points.len().max(1) as f32;
    let (sx, sy) = points
        .iter()
        .fold((0.0, 0.0), |acc, p| (acc.0 + p.0, acc.1 + p.1));
    (sx / n, sy / n)
}

fn dist2(a: (f32, f32, u8), b: (f32, f32, u8)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn cloud_score(input: &Cloud, sample: &Cloud) -> u32 {
    let d = greedy_cloud_match(&input.points, &sample.points)
        .min(greedy_cloud_match(&sample.points, &input.points));
    score_from_distance(d, 1.15)
}

fn greedy_cloud_match(a: &[(f32, f32, u8)], b: &[(f32, f32, u8)]) -> f32 {
    let n = a.len().min(b.len());
    if n == 0 {
        return f32::MAX;
    }
    let step = ((n as f32).sqrt().floor() as usize).max(1);
    let mut best = f32::MAX;
    let mut i = 0;
    while i < n {
        best = best.min(cloud_distance(a, b, i));
        best = best.min(cloud_distance(b, a, i));
        i += step;
    }
    best
}

fn cloud_distance(a: &[(f32, f32, u8)], b: &[(f32, f32, u8)], start: usize) -> f32 {
    let n = a.len().min(b.len());
    let mut matched = vec![false; n];
    let mut sum = 0.0;
    let mut i = start;
    loop {
        let mut best_j = 0;
        let mut best_d = f32::MAX;
        for (j, matched_j) in matched.iter().enumerate().take(n) {
            if *matched_j {
                continue;
            }
            let d = dist2(a[i], b[j]);
            if d < best_d {
                best_d = d;
                best_j = j;
            }
        }
        matched[best_j] = true;
        let weight = 1.0 - (((i + n - start) % n) as f32) / n as f32;
        sum += weight * best_d;
        i = (i + 1) % n;
        if i == start {
            break;
        }
    }
    sum
}

fn unistrokes_from(strokes: &[Stroke]) -> Vec<Vec<(f32, f32)>> {
    let parts: Vec<Vec<(f32, f32)>> = strokes
        .iter()
        .filter(|stroke| !stroke.points.is_empty())
        .map(|stroke| stroke.points.iter().map(|p| (p.x, p.y)).collect())
        .collect();
    if parts.is_empty() || parts.len() > N_MAX_STROKES {
        return Vec::new();
    }
    let mut out = Vec::new();
    permute_strokes(
        &parts,
        &mut Vec::new(),
        &mut vec![false; parts.len()],
        &mut out,
    );
    out.into_iter()
        .map(|points| normalize_unistroke(&resample_line(&points, UNI_N)))
        .collect()
}

fn permute_strokes(
    parts: &[Vec<(f32, f32)>],
    current: &mut Vec<Vec<(f32, f32)>>,
    used: &mut [bool],
    out: &mut Vec<Vec<(f32, f32)>>,
) {
    if current.len() == parts.len() {
        let mut dirs = vec![false; current.len()];
        emit_directions(current, &mut dirs, 0, out);
        return;
    }
    for i in 0..parts.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        current.push(parts[i].clone());
        permute_strokes(parts, current, used, out);
        current.pop();
        used[i] = false;
    }
}

fn emit_directions(
    parts: &[Vec<(f32, f32)>],
    reverse: &mut [bool],
    index: usize,
    out: &mut Vec<Vec<(f32, f32)>>,
) {
    if index == parts.len() {
        let mut joined = Vec::new();
        for (i, stroke) in parts.iter().enumerate() {
            if reverse[i] {
                joined.extend(stroke.iter().rev().copied());
            } else {
                joined.extend(stroke.iter().copied());
            }
        }
        out.push(joined);
        return;
    }
    reverse[index] = false;
    emit_directions(parts, reverse, index + 1, out);
    reverse[index] = true;
    emit_directions(parts, reverse, index + 1, out);
}

fn n_best(input: &[Vec<(f32, f32)>], sample_strokes: &[Stroke]) -> u32 {
    let templates = unistrokes_from(sample_strokes);
    if input.is_empty() || templates.is_empty() {
        return 0;
    }
    let mut best = f32::MAX;
    for ink in input {
        for template in &templates {
            best = best.min(path_distance(ink, template));
        }
    }
    score_from_distance(best, 0.55)
}

fn resample_line(points: &[(f32, f32)], n: usize) -> Vec<(f32, f32)> {
    if points.is_empty() {
        return vec![(0.0, 0.0); n];
    }
    if points.len() == 1 {
        return vec![points[0]; n];
    }
    let mut lengths = vec![0.0];
    for pair in points.windows(2) {
        lengths.push(
            lengths.last().copied().unwrap_or(0.0)
                + (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1),
        );
    }
    let total = *lengths.last().unwrap_or(&0.0);
    if total <= f32::EPSILON {
        return vec![points[0]; n];
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let target = total * (i as f32) / ((n - 1) as f32);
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

fn normalize_unistroke(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for &(x, y) in points {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    let size = (max_x - min_x).max(max_y - min_y).max(1.0);
    let mut scaled: Vec<(f32, f32)> = points
        .iter()
        .map(|p| ((p.0 - min_x) / size, (p.1 - min_y) / size))
        .collect();
    let n = scaled.len().max(1) as f32;
    let (sx, sy) = scaled
        .iter()
        .fold((0.0, 0.0), |acc, p| (acc.0 + p.0, acc.1 + p.1));
    let (cx, cy) = (sx / n, sy / n);
    for point in &mut scaled {
        point.0 -= cx;
        point.1 -= cy;
    }
    scaled
}

fn path_distance(a: &[(f32, f32)], b: &[(f32, f32)]) -> f32 {
    let n = a.len().min(b.len()).max(1);
    let mut sum = 0.0;
    for i in 0..n {
        sum += (a[i].0 - b[i].0).hypot(a[i].1 - b[i].1);
    }
    sum / n as f32
}

fn score_from_distance(distance: f32, scale: f32) -> u32 {
    ((1.0 - distance / scale).clamp(0.0, 1.0) * 100.0).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::RecognizeConfig;
    use crate::profile::{Profile, Sample};
    use crate::recognize::{RecognizeInput, stroke_from_xy};

    fn recognizer() -> PnRecognizer {
        PnRecognizer::from_config(&RecognizeConfig {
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
        profile
    }

    #[test]
    fn nube_distingue_ele_y_o() {
        let rec = recognizer();
        let ink = vec![line(30.0, 10.0, 31.0, 42.0)];
        let out = rec.recognize(RecognizeInput {
            strokes: &ink,
            profile: &profile_lo(),
            prev: None,
        });
        assert_eq!(out.best, Some('l'));
        let ink_o = vec![circle(40.0, 30.0, 10.0)];
        let out_o = rec.recognize(RecognizeInput {
            strokes: &ink_o,
            profile: &profile_lo(),
            prev: None,
        });
        assert_eq!(out_o.best, Some('o'));
    }

    #[test]
    fn perfil_vacio_no_inventa() {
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
}
