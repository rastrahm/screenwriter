#![allow(clippy::needless_range_loop, clippy::too_many_arguments)]

//! CNN de caracteres: rasteriza la celda y clasifica con una red chica.
//!
//! Se entrena con las muestras del perfil y con glifos de una fuente del
//! sistema, para cubrir el juego `es-basic`. Los pesos se guardan en disco.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use gtk4::cairo::{Context, FontSlant, FontWeight, Format, ImageSurface};

use crate::config::RecognizeConfig;
use crate::ink::Stroke;
use crate::profile::Profile;
use crate::recognize::{Recognition, RecognizeInput, Recognizer, finish_candidates};
use crate::train::charset_es_basic;

const IMG: usize = 28;
const MAGIC: &[u8; 8] = b"SWCNN001";
const CONV1: usize = 8;
const CONV2: usize = 16;
const HIDDEN: usize = 80;
const EPOCHS: usize = 10;

/// Motor CNN. Si el entrenamiento falla, `ready` queda en falso.
pub struct CnnRecognizer {
    candidates: u32,
    low_confidence: u32,
    min_strength: u32,
    net: Option<Network>,
}

impl CnnRecognizer {
    pub fn from_profile(config: &RecognizeConfig, profile: &Profile, cache: Option<&Path>) -> Self {
        let hash = profile_hash(profile);
        let net = cache
            .and_then(|path| Network::load(path, hash).ok())
            .or_else(|| {
                let trained = Network::train(profile, true)?;
                if let Some(path) = cache {
                    let _ = trained.save(path, hash);
                }
                Some(trained)
            });
        Self {
            candidates: config.candidates.max(2),
            low_confidence: config.low_confidence,
            min_strength: config.min_strength,
            net,
        }
    }

    pub fn ready(&self) -> bool {
        self.net.is_some()
    }
}

impl Recognizer for CnnRecognizer {
    fn name(&self) -> &'static str {
        "cnn"
    }

    fn recognize(&self, input: RecognizeInput<'_>) -> Recognition {
        if input.strokes.is_empty() {
            return Recognition::none();
        }
        let Some(net) = &self.net else {
            return Recognition {
                doubtful: true,
                empty_profile: input.profile.samples.is_empty(),
                ..Recognition::none()
            };
        };
        let image = rasterize_strokes(input.strokes);
        let probs = net.predict(&image);
        let mut scored: Vec<(char, u32)> = net
            .classes
            .iter()
            .copied()
            .zip(probs.iter().copied())
            .map(|(ch, p)| (ch, (p * 100.0).round() as u32))
            .collect();
        scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        finish_candidates(
            scored,
            self.candidates,
            self.low_confidence,
            self.min_strength,
        )
    }
}

struct Network {
    classes: Vec<char>,
    conv1_w: Vec<f32>,
    conv1_b: Vec<f32>,
    conv2_w: Vec<f32>,
    conv2_b: Vec<f32>,
    fc1_w: Vec<f32>,
    fc1_b: Vec<f32>,
    fc2_w: Vec<f32>,
    fc2_b: Vec<f32>,
}

impl Network {
    fn train(profile: &Profile, with_fonts: bool) -> Option<Self> {
        let mut samples = Vec::new();
        for sample in &profile.samples {
            samples.push((sample.ch, rasterize_strokes(&sample.strokes)));
            samples.push((
                sample.ch,
                shift_image(&rasterize_strokes(&sample.strokes), 1, 0),
            ));
            samples.push((
                sample.ch,
                shift_image(&rasterize_strokes(&sample.strokes), -1, 0),
            ));
        }
        if with_fonts {
            for ch in charset_es_basic() {
                if let Some(image) = rasterize_char(ch) {
                    samples.push((ch, image.clone()));
                    samples.push((ch, shift_image(&image, 1, 1)));
                }
            }
        }
        if samples.is_empty() {
            return None;
        }
        let mut classes: Vec<char> = samples.iter().map(|(ch, _)| *ch).collect();
        classes.sort_unstable();
        classes.dedup();
        let mut net = Self::random(classes);
        let mut rng = 0xC0FFEE_u64;
        for _ in 0..EPOCHS {
            shuffle(&mut samples, &mut rng);
            for (ch, image) in &samples {
                let Some(label) = net.classes.iter().position(|c| c == ch) else {
                    continue;
                };
                net.sgd(image, label, 0.02);
            }
        }
        Some(net)
    }

