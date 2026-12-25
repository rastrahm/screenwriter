//! Cuadrícula de escritura. Cada celda guarda tinta y el resultado del reconocedor.

use crate::config::GridConfig;
use crate::ink::Stroke;
use crate::recognize::{Candidate, Recognition};

/// Celda con trazos, carácter propuesto y candidatos.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cell {
    pub strokes: Vec<Stroke>,
    pub recognized: Option<char>,
    pub candidates: Vec<Candidate>,
    pub confidence: u32,
    pub strength: u32,
    pub doubtful: bool,
}

/// Rejilla de escritura.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub rows: u32,
    pub cols: u32,
    pub cell_size: u32,
    pub cursor: usize,
    cells: Vec<Cell>,
}

impl Grid {
    pub fn from_config(config: &GridConfig) -> Self {
        Self::new(config.rows, config.cols, config.cell_size)
    }

    pub fn new(rows: u32, cols: u32, cell_size: u32) -> Self {
        let count = (rows * cols) as usize;
        Self {
            rows,
            cols,
            cell_size,
            cursor: 0,
            cells: vec![Cell::default(); count],
        }
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    pub fn cell(&self, index: usize) -> Option<&Cell> {
        self.cells.get(index)
    }

    pub fn cell_origin(&self, index: usize) -> (u32, u32) {
        let cols = self.cols.max(1) as usize;
        let row = (index / cols) as u32;
        let col = (index % cols) as u32;
        (col * self.cell_size, row * self.cell_size)
    }

    pub fn pixel_width(&self) -> u32 {
        self.cols * self.cell_size
    }

    pub fn pixel_height(&self) -> u32 {
        self.rows * self.cell_size
    }

    /// Celda bajo un punto del área de dibujo, o `None` si cae en el margen.
    pub fn cell_at(&self, x: f64, y: f64, pad: f64) -> Option<usize> {
        let gx = x - pad;
        let gy = y - pad;
        if gx < 0.0 || gy < 0.0 {
            return None;
        }
        let col = (gx as u32) / self.cell_size.max(1);
        let row = (gy as u32) / self.cell_size.max(1);
        if col >= self.cols || row >= self.rows {
            return None;
        }
        Some((row * self.cols + col) as usize)
    }

    /// Rectángulo de la celda en coordenadas del área de dibujo.
    pub fn cell_rect(&self, index: usize, pad: f64) -> (f32, f32, f32, f32) {
        let (cx, cy) = self.cell_origin(index);
        let x0 = pad as f32 + cx as f32;
        let y0 = pad as f32 + cy as f32;
        let size = self.cell_size as f32;
        (x0, y0, x0 + size, y0 + size)
    }

    pub fn cell_mut(&mut self, index: usize) -> Option<&mut Cell> {
        self.cells.get_mut(index)
    }

    /// Ajusta el tamaño de celda y reescala la tinta ya dibujada.
    pub fn scale_cells(&mut self, new_size: u32, pad: f32) {
        let new_size = new_size.max(1);
        if new_size == self.cell_size {
            return;
        }
        let old_size = self.cell_size.max(1) as f32;
        let new_size_f = new_size as f32;
        let cols = self.cols.max(1) as usize;
        for (index, cell) in self.cells.iter_mut().enumerate() {
            for stroke in &mut cell.strokes {
                scale_stroke(stroke, index, cols, old_size, new_size_f, pad);
            }
        }
        self.cell_size = new_size;
    }

    pub fn clear_cell(&mut self, index: usize) {
        if let Some(cell) = self.cells.get_mut(index) {
            cell.clear();
        }
    }

    pub fn take_strokes(&mut self, index: usize) -> Vec<Stroke> {
        self.cells
            .get_mut(index)
            .map(|cell| {
                cell.clear_recognition();
                std::mem::take(&mut cell.strokes)
            })
            .unwrap_or_default()
    }

    /// Aplica el resultado del reconocedor a la celda.
    pub fn apply_recognition(&mut self, index: usize, result: Recognition) {
        if let Some(cell) = self.cells.get_mut(index) {
            cell.recognized = result.best;
            cell.candidates = result.candidates;
            cell.confidence = result.confidence;
            cell.strength = result.strength;
            cell.doubtful = result.doubtful;
        }
    }

    /// El usuario elige un candidato. `false` si ya no está en la lista.
    pub fn choose_candidate(&mut self, index: usize, ch: char) -> bool {
        let Some(cell) = self.cells.get_mut(index) else {
            return false;
        };
        if cell.candidates.iter().any(|candidate| candidate.ch == ch) || cell.recognized == Some(ch)
        {
            cell.recognized = Some(ch);
            cell.doubtful = false;
            true
        } else {
            false
        }
    }

    /// Texto de las celdas, en orden de lectura. Un hueco entre letras es un espacio.
    pub fn text(&self) -> String {
        let Some(last) = self
            .cells
            .iter()
            .rposition(|cell| cell.recognized.is_some() || cell.has_ink())
        else {
            return String::new();
        };
        let mut out = String::new();
        for cell in &self.cells[..=last] {
            if let Some(ch) = cell.recognized {
                out.push(ch);
            } else if !cell.has_ink() {
                out.push(' ');
            }
        }
        out
    }

    pub fn doubtful_count(&self) -> usize {
        self.cells.iter().filter(|cell| cell.doubtful).count()
    }

    /// Hay tinta o caracteres que todavía no se enviaron.
    pub fn has_pending_text(&self) -> bool {
        self.cells
            .iter()
            .any(|cell| cell.has_ink() || cell.recognized.is_some())
    }

    /// Celdas con tinta que todavía no pasaron por el reconocedor.
    pub fn unrecognized_ink(&self) -> Vec<usize> {
        self.cells
            .iter()
            .enumerate()
            .filter(|(_, cell)| cell.has_ink() && cell.recognized.is_none())
            .map(|(index, _)| index)
            .collect()
    }

    pub fn clear_all(&mut self) {
        for cell in &mut self.cells {
            cell.clear();
        }
        self.cursor = 0;
    }

    /// Borra la celda actual si tiene contenido; si no, la anterior ocupada.
    pub fn backspace(&mut self) -> bool {
        let Some(index) = self.backspace_target() else {
            return false;
        };
        self.clear_cell(index);
        self.cursor = index;
        true
    }

    fn backspace_target(&self) -> Option<usize> {
        if self.cell_occupied(self.cursor) {
            return Some(self.cursor);
        }
        (0..self.cursor)
            .rev()
            .find(|index| self.cell_occupied(*index))
            .or_else(|| {
                self.cells
                    .iter()
                    .rposition(|cell| cell.recognized.is_some() || cell.has_ink())
            })
    }

    fn cell_occupied(&self, index: usize) -> bool {
        self.cells
            .get(index)
            .is_some_and(|cell| cell.recognized.is_some() || cell.has_ink())
    }

    /// Carácter reconocido de la celda anterior, para el contexto.
    pub fn prev_recognized(&self, index: usize) -> Option<char> {
        index
            .checked_sub(1)
            .and_then(|prev| self.cells.get(prev))
            .and_then(|cell| cell.recognized)
    }

    /// Guarda el trazo en la celda. `false` si se alcanzó el tope.
    pub fn push_stroke(&mut self, index: usize, stroke: Stroke, max_strokes: u32) -> bool {
        let Some(cell) = self.cells.get_mut(index) else {
            return false;
        };
        if cell.strokes.len() as u32 >= max_strokes {
            return false;
        }
        cell.strokes.push(stroke);
        cell.clear_recognition();
        self.cursor = index;
        true
    }
}

fn scale_stroke(
    stroke: &mut Stroke,
    index: usize,
    cols: usize,
    old_size: f32,
    new_size: f32,
    pad: f32,
) {
    let col = (index % cols) as f32;
    let row = (index / cols) as f32;
    let old_ox = pad + col * old_size;
    let old_oy = pad + row * old_size;
    let new_ox = pad + col * new_size;
    let new_oy = pad + row * new_size;
    for point in &mut stroke.points {
        point.x = new_ox + (point.x - old_ox) / old_size * new_size;
        point.y = new_oy + (point.y - old_oy) / old_size * new_size;
    }
}

impl Cell {
    pub fn clear(&mut self) {
        self.strokes.clear();
        self.clear_recognition();
    }

