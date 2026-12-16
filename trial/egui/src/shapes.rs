//! SVG paths into egui: it can only fill convex shapes itself, and knows no gradients.

use egui::{Color32, Mesh, Pos2, Shape, Stroke, pos2};
use lyon::{
    extra::parser::{ParserOptions, PathParser, Source},
    path::{Path, PathEvent, iterator::PathIterator},
    tessellation::{BuffersBuilder, FillOptions, FillTessellator, FillVertex, VertexBuffers},
};

const FLAT: f32 = 0.1;

pub fn parse(d: &str) -> Option<Path> {
    let mut builder = Path::builder();
    PathParser::new().parse(&ParserOptions::DEFAULT, &mut Source::new(d.chars()), &mut builder).ok()?;
    Some(builder.build())
}

/// `place` puts a point of the path on the screen, `color` gives each point (of the path) its colour:
/// exact for a gradient of two, as it's linear over every triangle.
pub fn fill(path: &Path, place: impl Fn(Pos2) -> Pos2, color: impl Fn(Pos2) -> Color32) -> Shape {
    let mut out: VertexBuffers<Pos2, u32> = VertexBuffers::new();
    let mut to = BuffersBuilder::new(&mut out, |v: FillVertex<'_>| pos2(v.position().x, v.position().y));
    let options = FillOptions::tolerance(FLAT).with_fill_rule(lyon::path::FillRule::NonZero);
    if FillTessellator::new().tessellate_path(path, &options, &mut to).is_err() {
        return Shape::Noop;
    }
    let mut mesh = Mesh::default();
    for p in out.vertices {
        mesh.colored_vertex(place(p), color(p));
    }
    mesh.indices = out.indices;
    Shape::mesh(mesh)
}

pub fn line(path: &Path, place: impl Fn(Pos2) -> Pos2, stroke: Stroke) -> Vec<Shape> {
    let (mut all, mut now) = (vec![], vec![]);
    for event in path.iter().flattened(FLAT) {
        match event {
            PathEvent::Begin { at } => now = vec![place(pos2(at.x, at.y))],
            PathEvent::Line { to, .. } => now.push(place(pos2(to.x, to.y))),
            PathEvent::End { .. } => all.push(Shape::line(std::mem::take(&mut now), stroke)),
            _ => {}
        }
    }
    all
}