    fn random(classes: Vec<char>) -> Self {
        let n = classes.len().max(1);
        let mut rng = 0xA5A5_1234_u64;
        Self {
            conv1_w: rand_vec(CONV1 * 9, 0.25, &mut rng),
            conv1_b: vec![0.0; CONV1],
            conv2_w: rand_vec(CONV2 * CONV1 * 9, 0.18, &mut rng),
            conv2_b: vec![0.0; CONV2],
            fc1_w: rand_vec(HIDDEN * 5 * 5 * CONV2, 0.08, &mut rng),
            fc1_b: vec![0.0; HIDDEN],
            fc2_w: rand_vec(n * HIDDEN, 0.12, &mut rng),
            fc2_b: vec![0.0; n],
            classes,
        }
    }

    fn predict(&self, image: &[f32]) -> Vec<f32> {
        softmax(&self.forward(image).logits)
    }

    fn sgd(&mut self, image: &[f32], label: usize, lr: f32) {
        let fwd = self.forward(image);
        let mut probs = softmax(&fwd.logits);
        if label < probs.len() {
            probs[label] -= 1.0;
        }

        let nclass = self.classes.len();
        let mut d_hidden = vec![0.0; HIDDEN];
        for o in 0..nclass {
            let g = probs[o];
            self.fc2_b[o] -= lr * g;
            for h in 0..HIDDEN {
                let idx = o * HIDDEN + h;
                d_hidden[h] += g * self.fc2_w[idx];
                self.fc2_w[idx] -= lr * g * fwd.hidden[h];
            }
        }
        for h in 0..HIDDEN {
            if fwd.hidden[h] <= 0.0 {
                d_hidden[h] = 0.0;
            }
            self.fc1_b[h] -= lr * d_hidden[h];
        }

        let p2_h = 5;
        let p2_len = CONV2 * p2_h * p2_h;
        let mut d_p2 = vec![0.0; p2_len];
        for h in 0..HIDDEN {
            for i in 0..p2_len {
                let idx = h * p2_len + i;
                d_p2[i] += d_hidden[h] * self.fc1_w[idx];
                self.fc1_w[idx] -= lr * d_hidden[h] * fwd.p2[i];
            }
        }

        let c2_h = 11;
        let mut d_c2 = vec![0.0; CONV2 * c2_h * c2_h];
        unpool_max(&fwd.c2_act, &fwd.p2, &d_p2, &mut d_c2, CONV2, c2_h, p2_h);
        for i in 0..d_c2.len() {
            if fwd.c2_pre[i] <= 0.0 {
                d_c2[i] = 0.0;
            }
        }

        let p1_h = 13;
        let mut d_p1 = vec![0.0; CONV1 * p1_h * p1_h];
        conv_backward(
            &fwd.p1,
            CONV1,
            p1_h,
            &d_c2,
            CONV2,
            c2_h,
            &mut self.conv2_w,
            &mut self.conv2_b,
            &mut d_p1,
            lr,
        );
        let mut d_c1 = vec![0.0; CONV1 * 26 * 26];
        unpool_max(&fwd.c1_act, &fwd.p1, &d_p1, &mut d_c1, CONV1, 26, 13);
        for i in 0..d_c1.len() {
            if fwd.c1_pre[i] <= 0.0 {
                d_c1[i] = 0.0;
            }
        }
        let mut d_input = vec![0.0; IMG * IMG];
        conv_backward(
            image,
            1,
            IMG,
            &d_c1,
            CONV1,
            26,
            &mut self.conv1_w,
            &mut self.conv1_b,
            &mut d_input,
            lr,
        );
    }

    fn forward(&self, image: &[f32]) -> Forward {
        let c1 = conv_forward(image, 1, IMG, &self.conv1_w, &self.conv1_b, CONV1);
        let p1 = maxpool(&c1.act, CONV1, 26);
        let c2 = conv_forward(&p1, CONV1, 13, &self.conv2_w, &self.conv2_b, CONV2);
        let p2 = maxpool(&c2.act, CONV2, 11);
        let mut hidden = self.fc1_b.clone();
        for h in 0..HIDDEN {
            for i in 0..p2.len() {
                hidden[h] += self.fc1_w[h * p2.len() + i] * p2[i];
            }
            hidden[h] = hidden[h].max(0.0);
        }
        let nclass = self.classes.len();
        let mut logits = self.fc2_b.clone();
        for o in 0..nclass {
            for h in 0..HIDDEN {
                logits[o] += self.fc2_w[o * HIDDEN + h] * hidden[h];
            }
        }
        Forward {
            c1_pre: c1.pre_act,
            c1_act: c1.act,
            p1,
            c2_pre: c2.pre_act,
            c2_act: c2.act,
            p2,
            hidden,
            logits,
        }
    }

