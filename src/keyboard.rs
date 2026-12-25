//! Teclado en pantalla QWERTY con Shift y AltGr (`us+altgr-intl`).

/// Acento pendiente de una tecla muerta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accent {
    Acute,
    Diaeresis,
    Grave,
    Tilde,
    Circumflex,
}

/// Tecla visible del teclado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCap {
    Glyph(char),
    Shift,
    AltGr,
    Backspace,
    Enter,
    Space,
    Cells,
}

/// Efecto de pulsar una tecla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyOutput {
    Text(String),
    Backspace,
    Enter,
    Cells,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Resolved {
    Char(char),
    Dead(Accent),
}

/// Estado de Shift, AltGr y del acento armado.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyboardState {
    pub shift: bool,
    pub altgr: bool,
    pub accent: Option<Accent>,
}

impl KeyboardState {
    /// Aplica la tecla y devuelve lo que hay que enviar al destino.
    pub fn press(&mut self, cap: KeyCap) -> KeyOutput {
        match cap {
            KeyCap::Shift => {
                self.shift = !self.shift;
                KeyOutput::None
            }
            KeyCap::AltGr => {
                self.altgr = !self.altgr;
                KeyOutput::None
            }
            KeyCap::Cells => KeyOutput::Cells,
            KeyCap::Backspace => {
                self.accent = None;
                KeyOutput::Backspace
            }
            KeyCap::Enter => {
                self.accent = None;
                KeyOutput::Enter
            }
            KeyCap::Space => self.emit_char(' '),
            KeyCap::Glyph(ch) => {
                // Con acento armado, la letra se toma sin AltGr: ´ + a = á.
                let altgr = self.altgr && self.accent.is_none();
                match resolve(ch, self.shift, altgr) {
                    Resolved::Dead(accent) => {
                        self.accent = toggle_accent(self.accent, accent);
                        KeyOutput::None
                    }
                    Resolved::Char(out) => self.emit_char(out),
                }
            }
        }
    }

    /// Etiqueta visible según Shift, AltGr y el acento armado.
    pub fn label(&self, cap: KeyCap) -> String {
        match cap {
            KeyCap::Glyph(ch) => match resolve(ch, self.shift, self.altgr) {
                Resolved::Char(shown) => shown.to_string(),
                Resolved::Dead(accent) => dead_label(accent).into(),
            },
            KeyCap::Shift => {
                if self.shift {
                    "SHIFT".into()
                } else {
                    "Shift".into()
                }
            }
            KeyCap::AltGr => {
                if self.altgr {
                    "ALTGR".into()
                } else {
                    "AltGr".into()
                }
            }
            KeyCap::Backspace => "Retroceso".into(),
            KeyCap::Enter => "Enter".into(),
            KeyCap::Space => "espacio".into(),
            KeyCap::Cells => "Celdas".into(),
        }
    }

    fn emit_char(&mut self, ch: char) -> KeyOutput {
        if let Some(accent) = self.accent.take() {
            if ch == ' ' {
                return KeyOutput::Text(spacing_accent(accent).to_string());
            }
            if let Some(composed) = compose(accent, ch) {
                return KeyOutput::Text(composed.to_string());
            }
            return KeyOutput::Text(format!("{}{ch}", spacing_accent(accent)));
        }
        KeyOutput::Text(ch.to_string())
    }
}

