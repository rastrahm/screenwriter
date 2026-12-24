//! Cuadrícula de escritura. Cada celda guarda la tinta de la fase 3.

use crate::config::GridConfig;
use crate::ink::Stroke;

/// Celda con los trazos capturados. El carácter llega en la fase 5.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cell {
    pub strokes: Vec<Stroke>,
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

    pub fn clear_cell(&mut self, index: usize) {
        if let Some(cell) = self.cells.get_mut(index) {
            cell.strokes.clear();
        }
    }

    pub fn take_strokes(&mut self, index: usize) -> Vec<Stroke> {
        self.cells
            .get_mut(index)
            .map(|cell| std::mem::take(&mut cell.strokes))
            .unwrap_or_default()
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
        self.cursor = index;
        true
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
}