    fn save(&self, path: &Path, hash: u64) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp");
        let mut file = fs::File::create(&tmp)?;
        file.write_all(MAGIC)?;
        file.write_all(&hash.to_le_bytes())?;
        file.write_all(&(self.classes.len() as u32).to_le_bytes())?;
        for ch in &self.classes {
            file.write_all(&(*ch as u32).to_le_bytes())?;
        }
        write_f32s(&mut file, &self.conv1_w)?;
        write_f32s(&mut file, &self.conv1_b)?;
        write_f32s(&mut file, &self.conv2_w)?;
        write_f32s(&mut file, &self.conv2_b)?;
        write_f32s(&mut file, &self.fc1_w)?;
        write_f32s(&mut file, &self.fc1_b)?;
        write_f32s(&mut file, &self.fc2_w)?;
        write_f32s(&mut file, &self.fc2_b)?;
        file.sync_all()?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    fn load(path: &Path, hash: u64) -> io::Result<Self> {
        let bytes = fs::read(path)?;
        let mut i = 0;
        if bytes.len() < 16 || &bytes[0..8] != MAGIC {
            return Err(io::Error::other("cnn cache inválido"));
        }
        i += 8;
        let stored = u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        i += 8;
        if stored != hash {
            return Err(io::Error::other("cnn cache desactualizado"));
        }
        let nclass = u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
        i += 4;
        let mut classes = Vec::with_capacity(nclass);
        for _ in 0..nclass {
            let v = u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
            classes.push(char::from_u32(v).unwrap_or('?'));
            i += 4;
        }
        let conv1_w = read_f32s(&bytes, &mut i, CONV1 * 9)?;
        let conv1_b = read_f32s(&bytes, &mut i, CONV1)?;
        let conv2_w = read_f32s(&bytes, &mut i, CONV2 * CONV1 * 9)?;
        let conv2_b = read_f32s(&bytes, &mut i, CONV2)?;
        let fc1_w = read_f32s(&bytes, &mut i, HIDDEN * 5 * 5 * CONV2)?;
        let fc1_b = read_f32s(&bytes, &mut i, HIDDEN)?;
        let fc2_w = read_f32s(&bytes, &mut i, nclass * HIDDEN)?;
        let fc2_b = read_f32s(&bytes, &mut i, nclass)?;
        Ok(Self {
            classes,
            conv1_w,
            conv1_b,
            conv2_w,
            conv2_b,
            fc1_w,
            fc1_b,
            fc2_w,
            fc2_b,
        })
    }
}

struct ConvOut {
    pre_act: Vec<f32>,
    act: Vec<f32>,
}

struct Forward {
    c1_pre: Vec<f32>,
    c1_act: Vec<f32>,
    p1: Vec<f32>,
    c2_pre: Vec<f32>,
    c2_act: Vec<f32>,
    p2: Vec<f32>,
    hidden: Vec<f32>,
    logits: Vec<f32>,
}

fn conv_forward(
    input: &[f32],
    in_c: usize,
    in_h: usize,
    w: &[f32],
    b: &[f32],
    out_c: usize,
) -> ConvOut {
    let out_h = in_h - 2;
    let mut pre_act = vec![0.0; out_c * out_h * out_h];
    for oc in 0..out_c {
        for y in 0..out_h {
            for x in 0..out_h {
                let mut sum = b[oc];
                for ic in 0..in_c {
                    for ky in 0..3 {
                        for kx in 0..3 {
                            let iv = input[ic * in_h * in_h + (y + ky) * in_h + (x + kx)];
                            let wi = ((oc * in_c + ic) * 3 + ky) * 3 + kx;
                            sum += w[wi] * iv;
                        }
                    }
                }
                pre_act[oc * out_h * out_h + y * out_h + x] = sum;
            }
        }
    }
    let act: Vec<f32> = pre_act.iter().map(|v| v.max(0.0)).collect();
    ConvOut { pre_act, act }
}

fn maxpool(input: &[f32], channels: usize, in_h: usize) -> Vec<f32> {
    let out_h = in_h / 2;
    let mut pooled = vec![0.0; channels * out_h * out_h];
    for c in 0..channels {
        for y in 0..out_h {
            for x in 0..out_h {
                let mut best = f32::MIN;
                for ky in 0..2 {
                    for kx in 0..2 {
                        let v = input[c * in_h * in_h + (y * 2 + ky) * in_h + (x * 2 + kx)];
                        best = best.max(v);
                    }
                }
                pooled[c * out_h * out_h + y * out_h + x] = best;
            }
        }
    }
    pooled
}

