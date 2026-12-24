//! Rutas XDG de ScreenWriter.
//!
//! `SCREENWRITER_HOME` redirige config y datos a un árbol temporal (pruebas).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::Error;

const APP: &str = "screenwriter";

/// Directorios y archivos del usuario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
    pub profile_file: PathBuf,
    pub profile_backup: PathBuf,
    pub fifo: PathBuf,
}

impl Paths {
    /// Resuelve rutas sin crear directorios.
    pub fn resolve() -> Result<Self, Error> {
        if let Ok(root) = env::var("SCREENWRITER_HOME") {
            let root = PathBuf::from(root);
            return Ok(Self::from_home(&root));
        }

        let config_dir = xdg_config_home()?.join(APP);
        let data_dir = xdg_data_home()?.join(APP);
        Ok(Self::from_root(&config_dir, &data_dir))
    }

    /// Árbol bajo `SCREENWRITER_HOME` o un directorio de prueba.
    pub fn from_home(root: &Path) -> Self {
        Self::from_root(&root.join("config"), &root.join("data"))
    }

    fn from_root(config_dir: &Path, data_dir: &Path) -> Self {
        Self {
            config_file: config_dir.join("config.toml"),
            profile_file: data_dir.join("profile"),
            profile_backup: data_dir.join("profile.bak"),
            fifo: data_dir.join("fifo"),
            config_dir: config_dir.to_path_buf(),
            data_dir: data_dir.to_path_buf(),
        }
    }

    /// Crea config y datos. Fallo → E-ARR-02.
    pub fn ensure_dirs(&self) -> Result<(), Error> {
        create_dir(&self.config_dir)?;
        create_dir(&self.data_dir)?;
        Ok(())
    }
}

fn create_dir(path: &Path) -> Result<(), Error> {
    fs::create_dir_all(path).map_err(|source| Error::Directories {
        path: path.to_path_buf(),
        source,
    })
}

fn xdg_config_home() -> Result<PathBuf, Error> {
    if let Ok(value) = env::var("XDG_CONFIG_HOME") {
        if !value.is_empty() {
            return Ok(PathBuf::from(value));
        }
    }
    Ok(home_dir()?.join(".config"))
}

fn xdg_data_home() -> Result<PathBuf, Error> {
    if let Ok(value) = env::var("XDG_DATA_HOME") {
        if !value.is_empty() {
            return Ok(PathBuf::from(value));
        }
    }
    Ok(home_dir()?.join(".local").join("share"))
}

fn home_dir() -> Result<PathBuf, Error> {
    env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or(Error::NoHome)
}

/// Expande `~/` al directorio personal.
pub fn expand_user(path: &str) -> PathBuf {
    if path == "~" {
        return home_dir().unwrap_or_else(|_| PathBuf::from(path));
    }
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(path)
}
