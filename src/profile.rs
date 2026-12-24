//! Perfil de entrenamiento. En la fase 1 solo existe el archivo vacío versionado.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use crate::error::{ErrorCode, Warning};

pub const PROFILE_MAGIC: &str = "SCREENWRITER_PROFILE";
pub const PROFILE_VERSION: u32 = 1;

/// Estado del perfil al arrancar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileState {
    /// No hay archivo: primer arranque (E-PER-01).
    Missing,
    /// Cabecera válida y ninguna muestra.
    Empty { version: u32 },
    /// Hay muestras; el detalle se usa desde la fase 4.
    Present { version: u32, samples: usize },
    /// Versión futura: no se pisa (E-PER-03).
    Future { version: u32 },
}

/// Resultado de cargar el perfil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileLoad {
    pub state: ProfileState,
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

    match read_profile(profile) {
        Ok(state) => ProfileLoad { state, warnings },
        Err(ReadError::Missing) => {
            warnings.push(Warning::new(
                ErrorCode::Per01,
                "no hay perfil; el primer uso pedirá entrenamiento",
            ));
            ProfileLoad {
                state: ProfileState::Missing,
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
                warnings,
            }
        }
        Err(ReadError::Corrupt(reason)) => {
            warnings.push(Warning::new(
                ErrorCode::Per02,
                format!("perfil corrupto ({reason}); se intenta el respaldo"),
            ));
            match read_profile(backup) {
                Ok(state) => ProfileLoad { state, warnings },
                Err(_) => {
                    warnings.push(Warning::new(
                        ErrorCode::Per02,
                        "el respaldo tampoco es usable; hará falta reentrenar",
                    ));
                    ProfileLoad {
                        state: ProfileState::Missing,
                        warnings,
                    }
                }
            }
        }
    }
}

/// Escribe un perfil vacío de forma atómica.
pub fn write_empty(profile: &Path, backup: &Path) -> io::Result<()> {
    atomic_write(profile, backup, &empty_contents())
}

pub fn empty_contents() -> String {
    format!("{PROFILE_MAGIC} {PROFILE_VERSION}\n")
}

enum ReadError {
    Missing,
    Permission,
    Future(u32),
    Corrupt(String),
}

fn read_profile(path: &Path) -> Result<ProfileState, ReadError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(ReadError::Missing),
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            return Err(ReadError::Permission);
        }
        Err(err) => return Err(ReadError::Corrupt(err.to_string())),
    };
    parse_profile(&text)
}

fn parse_profile(text: &str) -> Result<ProfileState, ReadError> {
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

    let samples = lines.filter(|line| line.starts_with("sample ")).count();
    if samples == 0 {
        Ok(ProfileState::Empty { version })
    } else {
        Ok(ProfileState::Present { version, samples })
    }
}

/// Escritura atómica: temporal → respaldo del anterior → rename.
pub fn atomic_write(path: &Path, backup: &Path, contents: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
    }
    if path.exists() {
        fs::copy(path, backup)?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