fn unpool_max(
    pre_pool: &[f32],
    pooled: &[f32],
    d_pool: &[f32],
    d_pre: &mut [f32],
    channels: usize,
    in_h: usize,
    out_h: usize,
) {
    d_pre.fill(0.0);
    for c in 0..channels {
        for y in 0..out_h {
            for x in 0..out_h {
                let target = pooled[c * out_h * out_h + y * out_h + x];
                let grad = d_pool[c * out_h * out_h + y * out_h + x];
                let mut placed = false;
                for ky in 0..2 {
                    for kx in 0..2 {
                        let idx = c * in_h * in_h + (y * 2 + ky) * in_h + (x * 2 + kx);
                        if !placed && (pre_pool[idx] - target).abs() <= f32::EPSILON {
                            d_pre[idx] += grad;
                            placed = true;
                        }
                    }
                }
            }
        }
    }
}

fn conv_backward(
    input: &[f32],
    in_c: usize,
    in_h: usize,
    d_out: &[f32],
    out_c: usize,
    out_h: usize,
    w: &mut [f32],
    b: &mut [f32],
    d_input: &mut [f32],
    lr: f32,
) {
    d_input.fill(0.0);
    for oc in 0..out_c {
        for y in 0..out_h {
            for x in 0..out_h {
                let g = d_out[oc * out_h * out_h + y * out_h + x];
                if g == 0.0 {
                    continue;
                }
                b[oc] -= lr * g;
                for ic in 0..in_c {
                    for ky in 0..3 {
                        for kx in 0..3 {
                            let in_idx = ic * in_h * in_h + (y + ky) * in_h + (x + kx);
                            let wi = ((oc * in_c + ic) * 3 + ky) * 3 + kx;
                            d_input[in_idx] += g * w[wi];
                            w[wi] -= lr * g * input[in_idx];
                        }
                    }
                }
            }
        }
    }
}

fn softmax(logits: &[f32]) -> Vec<f32> {
    let max = logits.iter().copied().fold(f32::MIN, f32::max);
    let mut exps: Vec<f32> = logits.iter().map(|v| (v - max).exp()).collect();
    let sum: f32 = exps.iter().sum::<f32>().max(1e-8);
    for v in &mut exps {
        *v /= sum;
    }
    exps
}

pub fn rasterize_strokes(strokes: &[Stroke]) -> Vec<f32> {
    let mut img = vec![0.0; IMG * IMG];
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    let mut any = false;
    for stroke in strokes {
        for p in &stroke.points {
            any = true;
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
    }
    if !any {
        return img;
    }
    let width = (max_x - min_x).max(1.0);
    let height = (max_y - min_y).max(1.0);
    let scale = 20.0 / width.max(height);
    let ox = (IMG as f32 - width * scale) * 0.5;
    let oy = (IMG as f32 - height * scale) * 0.5;
    for stroke in strokes {
        if stroke.points.len() == 1 {
            let x = ox + (stroke.points[0].x - min_x) * scale;
            let y = oy + (stroke.points[0].y - min_y) * scale;
            stamp(&mut img, x, y);
            continue;
        }
        for pair in stroke.points.windows(2) {
            let x0 = ox + (pair[0].x - min_x) * scale;
            let y0 = oy + (pair[0].y - min_y) * scale;
            let x1 = ox + (pair[1].x - min_x) * scale;
            let y1 = oy + (pair[1].y - min_y) * scale;
            draw_line(&mut img, x0, y0, x1, y1);
        }
    }
    img
}

fn rasterize_char(ch: char) -> Option<Vec<f32>> {
    let surface = ImageSurface::create(Format::A8, IMG as i32, IMG as i32).ok()?;
    let cr = Context::new(&surface).ok()?;
    cr.set_source_rgb(0.0, 0.0, 0.0);
    cr.paint().ok()?;
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.select_font_face("DejaVu Sans", FontSlant::Normal, FontWeight::Normal);
    cr.set_font_size(20.0);
    let text = ch.to_string();
    let ext = cr.text_extents(&text).ok()?;
    let x = (IMG as f64 - ext.width()) * 0.5 - ext.x_bearing();
    let y = (IMG as f64 - ext.height()) * 0.5 - ext.y_bearing();
    cr.move_to(x, y);
    cr.show_text(&text).ok()?;
    drop(cr);
    let mut surface = surface;
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data().ok()?;
    let mut img = vec![0.0; IMG * IMG];
    for y in 0..IMG {
        for x in 0..IMG {
            img[y * IMG + x] = data[y * stride + x] as f32 / 255.0;
        }
    }
    Some(img)
}

fn draw_line(img: &mut [f32], x0: f32, y0: f32, x1: f32, y1: f32) {
    let steps = ((x1 - x0).hypot(y1 - y0).ceil() as i32).max(1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        stamp(img, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
    }
}

fn stamp(img: &mut [f32], x: f32, y: f32) {
    let cx = x.round() as i32;
    let cy = y.round() as i32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let px = cx + dx;
            let py = cy + dy;
            if px >= 0 && py >= 0 && (px as usize) < IMG && (py as usize) < IMG {
                img[py as usize * IMG + px as usize] = 1.0;
            }
        }
    }
}

