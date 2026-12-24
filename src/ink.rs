//! Tinta: puntos, trazos y colector. El reconocimiento llega en la fase 5.

use crate::config::InkConfig;

/// Punto de un trazo, en coordenadas del área de dibujo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub t_ms: u32,
}

/// Trazo entre contacto y levantamiento.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub points: Vec<Point>,
    pub has_pressure: bool,
}

impl Stroke {
    pub fn new(has_pressure: bool) -> Self {
        Self {
            points: Vec::new(),
            has_pressure,
        }
    }

    pub fn length_px(&self) -> f32 {
        self.points
            .windows(2)
            .map(|pair| {
                let dx = pair[1].x - pair[0].x;
                let dy = pair[1].y - pair[0].y;
                dx.hypot(dy)
            })
            .sum()
    }

    pub fn is_accidental(&self, min_points: u32, min_length_px: u32) -> bool {
        (self.points.len() as u32) < min_points || self.length_px() < min_length_px as f32
    }

    /// Recorta cada punto al rectángulo de la celda de origen.
    pub fn clip_to_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        for point in &mut self.points {
            point.x = point.x.clamp(x0, x1);
            point.y = point.y.clamp(y0, y1);
        }
    }

    /// Conserva el primero, el último y un muestreo uniforme si hay demasiados puntos.
    pub fn subsample(&mut self, max_points: u32) {
        let max_points = max_points.max(2) as usize;
        if self.points.len() <= max_points {
            return;
        }
        let last = self.points.len() - 1;
        let mut kept = Vec::with_capacity(max_points);
        for i in 0..max_points {
            let index = i * last / (max_points - 1);
            kept.push(self.points[index]);
        }
        self.points = kept;
    }
}

/// Origen del evento de tinta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerKind {
    Pen,
    Mouse,
    Touch,
}

/// Resultado de cerrar un trazo.
#[derive(Debug, Clone, PartialEq)]
pub enum StrokeEnd {
    Saved { cell: usize, stroke: Stroke },
    Accidental,
    Full,
    Ignored,
}

/// Acumula el trazo en curso y aplica hover, palma y mínimos.
#[derive(Debug)]
pub struct InkCollector {
    hover_draws: bool,
    palm_reject: bool,
    min_points: u32,
    min_length_px: u32,
    max_points: u32,
    current: Option<Stroke>,
    origin_cell: Option<usize>,
    started_ms: u32,
    pen_in_proximity: bool,
    pub hover_ignored: u32,
}

impl InkCollector {
    pub fn from_config(config: &InkConfig) -> Self {
        Self {
            hover_draws: config.hover_draws,
            palm_reject: config.palm_reject,
            min_points: config.min_stroke_points,
            min_length_px: config.min_stroke_length_px,
            max_points: config.max_points_per_stroke,
            current: None,
            origin_cell: None,
            started_ms: 0,
            pen_in_proximity: false,
            hover_ignored: 0,
        }
    }

    pub fn set_pen_proximity(&mut self, nearby: bool) {
        self.pen_in_proximity = nearby;
    }

    pub fn pen_in_proximity(&self) -> bool {
        self.pen_in_proximity
    }

    pub fn current_stroke(&self) -> Option<&Stroke> {
        self.current.as_ref()
    }

    pub fn origin_cell(&self) -> Option<usize> {
        self.origin_cell
    }

    pub fn on_hover(&mut self) {
        if !self.hover_draws {
            self.hover_ignored = self.hover_ignored.saturating_add(1);
        }
    }

    /// Empieza un trazo si el puntero puede pintar en esa celda.
    pub fn on_down(
        &mut self,
        point: Point,
        cell: Option<usize>,
        kind: PointerKind,
        allow_mouse: bool,
        prefer_pen: bool,
    ) -> bool {
        if self.should_ignore(kind, allow_mouse, prefer_pen) {
            return false;
        }
        let Some(cell) = cell else {
            return false;
        };
        let mut stroke = Stroke::new(kind == PointerKind::Pen && point.pressure > 0.0);
        self.started_ms = point.t_ms;
        stroke.points.push(point);
        self.current = Some(stroke);
        self.origin_cell = Some(cell);
        true
    }

