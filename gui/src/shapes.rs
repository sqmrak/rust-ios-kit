// expressive shapes of material 3, the outlines come from compose material3 (apache 2.0)
use eframe::egui::{epaint::Vertex, pos2, Color32, Mesh, Painter, Pos2, Shape, Stroke};
use std::sync::OnceLock;

const SOURCES: [&str; 8] = [
    include_str!("../assets/shapes/Circle.svg"),
    include_str!("../assets/shapes/Cookie9Sided.svg"),
    include_str!("../assets/shapes/Cookie12Sided.svg"),
    include_str!("../assets/shapes/Cookie4Sided.svg"),
    include_str!("../assets/shapes/Cookie6Sided.svg"),
    include_str!("../assets/shapes/Clover4Leaf.svg"),
    include_str!("../assets/shapes/Clover8Leaf.svg"),
    include_str!("../assets/shapes/SoftBurst.svg"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Circle,
    Cookie9,
    Cookie12,
    Cookie4,
    Cookie6,
    Clover4,
    Clover8,
    SoftBurst,
}

// points of every outline, the same count for all of them so two can be blended
const SAMPLES: usize = 144;

// samples the first path of an svg made of M and C commands, in a box from -0.5 to 0.5
pub fn parse(svg: &str) -> Option<Vec<Pos2>> {
    let data = svg.split("d=\"").nth(1)?.split('"').next()?;
    let mut numbers = Vec::new();
    let mut curves: Vec<[Pos2; 4]> = Vec::new();
    let mut last = None;
    for token in data.split_whitespace() {
        match token {
            "M" | "C" => numbers.clear(),
            "Z" => break,
            _ => {
                numbers.push(token.parse::<f32>().ok()? / 100.0 - 0.5);
                match (last, numbers.len()) {
                    (None, 2) => {
                        last = Some(pos2(numbers[0], numbers[1]));
                        numbers.clear();
                    }
                    (Some(start), 6) => {
                        let end = pos2(numbers[4], numbers[5]);
                        curves.push([start, pos2(numbers[0], numbers[1]), pos2(numbers[2], numbers[3]), end]);
                        last = Some(end);
                        numbers.clear();
                    }
                    _ => {}
                }
            }
        }
    }
    (!curves.is_empty()).then(|| resample(&curves))
}

// walks the outline clockwise and takes points by angle from the center, the shapes are star shaped
fn resample(curves: &[[Pos2; 4]]) -> Vec<Pos2> {
    let mut polar: Vec<(f32, f32)> = Vec::new();
    for [a, b, c, d] in curves {
        for step in 0..24 {
            let t = step as f32 / 24.0;
            let u = 1.0 - t;
            let x = u * u * u * a.x + 3.0 * u * u * t * b.x + 3.0 * u * t * t * c.x + t * t * t * d.x;
            let y = u * u * u * a.y + 3.0 * u * u * t * b.y + 3.0 * u * t * t * c.y + t * t * t * d.y;
            polar.push((y.atan2(x).rem_euclid(std::f32::consts::TAU), x.hypot(y)));
        }
    }
    polar.sort_by(|a, b| a.0.total_cmp(&b.0));
    (0..SAMPLES)
        .map(|i| {
            let angle = i as f32 / SAMPLES as f32 * std::f32::consts::TAU;
            let next = polar.partition_point(|p| p.0 < angle) % polar.len();
            let previous = (next + polar.len() - 1) % polar.len();
            let span = (polar[next].0 - polar[previous].0).rem_euclid(std::f32::consts::TAU);
            let t = if span > 0.0 { (angle - polar[previous].0).rem_euclid(std::f32::consts::TAU) / span } else { 0.0 };
            let radius = polar[previous].1 + (polar[next].1 - polar[previous].1) * t.clamp(0.0, 1.0);
            pos2(angle.cos() * radius, angle.sin() * radius)
        })
        .collect()
}

pub fn outline(kind: Kind) -> &'static [Pos2] {
    static SHAPES: OnceLock<Vec<Vec<Pos2>>> = OnceLock::new();
    let shapes = SHAPES.get_or_init(|| {
        SOURCES.iter().map(|svg| parse(svg).expect("the bundled shapes are valid paths")).collect()
    });
    &shapes[kind as usize]
}

// fills a shape, blended between two kinds, turned by angle radians
pub fn paint(painter: &Painter, center: Pos2, size: f32, from: Kind, to: Kind, blend: f32, angle: f32, color: Color32) {
    let (sin, cos) = angle.sin_cos();
    let points: Vec<Pos2> = outline(from)
        .iter()
        .zip(outline(to))
        .map(|(a, b)| {
            let p = a.to_vec2() + (b.to_vec2() - a.to_vec2()) * blend;
            center + eframe::egui::vec2(p.x * cos - p.y * sin, p.x * sin + p.y * cos) * size
        })
        .collect();
    let mut mesh = Mesh::default();
    let vertex = |pos| Vertex { pos, uv: eframe::egui::epaint::WHITE_UV, color };
    mesh.vertices.push(vertex(center));
    mesh.vertices.extend(points.iter().map(|p| vertex(*p)));
    for i in 0..points.len() as u32 {
        mesh.indices.extend([0, i + 1, (i + 1) % points.len() as u32 + 1]);
    }
    painter.add(Shape::mesh(mesh));
    // the mesh has hard edges, a thin line of the same color smooths them
    if color.is_opaque() {
        painter.add(Shape::closed_line(points, Stroke::new(1.0, color)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_shape_parses_inside_its_box() {
        for svg in SOURCES {
            let points = parse(svg).unwrap();
            assert_eq!(points.len(), SAMPLES);
            assert!(points.iter().all(|p| p.x.abs() <= 0.51 && p.y.abs() <= 0.51));
        }
    }

    #[test]
    fn a_circle_keeps_one_radius() {
        for p in outline(Kind::Circle) {
            assert!((p.to_vec2().length() - 0.5).abs() < 0.02, "{p:?}");
        }
    }

    #[test]
    fn broken_paths_are_refused() {
        assert!(parse("<svg/>").is_none());
        assert!(parse("<path d=\"M a b C 1\"/>").is_none());
    }
}