    pub fn clear_recognition(&mut self) {
        self.recognized = None;
        self.candidates.clear();
        self.confidence = 0;
        self.strength = 0;
        self.doubtful = false;
    }

    pub fn has_ink(&self) -> bool {
        !self.strokes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::{Point, Stroke};

    #[test]
    fn rejilla_por_defecto_tiene_24_celdas() {
        let grid = Grid::new(2, 12, 48);
        assert_eq!(grid.len(), 24);
        assert_eq!(grid.pixel_width(), 576);
        assert_eq!(grid.pixel_height(), 96);
        assert_eq!(grid.cell_origin(13), (48, 48));
    }

    #[test]
    fn punto_cae_en_celda_y_margen_queda_fuera() {
        let grid = Grid::new(2, 12, 48);
        assert_eq!(grid.cell_at(10.0, 10.0, 10.0), Some(0));
        assert_eq!(grid.cell_at(58.0, 10.0, 10.0), Some(1));
        assert_eq!(grid.cell_at(10.0, 58.0, 10.0), Some(12));
        assert_eq!(grid.cell_at(4.0, 10.0, 10.0), None);
    }

    #[test]
    fn tope_de_trazos_no_pisa_la_celda() {
        let mut grid = Grid::new(2, 12, 48);
        let mut stroke = Stroke::new(false);
        stroke.points.push(Point {
            x: 12.0,
            y: 12.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            t_ms: 0,
        });
        assert!(grid.push_stroke(0, stroke.clone(), 1));
        assert!(!grid.push_stroke(0, stroke, 1));
        assert_eq!(grid.cell(0).unwrap().strokes.len(), 1);
    }

    #[test]
    fn elegir_candidato_confirma_la_celda() {
        let mut grid = Grid::new(2, 12, 48);
        grid.apply_recognition(
            0,
            crate::recognize::Recognition {
                best: Some('o'),
                candidates: vec![
                    crate::recognize::Candidate {
                        ch: 'o',
                        confidence: 70,
                    },
                    crate::recognize::Candidate {
                        ch: 'a',
                        confidence: 62,
                    },
                ],
                confidence: 70,
                strength: 8,
                doubtful: true,
                empty_profile: false,
            },
        );
        assert!(grid.cell(0).unwrap().doubtful);
        assert!(grid.choose_candidate(0, 'a'));
        assert_eq!(grid.cell(0).unwrap().recognized, Some('a'));
        assert!(!grid.cell(0).unwrap().doubtful);
        assert_eq!(grid.text(), "a");
        assert!(!grid.choose_candidate(0, 'z'));
    }

    #[test]
    fn hueco_entre_letras_es_espacio() {
        let mut grid = Grid::new(1, 4, 48);
        grid.apply_recognition(
            0,
            crate::recognize::Recognition {
                best: Some('h'),
                ..crate::recognize::Recognition::none()
            },
        );
        grid.apply_recognition(
            2,
            crate::recognize::Recognition {
                best: Some('y'),
                ..crate::recognize::Recognition::none()
            },
        );
        assert_eq!(grid.text(), "h y");
        assert!(grid.has_pending_text());
        grid.clear_all();
        assert_eq!(grid.text(), "");
        assert!(!grid.has_pending_text());
    }

    #[test]
    fn retroceso_borra_celda_actual_o_anterior() {
        let mut grid = Grid::new(1, 4, 48);
        grid.apply_recognition(
            0,
            crate::recognize::Recognition {
                best: Some('h'),
                ..crate::recognize::Recognition::none()
            },
        );
        grid.apply_recognition(
            1,
            crate::recognize::Recognition {
                best: Some('o'),
                ..crate::recognize::Recognition::none()
            },
        );
        grid.cursor = 2;
        assert!(grid.backspace());
        assert_eq!(grid.text(), "h");
        assert_eq!(grid.cursor, 1);
        grid.cursor = 1;
        assert!(grid.backspace());
        assert_eq!(grid.text(), "");
        assert!(!grid.backspace());
    }

    #[test]
    fn reescalar_celda_mueve_la_tinta() {
        let mut grid = Grid::new(1, 2, 48);
        let mut stroke = Stroke::new(false);
        stroke.points.push(Point {
            x: 10.0 + 12.0,
            y: 10.0 + 24.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            t_ms: 0,
        });
        assert!(grid.push_stroke(0, stroke, 4));
        grid.scale_cells(96, 10.0);
        let point = grid.cell(0).unwrap().strokes[0].points[0];
        assert_eq!(grid.cell_size, 96);
        assert!((point.x - (10.0 + 24.0)).abs() < 0.01);
        assert!((point.y - (10.0 + 48.0)).abs() < 0.01);
    }
}
