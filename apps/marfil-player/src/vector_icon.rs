use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, epaint, pos2};
use kurbo::{BezPath, PathEl, Point};
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers,
    math::point, path::Path,
};

pub(crate) struct VectorIcon {
    geometry: VertexBuffers<Pos2, u32>,
    bounds: Rect,
}

impl VectorIcon {
    // The bundled icons are monochrome SVGs made of filled paths in a shared view box.
    pub(crate) fn from_svg(svg: &str) -> Self {
        let document = roxmltree::Document::parse(svg).expect("valid embedded icon SVG");
        let mut geometry = VertexBuffers::new();
        let mut tessellator = FillTessellator::new();

        for node in document
            .descendants()
            .filter(|node| node.has_tag_name("path"))
        {
            if node.attribute("fill") == Some("none") {
                continue;
            }
            let source = BezPath::from_svg(node.attribute("d").expect("embedded icon path data"))
                .expect("valid embedded SVG path data");
            let mut path = Path::builder();
            let mut open = false;
            for element in source.elements() {
                let to_point = |p: Point| point(p.x as f32, p.y as f32);
                match *element {
                    PathEl::MoveTo(p) => {
                        if open {
                            path.end(false);
                        }
                        path.begin(to_point(p));
                        open = true;
                    }
                    PathEl::LineTo(p) => {
                        path.line_to(to_point(p));
                    }
                    PathEl::QuadTo(control, p) => {
                        path.quadratic_bezier_to(to_point(control), to_point(p));
                    }
                    PathEl::CurveTo(a, b, p) => {
                        path.cubic_bezier_to(to_point(a), to_point(b), to_point(p));
                    }
                    PathEl::ClosePath => {
                        path.end(true);
                        open = false;
                    }
                }
            }
            if open {
                path.end(false);
            }
            let fill_rule = if node.attribute("fill-rule") == Some("evenodd") {
                FillRule::EvenOdd
            } else {
                FillRule::NonZero
            };
            tessellator
                .tessellate_path(
                    &path.build(),
                    &FillOptions::default().with_fill_rule(fill_rule),
                    &mut BuffersBuilder::new(&mut geometry, |vertex: FillVertex| {
                        let p = vertex.position();
                        pos2(p.x, p.y)
                    }),
                )
                .expect("embedded SVG can be tessellated");
        }

        assert!(
            !geometry.indices.is_empty(),
            "embedded icon must have filled geometry"
        );
        let bounds = Rect::from_points(&geometry.vertices);
        Self { geometry, bounds }
    }

    pub(crate) fn scaled_size(&self, size: f32) -> eframe::egui::Vec2 {
        self.bounds.size() * self.scale(size)
    }

    fn scale(&self, size: f32) -> f32 {
        size / self.bounds.width().max(self.bounds.height())
    }

    pub(crate) fn paint(&self, painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let scale = self.scale(size);
        let origin = self.bounds.center();
        let vertices = self
            .geometry
            .vertices
            .iter()
            .map(|point| {
                let pos = center + (*point - origin) * scale;
                epaint::Vertex {
                    pos,
                    uv: epaint::WHITE_UV,
                    color,
                }
            })
            .collect();
        painter.add(eframe::egui::Shape::mesh(Mesh {
            vertices,
            indices: self.geometry.indices.clone(),
            ..Default::default()
        }));
    }
}