/// Filas QWERTY, con AltGr y teclas del layout `us+altgr-intl`.
pub fn rows() -> [&'static [KeyCap]; 5] {
    [
        &[
            KeyCap::Glyph('1'),
            KeyCap::Glyph('2'),
            KeyCap::Glyph('3'),
            KeyCap::Glyph('4'),
            KeyCap::Glyph('5'),
            KeyCap::Glyph('6'),
            KeyCap::Glyph('7'),
            KeyCap::Glyph('8'),
            KeyCap::Glyph('9'),
            KeyCap::Glyph('0'),
        ],
        &[
            KeyCap::Glyph('q'),
            KeyCap::Glyph('w'),
            KeyCap::Glyph('e'),
            KeyCap::Glyph('r'),
            KeyCap::Glyph('t'),
            KeyCap::Glyph('y'),
            KeyCap::Glyph('u'),
            KeyCap::Glyph('i'),
            KeyCap::Glyph('o'),
            KeyCap::Glyph('p'),
        ],
        &[
            KeyCap::Glyph('a'),
            KeyCap::Glyph('s'),
            KeyCap::Glyph('d'),
            KeyCap::Glyph('f'),
            KeyCap::Glyph('g'),
            KeyCap::Glyph('h'),
            KeyCap::Glyph('j'),
            KeyCap::Glyph('k'),
            KeyCap::Glyph('l'),
            KeyCap::Glyph('ñ'),
        ],
        &[
            KeyCap::Shift,
            KeyCap::Glyph('z'),
            KeyCap::Glyph('x'),
            KeyCap::Glyph('c'),
            KeyCap::Glyph('v'),
            KeyCap::Glyph('b'),
            KeyCap::Glyph('n'),
            KeyCap::Glyph('m'),
            KeyCap::Backspace,
        ],
        &[
            KeyCap::AltGr,
            KeyCap::Glyph('\''),
            KeyCap::Glyph('/'),
            KeyCap::Glyph('¿'),
            KeyCap::Glyph('?'),
            KeyCap::Glyph(','),
            KeyCap::Glyph('.'),
            KeyCap::Cells,
            KeyCap::Space,
            KeyCap::Enter,
        ],
    ]
}

fn toggle_accent(current: Option<Accent>, next: Accent) -> Option<Accent> {
    if current == Some(next) {
        None
    } else {
        Some(next)
    }
}

fn resolve(ch: char, shift: bool, altgr: bool) -> Resolved {
    if altgr {
        altgr_glyph(ch, shift)
    } else if shift {
        Resolved::Char(shift_glyph(ch))
    } else {
        Resolved::Char(ch)
    }
}

fn shift_glyph(ch: char) -> char {
    match ch {
        '1' => '!',
        '2' => '@',
        '3' => '#',
        '4' => '$',
        '5' => '%',
        '6' => '^',
        '7' => '&',
        '8' => '*',
        '9' => '(',
        '0' => ')',
        '\'' => '"',
        '/' => '?',
        '¿' => '¡',
        '?' => '/',
        ',' => ';',
        '.' => ':',
        other => other.to_uppercase().next().unwrap_or(other),
    }
}

/// Nivel 3 y 4 de `us(altgr-intl)` para las teclas visibles.
fn altgr_glyph(ch: char, shift: bool) -> Resolved {
    match (ch, shift) {
        ('1', false) => Resolved::Char('¹'),
        ('1', true) => Resolved::Char('¡'),
        ('2', false) => Resolved::Char('²'),
        ('3', false) => Resolved::Char('³'),
        ('4', false) => Resolved::Char('¤'),
        ('4', true) => Resolved::Char('£'),
        ('5', false) => Resolved::Char('€'),
        ('6', false) => Resolved::Dead(Accent::Circumflex),
        ('6', true) => Resolved::Char('¼'),
        ('7', true) => Resolved::Char('½'),
        ('8', true) => Resolved::Char('¾'),
        ('9', false) => Resolved::Char('‘'),
        ('0', false) => Resolved::Char('’'),
        ('q', false) => Resolved::Char('ä'),
        ('q', true) => Resolved::Char('Ä'),
        ('w', false) => Resolved::Char('å'),
        ('w', true) => Resolved::Char('Å'),
        ('e', false) => Resolved::Char('é'),
        ('e', true) => Resolved::Char('É'),
        ('r', false) => Resolved::Char('ë'),
        ('r', true) => Resolved::Char('Ë'),
        ('t', false) => Resolved::Char('þ'),
        ('t', true) => Resolved::Char('Þ'),
        ('y', false) => Resolved::Char('ü'),
        ('y', true) => Resolved::Char('Ü'),
        ('u', false) => Resolved::Char('ú'),
        ('u', true) => Resolved::Char('Ú'),
        ('i', false) => Resolved::Char('í'),
        ('i', true) => Resolved::Char('Í'),
        ('o', false) => Resolved::Char('ó'),
        ('o', true) => Resolved::Char('Ó'),
        ('p', false) => Resolved::Char('ö'),
        ('p', true) => Resolved::Char('Ö'),
        ('a', false) => Resolved::Char('á'),
        ('a', true) => Resolved::Char('Á'),
        ('s', false) => Resolved::Char('ß'),
        ('s', true) => Resolved::Char('§'),
        ('d', false) => Resolved::Char('ð'),
        ('d', true) => Resolved::Char('Ð'),
        ('j', false) => Resolved::Char('ï'),
        ('j', true) => Resolved::Char('Ï'),
        ('k', false) => Resolved::Char('œ'),
        ('k', true) => Resolved::Char('Œ'),
        ('l', false) => Resolved::Char('ø'),
        ('l', true) => Resolved::Char('Ø'),
        ('z', false) => Resolved::Char('æ'),
        ('z', true) => Resolved::Char('Æ'),
        ('x', false) => Resolved::Char('œ'),
        ('x', true) => Resolved::Char('Œ'),
        ('c', false) => Resolved::Char('©'),
        ('c', true) => Resolved::Char('¢'),
        ('v', false) => Resolved::Char('®'),
        ('v', true) => Resolved::Char('™'),
        ('b', false) => Resolved::Char('·'),
        ('n', false) => Resolved::Char('ñ'),
        ('n', true) => Resolved::Char('Ñ'),
        ('m', false) => Resolved::Char('µ'),
        ('m', true) => Resolved::Char('±'),
        ('\'', false) => Resolved::Dead(Accent::Acute),
        ('\'', true) => Resolved::Dead(Accent::Diaeresis),
        ('/', false) => Resolved::Char('¿'),
        (',', false) => Resolved::Char('ç'),
        (',', true) => Resolved::Char('Ç'),
        ('ñ', false) => Resolved::Char('ñ'),
        ('ñ', true) => Resolved::Char('Ñ'),
        ('¿', false) => Resolved::Char('¿'),
        ('¿', true) => Resolved::Char('¡'),
        ('?', false) => Resolved::Char('¿'),
        _ => resolve(ch, shift, false),
    }
}

