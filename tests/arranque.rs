//! Pruebas de arranque de la fase 1.

use std::fs;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_screenwriter"))
}

#[test]
fn help_no_exige_display() {
    let output = bin()
        .arg("--help")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("fase 10"));
}

#[test]
fn sin_sesion_grafica_sale_2() {
    let tmp = tempfile::tempdir().unwrap();
    let output = bin()
        .arg("--headless")
        .env("SCREENWRITER_HOME", tmp.path())
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("E-ARR-01"));
}

#[test]
fn primer_arranque_escribe_config_y_avisa_perfil() {
    let tmp = tempfile::tempdir().unwrap();
    let output = bin()
        .arg("--headless")
        .env("SCREENWRITER_HOME", tmp.path())
        .env("DISPLAY", ":1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Fase 10: motor IBus y respaldo autónomo."));
    assert!(stdout.contains("IA: apagada"));
    assert!(stdout.contains("IBus:"));
    assert!(stdout.contains("E-PER-01"));
    let config = tmp.path().join("config/config.toml");
    assert!(config.is_file());
    let text = fs::read_to_string(config).unwrap();
    assert!(text.contains("enabled = false"));
}

#[test]
fn config_corrupta_se_aparta() {
    let tmp = tempfile::tempdir().unwrap();
    let config_dir = tmp.path().join("config");
    fs::create_dir_all(&config_dir).unwrap();
    fs::create_dir_all(tmp.path().join("data")).unwrap();
    fs::write(config_dir.join("config.toml"), "esto no es toml [[[").unwrap();

    let output = bin()
        .arg("--headless")
        .env("SCREENWRITER_HOME", tmp.path())
        .env("DISPLAY", ":1")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("E-ARR-04"));
    assert!(config_dir.join("config.toml.bad").is_file());
    assert!(config_dir.join("config.toml").is_file());
}

#[test]
fn directorio_imposible_sale_3() {
    let tmp = tempfile::tempdir().unwrap();
    let blocker = tmp.path().join("config");
    fs::write(&blocker, "no soy un directorio").unwrap();

    let output = bin()
        .arg("--headless")
        .env("SCREENWRITER_HOME", tmp.path())
        .env("DISPLAY", ":1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("E-ARR-02"));
}
