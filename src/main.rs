//! ScreenWriter — fase 0: el crate compila con la toolchain estable del proyecto.

fn main() {
    println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
    println!("Fase 0: entorno Rust listo.");
}

#[cfg(test)]
mod tests {
    #[test]
    fn package_name_is_screenwriter() {
        assert_eq!(env!("CARGO_PKG_NAME"), "screenwriter");
    }
}