fn compose(accent: Accent, ch: char) -> Option<char> {
    match (accent, ch) {
        (Accent::Acute, 'a') => Some('á'),
        (Accent::Acute, 'e') => Some('é'),
        (Accent::Acute, 'i') => Some('í'),
        (Accent::Acute, 'o') => Some('ó'),
        (Accent::Acute, 'u') => Some('ú'),
        (Accent::Acute, 'y') => Some('ý'),
        (Accent::Acute, 'A') => Some('Á'),
        (Accent::Acute, 'E') => Some('É'),
        (Accent::Acute, 'I') => Some('Í'),
        (Accent::Acute, 'O') => Some('Ó'),
        (Accent::Acute, 'U') => Some('Ú'),
        (Accent::Acute, 'Y') => Some('Ý'),
        (Accent::Diaeresis, 'a') => Some('ä'),
        (Accent::Diaeresis, 'e') => Some('ë'),
        (Accent::Diaeresis, 'i') => Some('ï'),
        (Accent::Diaeresis, 'o') => Some('ö'),
        (Accent::Diaeresis, 'u') => Some('ü'),
        (Accent::Diaeresis, 'y') => Some('ÿ'),
        (Accent::Diaeresis, 'A') => Some('Ä'),
        (Accent::Diaeresis, 'E') => Some('Ë'),
        (Accent::Diaeresis, 'I') => Some('Ï'),
        (Accent::Diaeresis, 'O') => Some('Ö'),
        (Accent::Diaeresis, 'U') => Some('Ü'),
        (Accent::Grave, 'a') => Some('à'),
        (Accent::Grave, 'e') => Some('è'),
        (Accent::Grave, 'i') => Some('ì'),
        (Accent::Grave, 'o') => Some('ò'),
        (Accent::Grave, 'u') => Some('ù'),
        (Accent::Grave, 'A') => Some('À'),
        (Accent::Grave, 'E') => Some('È'),
        (Accent::Grave, 'I') => Some('Ì'),
        (Accent::Grave, 'O') => Some('Ò'),
        (Accent::Grave, 'U') => Some('Ù'),
        (Accent::Tilde, 'a') => Some('ã'),
        (Accent::Tilde, 'o') => Some('õ'),
        (Accent::Tilde, 'n') => Some('ñ'),
        (Accent::Tilde, 'A') => Some('Ã'),
        (Accent::Tilde, 'O') => Some('Õ'),
        (Accent::Tilde, 'N') => Some('Ñ'),
        (Accent::Circumflex, 'a') => Some('â'),
        (Accent::Circumflex, 'e') => Some('ê'),
        (Accent::Circumflex, 'i') => Some('î'),
        (Accent::Circumflex, 'o') => Some('ô'),
        (Accent::Circumflex, 'u') => Some('û'),
        (Accent::Circumflex, 'A') => Some('Â'),
        (Accent::Circumflex, 'E') => Some('Ê'),
        (Accent::Circumflex, 'I') => Some('Î'),
        (Accent::Circumflex, 'O') => Some('Ô'),
        (Accent::Circumflex, 'U') => Some('Û'),
        _ => None,
    }
}

