//! Perfil de entrenamiento: texto versionado, muestras y guardado atómico.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use crate::error::{ErrorCode, Warning};
use crate::ink::{Point, Stroke};

pub const PROFILE_MAGIC: &str = "SCREENWRITER_PROFILE";
pub const PROFILE_VERSION: u32 = 1;

/// Una muestra etiquetada de un carácter.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub ch: char,
    pub strokes: Vec<Stroke>,
    pub used: u32,
}

/// Perfil completo en memoria.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub version: u32,
    pub samples: Vec<Sample>,
    pub read_only: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            version: PROFILE_VERSION,
            samples: Vec::new(),
            read_only: false,
        }
    }
}

impl Profile {
    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    pub fn samples_for(&self, ch: char) -> usize {
        self.samples.iter().filter(|sample| sample.ch == ch).count()
    }

    pub fn push_sample(&mut self, sample: Sample) {
        self.samples.push(sample);
    }

    pub fn reset_char(&mut self, ch: char) {
        self.samples.retain(|sample| sample.ch != ch);
    }
}

/// Estado del perfil al arrancar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileState {
    /// No hay archivo: primer arranque (E-PER-01).
    Missing,
    /// Cabecera válida y ninguna muestra.
    Empty { version: u32 },
    /// Hay muestras.
    Present { version: u32, samples: usize },
    /// Versión futura: no se pisa (E-PER-03).
    Future { version: u32 },
}

/// Resultado de cargar el perfil.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileLoad {
    pub state: ProfileState,
    pub profile: Profile,
    pub warnings: Vec<Warning>,
}

impl ProfileLoad {
    pub fn first_run(&self) -> bool {
        matches!(
            self.state,
            ProfileState::Missing | ProfileState::Empty { .. }
        )
    }
}

/// Carga el perfil. Si está corrupto, intenta `.bak`.
pub fn load(profile: &Path, backup: &Path) -> ProfileLoad {
    let mut warnings = Vec::new();

    match read_profile(profile, &mut warnings) {
        Ok(profile) => ProfileLoad {
            state: state_of(&profile),
            profile,
            warnings,
        },
        Err(ReadError::Missing) => {
            warnings.push(Warning::new(
                ErrorCode::Per01,
                "no hay perfil; el primer uso pedirá entrenamiento",
            ));
            ProfileLoad {
                state: ProfileState::Missing,
                profile: Profile::default(),
                warnings,
            }
        }
        Err(ReadError::Permission) => {
            warnings.push(Warning::new(
                ErrorCode::Per05,
                format!("sin permiso para leer {}", profile.display()),
            ));
            ProfileLoad {
                state: ProfileState::Missing,
                profile: Profile::default(),
                warnings,
            }
        }
        Err(ReadError::Future(version)) => {
            warnings.push(Warning::new(
                ErrorCode::Per03,
                format!("perfil de versión {version}; no se modifica"),
            ));
            ProfileLoad {
                state: ProfileState::Future { version },
                profile: Profile {
                    version,
                    samples: Vec::new(),
                    read_only: true,
                },
                warnings,
            }
        }
        Err(ReadError::Corrupt(reason)) => {
            warnings.push(Warning::new(
                ErrorCode::Per02,
                format!("perfil corrupto ({reason}); se intenta el respaldo"),
            ));
            match read_profile(backup, &mut warnings) {
                Ok(profile) => ProfileLoad {
                    state: state_of(&profile),
                    profile,
                    warnings,
                },
                Err(_) => {
                    warnings.push(Warning::new(
                        ErrorCode::Per02,
                        "el respaldo tampoco es usable; hará falta reentrenar",
                    ));
                    ProfileLoad {
                        state: ProfileState::Missing,
                        profile: Profile::default(),
                        warnings,
                    }
                }
            }
        }
    }
}

/// Escribe el perfil de forma atómica.
pub fn save(profile: &Profile, path: &Path, backup: &Path, keep_backup: bool) -> io::Result<()> {
    if profile.read_only {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "perfil de versión futura; no se pisa",
        ));
    }
    atomic_write(path, backup, &serialize(profile), keep_backup)
}

/// Escribe un perfil vacío de forma atómica.
pub fn write_empty(profile: &Path, backup: &Path) -> io::Result<()> {
    atomic_write(profile, backup, &empty_contents(), true)
}

pub fn empty_contents() -> String {
    format!("{PROFILE_MAGIC} {PROFILE_VERSION}\n")
}