    pub fn on_move(&mut self, mut point: Point) {
        let Some(stroke) = self.current.as_mut() else {
            self.on_hover();
            return;
        };
        point.t_ms = point.t_ms.saturating_sub(self.started_ms);
        if stroke.has_pressure && point.pressure <= 0.0 {
            stroke.has_pressure = false;
        }
        stroke.points.push(point);
        if stroke.points.len() as u32 > self.max_points {
            stroke.subsample(self.max_points);
        }
    }

    pub fn on_up(&mut self) -> StrokeEnd {
        let Some(mut stroke) = self.current.take() else {
            return StrokeEnd::Ignored;
        };
        let Some(cell) = self.origin_cell.take() else {
            return StrokeEnd::Ignored;
        };
        stroke.subsample(self.max_points);
        if stroke.is_accidental(self.min_points, self.min_length_px) {
            return StrokeEnd::Accidental;
        }
        StrokeEnd::Saved { cell, stroke }
    }

    fn should_ignore(&self, kind: PointerKind, allow_mouse: bool, prefer_pen: bool) -> bool {
        match kind {
            PointerKind::Touch => self.palm_reject && self.pen_in_proximity,
            PointerKind::Mouse => !allow_mouse || (prefer_pen && self.pen_in_proximity),
            PointerKind::Pen => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::InkConfig;

    fn collector() -> InkCollector {
        InkCollector::from_config(&InkConfig::default())
    }

    fn point(x: f32, y: f32, t: u32) -> Point {
        Point {
            x,
            y,
            pressure: 0.5,
            tilt_x: 0.0,
            tilt_y: 0.0,
            t_ms: t,
        }
    }

    #[test]
    fn hover_no_empieza_trazo() {
        let mut ink = collector();
        ink.on_hover();
        assert!(ink.current_stroke().is_none());
        assert_eq!(ink.hover_ignored, 1);
    }

    #[test]
    fn toque_corto_se_descarta() {
        let mut ink = collector();
        assert!(ink.on_down(point(10.0, 10.0, 0), Some(0), PointerKind::Pen, true, true));
        ink.on_move(point(11.0, 10.0, 8));
        assert_eq!(ink.on_up(), StrokeEnd::Accidental);
    }

    #[test]
    fn trazo_valido_queda_en_celda_de_origen() {
        let mut ink = collector();
        assert!(ink.on_down(
            point(10.0, 10.0, 100),
            Some(3),
            PointerKind::Pen,
            true,
            true
        ));
        ink.on_move(point(18.0, 12.0, 120));
        ink.on_move(point(26.0, 16.0, 140));
        match ink.on_up() {
            StrokeEnd::Saved { cell, stroke } => {
                assert_eq!(cell, 3);
                assert_eq!(stroke.points.len(), 3);
                assert!(stroke.length_px() >= 6.0);
            }
            other => panic!("se esperaba trazo guardado, llegó {other:?}"),
        }
    }

    #[test]
    fn raton_se_ignora_si_hay_lapiz_cerca() {
        let mut ink = collector();
        ink.set_pen_proximity(true);
        assert!(!ink.on_down(
            point(10.0, 10.0, 0),
            Some(0),
            PointerKind::Mouse,
            true,
            true
        ));
    }

    #[test]
    fn submuestrea_si_hay_demasiados_puntos() {
        let mut stroke = Stroke::new(true);
        for i in 0..20 {
            stroke.points.push(point(i as f32, 0.0, i));
        }
        stroke.subsample(5);
        assert_eq!(stroke.points.len(), 5);
        assert_eq!(stroke.points[0].x, 0.0);
        assert_eq!(stroke.points[4].x, 19.0);
    }
}
