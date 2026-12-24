//! Cuadrícula vacía de la fase 2. La tinta llega en la fase 3.

use crate::config::GridConfig;

/// Celda vacía; más adelante guardará trazos y el carácter reconocido.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cell;

/// Rejilla de escritura.
#[derive(Debug, Clone, PartialEq, Eq)]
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
            cells: vec![Cell; count],
        }
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejilla_por_defecto_tiene_24_celdas() {
        let grid = Grid::new(2, 12, 48);
        assert_eq!(grid.len(), 24);
        assert_eq!(grid.pixel_width(), 576);
        assert_eq!(grid.pixel_height(), 96);
        assert_eq!(grid.cell_origin(13), (48, 48));
    }
}