pub fn serialize(profile: &Profile) -> String {
    let mut out = format!("{PROFILE_MAGIC} {}\n", profile.version);
    for sample in &profile.samples {
        out.push_str(&format!("sample {}\n", sample.ch));
        out.push_str(&format!("used {}\n", sample.used));
        for stroke in &sample.strokes {
            out.push_str("stroke\n");
            for point in &stroke.points {
                out.push_str(&format!(
                    "{} {} {} {} {} {}\n",
                    point.x.round() as i32,
                    point.y.round() as i32,
                    (point.pressure.clamp(0.0, 1.0) * 1000.0).round() as i32,
                    point.tilt_x.round() as i32,
                    point.tilt_y.round() as i32,
                    point.t_ms
                ));
            }
            out.push_str("endstroke\n");
        }
        out.push_str("endsample\n");
    }
    out
}

enum ReadError {
    Missing,
    Permission,
    Future(u32),
    Corrupt(String),
}

fn state_of(profile: &Profile) -> ProfileState {
    if profile.samples.is_empty() {
        ProfileState::Empty {
            version: profile.version,
        }
    } else {
        ProfileState::Present {
            version: profile.version,
            samples: profile.samples.len(),
        }
    }
}

fn read_profile(path: &Path, warnings: &mut Vec<Warning>) -> Result<Profile, ReadError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(ReadError::Missing),
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            return Err(ReadError::Permission);
        }
        Err(err) => return Err(ReadError::Corrupt(err.to_string())),
    };
    parse_profile(&text, warnings)
}

fn parse_profile(text: &str, warnings: &mut Vec<Warning>) -> Result<Profile, ReadError> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let header = lines
        .next()
        .ok_or_else(|| ReadError::Corrupt("archivo vacío".into()))?;
    let mut parts = header.split_whitespace();
    let magic = parts.next().unwrap_or("");
    let version_text = parts.next().unwrap_or("");
    if magic != PROFILE_MAGIC {
        return Err(ReadError::Corrupt("cabecera desconocida".into()));
    }
    let version: u32 = version_text
        .parse()
        .map_err(|_| ReadError::Corrupt("versión ilegible".into()))?;
    if version > PROFILE_VERSION {
        return Err(ReadError::Future(version));
    }
    if version == 0 {
        return Err(ReadError::Corrupt("versión 0".into()));
    }

    let rest: Vec<&str> = lines.collect();
    let mut samples = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match parse_sample(&rest, &mut i) {
            Ok(sample) => samples.push(sample),
            Err(reason) => {
                warnings.push(Warning::new(
                    ErrorCode::Per04,
                    format!("muestra ilegible ({reason}); se descarta"),
                ));
                skip_sample(&rest, &mut i);
            }
        }
    }

    Ok(Profile {
        version,
        samples,
        read_only: false,
    })
}

fn parse_sample(lines: &[&str], i: &mut usize) -> Result<Sample, String> {
    let header = lines
        .get(*i)
        .ok_or_else(|| "sample incompleto".to_string())?;
    let ch = header
        .strip_prefix("sample ")
        .and_then(|text| text.chars().next())
        .ok_or_else(|| format!("se esperaba sample, llegó {header}"))?;
    *i += 1;

    let mut used = 0;
    if let Some(line) = lines.get(*i)
        && let Some(value) = line.strip_prefix("used ")
    {
        used = value.parse().unwrap_or(0);
        *i += 1;
    }

    let mut strokes = Vec::new();
    while let Some(line) = lines.get(*i) {
        if *line == "endsample" {
            *i += 1;
            if strokes.is_empty() {
                return Err(format!("muestra vacía de {ch}"));
            }
            return Ok(Sample { ch, strokes, used });
        }
        if *line != "stroke" {
            return Err(format!("se esperaba stroke, llegó {line}"));
        }
        *i += 1;
        let mut stroke = Stroke::new(true);
        while let Some(point_line) = lines.get(*i) {
            if *point_line == "endstroke" {
                *i += 1;
                break;
            }
            stroke.points.push(parse_point(point_line)?);
            *i += 1;
        }
        if stroke.points.is_empty() {
            return Err("trazo sin puntos".into());
        }
        strokes.push(stroke);
    }
    Err("sample sin endsample".into())
}