fn shift_image(image: &[f32], dx: i32, dy: i32) -> Vec<f32> {
    let mut out = vec![0.0; IMG * IMG];
    for y in 0..IMG as i32 {
        for x in 0..IMG as i32 {
            let sx = x - dx;
            let sy = y - dy;
            if sx >= 0 && sy >= 0 && (sx as usize) < IMG && (sy as usize) < IMG {
                out[y as usize * IMG + x as usize] = image[sy as usize * IMG + sx as usize];
            }
        }
    }
    out
}

fn profile_hash(profile: &Profile) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    hash ^= profile.samples.len() as u64;
    hash = hash.wrapping_mul(0x100000001b3);
    for sample in &profile.samples {
        hash ^= sample.ch as u64;
        hash = hash.wrapping_mul(0x100000001b3);
        hash ^= sample.strokes.len() as u64;
        hash = hash.wrapping_mul(0x100000001b3);
        if let Some(point) = sample.strokes.first().and_then(|s| s.points.first()) {
            hash ^= point.x.to_bits() as u64;
            hash = hash.wrapping_mul(0x100000001b3);
            hash ^= point.y.to_bits() as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    hash
}

fn rand_vec(n: usize, scale: f32, rng: &mut u64) -> Vec<f32> {
    (0..n)
        .map(|_| {
            *rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let u = ((*rng >> 32) as u32) as f32 / (u32::MAX as f32);
            (u * 2.0 - 1.0) * scale
        })
        .collect()
}

fn shuffle<T>(items: &mut [T], rng: &mut u64) {
    for i in (1..items.len()).rev() {
        *rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        let j = (*rng as usize) % (i + 1);
        items.swap(i, j);
    }
}

fn write_f32s(file: &mut fs::File, values: &[f32]) -> io::Result<()> {
    file.write_all(&(values.len() as u32).to_le_bytes())?;
    for v in values {
        file.write_all(&v.to_le_bytes())?;
    }
    Ok(())
}

fn read_f32s(bytes: &[u8], i: &mut usize, expected: usize) -> io::Result<Vec<f32>> {
    if *i + 4 > bytes.len() {
        return Err(io::Error::other("cnn cache corto"));
    }
    let n = u32::from_le_bytes(bytes[*i..*i + 4].try_into().unwrap()) as usize;
    *i += 4;
    if n != expected || *i + n * 4 > bytes.len() {
        return Err(io::Error::other("cnn cache con tamaño inesperado"));
    }
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(f32::from_le_bytes(bytes[*i..*i + 4].try_into().unwrap()));
        *i += 4;
    }
    Ok(out)
}

/// Ruta de caché junto al perfil.
pub fn cache_path(data_dir: &Path) -> PathBuf {
    data_dir.join("cnn.bin")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{Profile, Sample};
    use crate::recognize::{RecognizeInput, stroke_from_xy};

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

    #[test]
    fn raster_de_trazo_no_queda_vacio() {
        let img = rasterize_strokes(&[line(4.0, 4.0, 4.0, 40.0)]);
        assert!(img.iter().any(|v| *v > 0.5));
    }

    #[test]
    fn cnn_entrena_y_distingue_ele_de_o() {
        let mut profile = Profile::default();
        for _ in 0..4 {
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
        }
        let rec = CnnRecognizer {
            candidates: 5,
            low_confidence: 55,
            min_strength: 12,
            net: Network::train(&profile, false),
        };
        assert!(rec.ready());
        let ink = vec![line(30.0, 10.0, 31.0, 42.0)];
        let out = rec.recognize(RecognizeInput {
            strokes: &ink,
            profile: &profile,
            prev: None,
        });
        assert_eq!(out.best, Some('l'), "candidatos {:?}", out.candidates);
        let ink_o = vec![circle(40.0, 30.0, 10.0)];
        let out_o = rec.recognize(RecognizeInput {
            strokes: &ink_o,
            profile: &profile,
            prev: None,
        });
        assert_eq!(out_o.best, Some('o'), "candidatos {:?}", out_o.candidates);
    }
}