fn spacing_accent(accent: Accent) -> char {
    match accent {
        Accent::Acute => '´',
        Accent::Diaeresis => '¨',
        Accent::Grave => '`',
        Accent::Tilde => '~',
        Accent::Circumflex => '^',
    }
}

fn dead_label(accent: Accent) -> &'static str {
    match accent {
        Accent::Acute => "´",
        Accent::Diaeresis => "¨",
        Accent::Grave => "`",
        Accent::Tilde => "~",
        Accent::Circumflex => "^",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qwerty_incluye_altgr_sin_ctrl_ni_alt() {
        let rows = rows();
        assert!(rows[4].contains(&KeyCap::AltGr));
        assert!(rows[2].contains(&KeyCap::Glyph('ñ')));
        assert!(rows[4].contains(&KeyCap::Cells));
        assert_eq!(rows[1][0], KeyCap::Glyph('q'));
        let labels: Vec<String> = rows
            .iter()
            .flat_map(|row| row.iter())
            .map(|cap| KeyboardState::default().label(*cap))
            .collect();
        assert!(!labels.iter().any(|label| label == "Ctrl" || label == "Alt"));
    }

    #[test]
    fn shift_cambia_letra_y_numero() {
        let mut state = KeyboardState::default();
        assert_eq!(state.press(KeyCap::Shift), KeyOutput::None);
        assert_eq!(state.press(KeyCap::Glyph('a')), KeyOutput::Text("A".into()));
        assert_eq!(state.press(KeyCap::Glyph('1')), KeyOutput::Text("!".into()));
        assert_eq!(state.press(KeyCap::Shift), KeyOutput::None);
        assert_eq!(state.press(KeyCap::Glyph('1')), KeyOutput::Text("1".into()));
    }

    #[test]
    fn altgr_escribe_acentos_del_layout() {
        let mut state = KeyboardState::default();
        assert_eq!(state.press(KeyCap::AltGr), KeyOutput::None);
        assert_eq!(state.label(KeyCap::Glyph('a')), "á");
        assert_eq!(state.press(KeyCap::Glyph('a')), KeyOutput::Text("á".into()));
        assert_eq!(state.press(KeyCap::Glyph('n')), KeyOutput::Text("ñ".into()));
        assert_eq!(state.press(KeyCap::Glyph('y')), KeyOutput::Text("ü".into()));
        assert_eq!(state.press(KeyCap::Shift), KeyOutput::None);
        assert_eq!(state.press(KeyCap::Glyph('e')), KeyOutput::Text("É".into()));
        assert_eq!(state.press(KeyCap::Glyph('1')), KeyOutput::Text("¡".into()));
    }

    #[test]
    fn altgr_apostrofo_arma_agudo() {
        let mut state = KeyboardState::default();
        state.press(KeyCap::AltGr);
        assert_eq!(state.press(KeyCap::Glyph('\'')), KeyOutput::None);
        assert_eq!(state.accent, Some(Accent::Acute));
        assert_eq!(state.press(KeyCap::Glyph('a')), KeyOutput::Text("á".into()));
        assert_eq!(state.accent, None);
    }

    #[test]
    fn altgr_shift_apostrofo_arma_dieresis() {
        let mut state = KeyboardState::default();
        state.press(KeyCap::AltGr);
        state.press(KeyCap::Shift);
        assert_eq!(state.press(KeyCap::Glyph('\'')), KeyOutput::None);
        state.press(KeyCap::Shift);
        assert_eq!(state.press(KeyCap::Glyph('u')), KeyOutput::Text("ü".into()));
    }
}
