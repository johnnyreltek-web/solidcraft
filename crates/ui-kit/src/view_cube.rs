//! An orthographic projection of a chamfered cube. The same projected polygons
//! serve as the face, edge and corner hit targets.
use crate::BackingTooltipExt as _;
use crate::view_compass::{AXES, ViewAxes};
use egui::{Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, Vec2, vec2};
use solidcraft_theme::Tokens;

type Direction = [f64; 3];

fn cross(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}
const INSET: f64 = 0.77;
const SCALE: f32 = 31.0;
pub const NAVIGATOR_SIZE: f32 = 128.0;

const FACES: [(&str, Direction, Direction); 6] = [
    ("ui.right", [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]),
    ("prefs.left", [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]),
    ("ui.back", [-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
    ("ui.front", [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
    ("ui.top", [1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
    ("ui.bottom", [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Snap(Direction),
    Home,
    TurnAround,
    Adjacent { horizontal: bool, positive: bool },
    Roll { clockwise: bool },
}

struct Facet {
    points: Vec<Pos2>,
    direction: Direction,
    face: Option<usize>,
}

fn project(axes: &ViewAxes, direction: Direction) -> Vec2 {
    let ([x, y], _) = axes.pose(direction);
    vec2(x as f32, y as f32)
}

impl Facet {
    fn contains(&self, p: Pos2) -> bool {
        let mut positive = false;
        let mut negative = false;
        for (&a, &b) in self.points.iter().zip(self.points.iter().cycle().skip(1)) {
            let side = cross(b - a, p - a);
            positive |= side > 0.001;
            negative |= side < -0.001;
        }
        !(positive && negative)
    }

    fn center(&self) -> Pos2 {
        let sum = self.points.iter().fold(Vec2::ZERO, |sum, p| sum + p.to_vec2());
        (sum / self.points.len() as f32).to_pos2()
    }
}

fn facets(axes: &ViewAxes, center: Pos2, scale: f32) -> Vec<Facet> {
    let mut visible = Vec::new();
    let mut add = |direction, vertices: &[Direction], face| {
        let (_, depth) = axes.pose(direction);
        if depth > 0.00001 {
            let mut points: Vec<_> = vertices.iter().map(|&v| center + scale * project(axes, v)).collect();
            // egui's convex fill expects clockwise vertices.
            if cross(points[1] - points[0], points[2] - points[1]) < 0.0 {
                points.reverse();
            }
            visible.push(Facet { points, direction, face });
        }
    };
    for (index, (_, direction)) in AXES.into_iter().enumerate() {
        let axis = index / 2;
        let u = (axis + 1) % 3;
        let v = (axis + 2) % 3;
        let points = [(-INSET, -INSET), (INSET, -INSET), (INSET, INSET), (-INSET, INSET)].map(|(a, b)| {
            let mut p = direction;
            p[u] = a;
            p[v] = b;
            p
        });
        add(direction, &points, Some(index));
    }
    for axis in 0..3 {
        let u = (axis + 1) % 3;
        let v = (axis + 2) % 3;
        for a in [-1.0, 1.0] {
            for b in [-1.0, 1.0] {
                let mut direction = [0.0; 3];
                direction[u] = a;
                direction[v] = b;
                let points = [(-INSET, true), (INSET, true), (INSET, false), (-INSET, false)].map(|(end, first)| {
                    let mut p = direction;
                    p[axis] = end;
                    p[if first { u } else { v }] *= INSET;
                    p
                });
                add(direction, &points, None);
            }
        }
    }
    for x in [-1.0, 1.0] {
        for y in [-1.0, 1.0] {
            for z in [-1.0, 1.0] {
                add([x, y, z], &[[x, y * INSET, z * INSET], [x * INSET, y, z * INSET], [x * INSET, y * INSET, z]], None);
            }
        }
    }
    visible
}

pub fn contains(axes: &ViewAxes, center: Pos2, p: Pos2) -> bool {
    facets(axes, center, SCALE).iter().any(|facet| facet.contains(p))
}

fn paint(painter: &Painter, axes: &ViewAxes, facets: &[Facet], scale: f32, hovered: Option<usize>) {
    let colors = solidcraft_theme::view_cube_colors();
    let mut surfaces = egui::Mesh::default();
    for (index, facet) in facets.iter().enumerate() {
        let [x, y, z] = facet.direction;
        let light = (0.33 * x - 0.2 * y + 0.7 * z) / (x * x + y * y + z * z).sqrt();
        let fill = if hovered == Some(index) {
            Tokens::get().accent
        } else {
            colors.surface[(light.mul_add(2.0, 2.0).round() as usize).min(4)]
        };
        let first = surfaces.vertices.len() as u32;
        for &point in &facet.points {
            surfaces.colored_vertex(point, fill);
        }
        for i in 2..facet.points.len() as u32 {
            surfaces.add_triangle(first, first + i - 1, first + i);
        }
    }
    painter.add(Shape::mesh(surfaces));
    // An almost edge-on facet can produce arbitrarily long polygon stroke miters.
    // Stroke each projected edge independently so the outline stays on the cube.
    for facet in facets {
        for (&a, &b) in facet.points.iter().zip(facet.points.iter().cycle().skip(1)) {
            if a.distance_sq(b) > 0.01 {
                painter.line_segment([a, b], Stroke::new(1.0, colors.outline));
            }
        }
    }
    for facet in facets {
        if let Some(index) = facet.face {
            let (label, right, down) = FACES[index];
            let text = solidcraft_ui_text::tr(label).to_uppercase();
            let galley = painter.layout_no_wrap(text, egui::FontId::proportional(scale * 0.34), colors.label);
            if galley.is_empty() {
                continue;
            }
            let fit = (1.36 * scale / galley.size().x.max(1.0)).min(1.0);
            let galley = project_label(galley, project(axes, right) * fit, project(axes, down) * fit);
            painter.add(egui::epaint::TextShape::new(facet.center(), galley, colors.label));
        }
    }
}

/// Project the laid-out glyph vertices into the plane of the face. Keep the
/// glyph atlas coordinates in the galley so egui can normalize them at paint
/// time, after all text in this frame has been laid out.
fn project_label(mut galley: std::sync::Arc<egui::Galley>, right: Vec2, down: Vec2) -> std::sync::Arc<egui::Galley> {
    let galley_data = std::sync::Arc::make_mut(&mut galley);
    let center = galley_data.mesh_bounds.center();
    let mut bounds = Rect::NOTHING;
    for placed in &mut galley_data.rows {
        let row = std::sync::Arc::make_mut(&mut placed.row);
        let mut row_bounds = Rect::NOTHING;
        for vertex in &mut row.visuals.mesh.vertices {
            let offset = vertex.pos + placed.pos.to_vec2() - center;
            vertex.pos = (right * offset.x + down * offset.y).to_pos2();
            row_bounds.extend_with(vertex.pos);
        }
        placed.pos = Pos2::ZERO;
        row.visuals.mesh_bounds = row_bounds;
        bounds = bounds.union(row_bounds);
    }
    galley_data.mesh_bounds = bounds;
    galley
}

pub fn paint_preview(painter: &Painter, rect: Rect) {
    let diagonal = std::f64::consts::FRAC_1_SQRT_2;
    let axes = ViewAxes {
        right: [diagonal, diagonal, 0.0],
        up: [-0.408248290463863, 0.408248290463863, 0.816496580927726],
        back: [0.5773502691896258, -0.5773502691896258, 0.5773502691896258],
    };
    let scale = (rect.height() * 0.28).min(SCALE);
    paint(painter, &axes, &facets(&axes, rect.center(), scale), scale, None);
}

pub fn show(ui: &mut egui::Ui, compass: &crate::view_compass::Compass) -> Option<Action> {
    let center = compass.centre;
    let facets = facets(&compass.axes, center, SCALE);
    let hover = compass.hover.filter(|_| !compass.orbiting);
    let hovered = hover.and_then(|p| facets.iter().position(|facet| facet.contains(p)));
    let painter = ui.painter_at(compass.clip);
    paint(&painter, &compass.axes, &facets, SCALE, hovered);
    for facet in &facets {
        let target = if let Some(index) = facet.face {
            AXES[index].0.to_owned()
        } else {
            AXES.into_iter()
                .filter(|(_, axis)| axis.iter().zip(facet.direction).any(|(a, b)| *a * b > 0.0))
                .map(|(name, _)| name)
                .collect::<Vec<_>>()
                .join(",")
        };
        solidcraft_ui_registry::publish_handle(&format!("axis_view:{target}"), facet.center());
    }
    solidcraft_ui_registry::publish_count("axis_view_highlights", f64::from(u8::from(hovered.is_some())));
    let mut action = hovered.and_then(|index| {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.input(|i| i.pointer.primary_clicked()).then_some(Action::Snap(facets[index].direction))
    });

    let active = hover.is_some_and(|p| Rect::from_center_size(center, Vec2::splat(NAVIGATOR_SIZE - 8.0)).contains(p));
    let tokens = Tokens::get();
    let mut button = |id: &str, offset: Vec2, size: f32, label: &str, choice, draw: &dyn Fn(Pos2, Color32, Color32)| {
        let at = center + offset;
        let rect = Rect::from_center_size(at, Vec2::splat(size));
        solidcraft_ui_registry::publish_target(id, rect);
        let response = ui.interact(rect, ui.scope_id().with(id), Sense::click());
        if active {
            let color = if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                tokens.accent
            } else {
                tokens.icon
            };
            let fill = if response.hovered() { tokens.accent_soft } else { tokens.overlay };
            draw(at, color, fill);
            if response.backing_on_hover_text(label).clicked() {
                action = Some(choice);
            }
        }
    };
    button("axis_view:home", vec2(-46.0, -43.0), 18.0, &compass.home_label, Action::Home, &|at, color, _| {
        crate::icons::paint_icon(&painter, Rect::from_center_size(at, vec2(17.0, 17.0)), "home", f32::from(color.a()) / 255.0);
    });
    if let Some(label) = &compass.turn_around_label {
        button("axis_view:turn_around", vec2(46.0, 43.0), 18.0, label, Action::TurnAround, &|at, color, _| {
            crate::icons::paint_icon(&painter, Rect::from_center_size(at, vec2(17.0, 17.0)), "turn_around", f32::from(color.a()) / 255.0);
        });
    }
    if let Some(labels) = &compass.roll_labels {
        for (index, label) in labels.iter().enumerate() {
            let clockwise = index == 1;
            let (id, offset) = if clockwise {
                ("axis_view:roll_clockwise", vec2(49.0, -27.0))
            } else {
                ("axis_view:roll_counterclockwise", vec2(25.0, -48.0))
            };
            button(id, offset, 24.0, label, Action::Roll { clockwise }, &|at, outline, fill| {
                paint_roll_arrow(&painter, at, clockwise, outline, fill);
            });
        }
    }
    // A square-on face has four neighbours, one in each screen direction. The screen
    // frame also makes these directions follow any quarter-turn roll.
    if AXES.iter().any(|(_, d)| axes_aligned(&compass.axes, *d)) {
        for (id, label, horizontal, positive, direction) in [
            ("left", "ui.view_cube_left", true, false, vec2(-1.0, 0.0)),
            ("right", "ui.view_cube_right", true, true, vec2(1.0, 0.0)),
            ("up", "ui.view_cube_up", false, true, vec2(0.0, -1.0)),
            ("down", "ui.view_cube_down", false, false, vec2(0.0, 1.0)),
        ] {
            button(
                &format!("axis_view:adjacent_{id}"),
                direction * 47.0,
                18.0,
                solidcraft_ui_text::tr(label),
                Action::Adjacent { horizontal, positive },
                &|at, outline, fill| {
                    let side = direction.rot90() * 5.5;
                    painter.add(Shape::convex_polygon(
                        vec![at + direction * 3.5, at - direction * 3.0 + side, at - direction * 3.0 - side],
                        fill,
                        Stroke::new(0.9, outline),
                    ));
                },
            );
        }
    }
    action
}

/// Both roll glyphs use the same broad, shallow curve. Reflect it across the
/// diagonal to turn the left-pointing glyph into the downward-pointing one.
fn paint_roll_arrow(painter: &Painter, at: Pos2, clockwise: bool, outline: Color32, fill: Color32) {
    let project = |x: f32, y: f32| at + if clockwise { vec2(-y, -x) } else { vec2(x, y) };
    let mut upper = Vec::with_capacity(13);
    let mut lower = Vec::with_capacity(13);
    let mut mesh = egui::Mesh::default();
    for step in 0..=12 {
        let t = step as f32 / 12.0;
        let x = -4.0 + 14.0 * t;
        let y = -2.0 + 6.0 * t * t;
        let top = project(x + 1.3 * t, y - 2.8);
        let bottom = project(x - 1.3 * t, y + 2.8);
        upper.push(top);
        lower.push(bottom);
        mesh.colored_vertex(top, fill);
        mesh.colored_vertex(bottom, fill);
        if step > 0 {
            let i = step * 2;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i + 1, i);
        }
    }
    let head = [project(-4.0, -8.0), project(-10.5, -2.0), project(-4.0, 4.0)];
    let first = mesh.vertices.len() as u32;
    for point in head {
        mesh.colored_vertex(point, fill);
    }
    mesh.add_triangle(first, first + 1, first + 2);
    painter.add(Shape::mesh(mesh));
    upper.extend(lower.into_iter().rev());
    upper.extend(head.into_iter().rev());
    painter.add(Shape::closed_line(upper, Stroke::new(0.85, outline)));
}

fn axes_aligned(axes: &ViewAxes, direction: Direction) -> bool {
    axes.pose(direction).1 > 1.0 - 1e-10
}