fn parse_point(line: &str) -> Result<Point, String> {
    let nums: Vec<&str> = line.split_whitespace().collect();
    if nums.len() != 6 {
        return Err(format!("punto ilegible: {line}"));
    }
    let parse_i = |s: &str| {
        s.parse::<i32>()
            .map_err(|_| format!("número ilegible: {s}"))
    };
    let parse_u = |s: &str| {
        s.parse::<u32>()
            .map_err(|_| format!("número ilegible: {s}"))
    };
    Ok(Point {
        x: parse_i(nums[0])? as f32,
        y: parse_i(nums[1])? as f32,
        pressure: parse_i(nums[2])? as f32 / 1000.0,
        tilt_x: parse_i(nums[3])? as f32,
        tilt_y: parse_i(nums[4])? as f32,
        t_ms: parse_u(nums[5])?,
    })
}

fn skip_sample(lines: &[&str], i: &mut usize) {
    while *i < lines.len() {
        let line = lines[*i];
        *i += 1;
        if line == "endsample" || line.starts_with("sample ") {
            if line.starts_with("sample ") {
                *i -= 1;
            }
            break;
        }
    }
}

/// Escritura atómica: temporal → respaldo del anterior → rename.
pub fn atomic_write(
    path: &Path,
    backup: &Path,
    contents: &str,
    keep_backup: bool,
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
    }
    if keep_backup && path.exists() {
        fs::copy(path, backup)?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_n() -> Sample {
        let mut stroke = Stroke::new(true);
        stroke.points.push(Point {
            x: 12.0,
            y: 14.0,
            pressure: 0.8,
            tilt_x: 0.0,
            tilt_y: 0.0,
            t_ms: 0,
        });
        stroke.points.push(Point {
            x: 20.0,
            y: 30.0,
            pressure: 0.7,
            tilt_x: 1.0,
            tilt_y: -1.0,
            t_ms: 16,
        });
        Sample {
            ch: 'ñ',
            strokes: vec![stroke],
            used: 0,
        }
    }

    #[test]
    fn perfil_ausente_es_primer_arranque() {
        let tmp = tempfile::tempdir().unwrap();
        let load = load(&tmp.path().join("profile"), &tmp.path().join("profile.bak"));
        assert_eq!(load.state, ProfileState::Missing);
        assert!(load.first_run());
        assert_eq!(load.warnings[0].code, ErrorCode::Per01);
    }

    #[test]
    fn perfil_vacio_se_lee() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = tmp.path().join("profile");
        fs::write(&profile, empty_contents()).unwrap();
        let load = load(&profile, &tmp.path().join("profile.bak"));
        assert_eq!(load.state, ProfileState::Empty { version: 1 });
    }

    #[test]
    fn perfil_corrupto_usa_bak() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = tmp.path().join("profile");
        let backup = tmp.path().join("profile.bak");
        fs::write(&profile, "roto\n").unwrap();
        fs::write(&backup, empty_contents()).unwrap();
        let load = load(&profile, &backup);
        assert_eq!(load.state, ProfileState::Empty { version: 1 });
        assert!(load.warnings.iter().any(|w| w.code == ErrorCode::Per02));
    }

    #[test]
    fn version_futura_no_se_pisa() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = tmp.path().join("profile");
        fs::write(&profile, "SCREENWRITER_PROFILE 99\n").unwrap();
        let load = load(&profile, &tmp.path().join("profile.bak"));
        assert_eq!(load.state, ProfileState::Future { version: 99 });
        assert!(load.profile.read_only);
    }

    #[test]
    fn ida_y_vuelta_con_enie() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("profile");
        let backup = tmp.path().join("profile.bak");
        let mut profile = Profile::default();
        profile.push_sample(sample_n());
        save(&profile, &path, &backup, true).unwrap();
        let load = load(&path, &backup);
        assert_eq!(
            load.state,
            ProfileState::Present {
                version: 1,
                samples: 1
            }
        );
        assert_eq!(load.profile.samples[0].ch, 'ñ');
        assert_eq!(load.profile.samples[0].strokes[0].points.len(), 2);
    }

    #[test]
    fn segundo_guardado_deja_bak() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("profile");
        let backup = tmp.path().join("profile.bak");
        let mut first = Profile::default();
        first.push_sample(sample_n());
        save(&first, &path, &backup, true).unwrap();
        let mut second = first.clone();
        second.push_sample(sample_n());
        save(&second, &path, &backup, true).unwrap();
        let bak = load(&backup, &tmp.path().join("none"));
        assert_eq!(bak.profile.sample_count(), 1);
        let now = load(&path, &backup);
        assert_eq!(now.profile.sample_count(), 2);
    }
}
