use crate::{
    instrument::{Object, Tools},
    ui::{ALERT, AQUA, FOOD, MUTED},
};
use simulation_core::{sensory::Sense, simulation::Intervention, world::FOOD_RADIUS};
fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}
use bevy_egui::egui::{self, Align2, Color32, FontId, Rect, Stroke, StrokeKind, Vec2, vec2};
use simulation_core::{
    simulation::Simulation,
    world::{OrganismId, Position},
};

pub struct View {
    zoom: f32,
    offset: Vec2,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            offset: Vec2::ZERO,
        }
    }
}

impl View {
    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        sim: &Simulation,
        selection: &mut Option<OrganismId>,
        tools: &mut Tools,
    ) -> Option<Intervention> {
        let mut command = None;
        let (response, painter) =
            ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
        let rect = response.rect;
        let cfg = sim.config();
        let size = vec2(cfg.width as f32, cfg.height as f32);
        let fit = ((rect.width() - 54.0) / size.x)
            .min((rect.height() - 86.0) / size.y)
            .max(0.01);
        self.offset += response.drag_delta();
        if response.hovered()
            && let Some(pointer) = response.hover_pos()
        {
            let wheel = ui.input(|i| i.smooth_scroll_delta().y);
            let next = (self.zoom * (wheel * 0.003).exp()).clamp(0.5, 12.0);
            self.offset += (pointer - rect.center() - self.offset) * (1.0 - next / self.zoom);
            self.zoom = next;
        }
        let scale = fit * self.zoom;
        if tools.follow
            && let Some(id) = *selection
        {
            let c = sim.organisms()[id.0].position;
            self.offset = (size * 0.5 - vec2(c.x as f32, c.y as f32)) * scale;
        }
        let world = Rect::from_center_size(rect.center() + self.offset, size * scale);
        let project = |pos: Position| world.min + vec2(pos.x as f32, pos.y as f32) * scale;
        painter.rect_filled(world, 0, Color32::from_rgb(13, 29, 36));
        let body = cfg.body.as_ref().unwrap();
        let h = &body.hull;
        if tools.field {
            let cell = world.size() / vec2(cfg.field.cols as f32, cfg.field.rows as f32);
            for (i, value) in sim.field().cells().iter().enumerate() {
                let a = (value[tools.channel] as f32 / tools.scale).min(1.) * tools.opacity;
                if a < 0.004 {
                    continue;
                }
                let p = world.min
                    + cell * vec2((i % cfg.field.cols) as f32, (i / cfg.field.cols) as f32);
                painter.rect_filled(
                    Rect::from_min_size(p, cell + vec2(0.3, 0.3)),
                    0,
                    (if tools.channel == 0 { AQUA } else { ALERT }).gamma_multiply(a),
                );
            }
        }
        for i in 1..20 {
            let t = i as f32 / 20.0;
            let stroke = Stroke::new(1.0, Color32::from_rgb(22, 43, 51));
            painter.vline(world.left() + t * world.width(), world.y_range(), stroke);
            painter.hline(world.x_range(), world.top() + t * world.height(), stroke);
        }
        painter.rect_stroke(
            world,
            0,
            Stroke::new(1.0, Color32::from_rgb(60, 104, 119)),
            StrokeKind::Inside,
        );
        let radius = scale * h.radius as f32;
        if let Some(pointer) = response.hover_pos() {
            let q = (pointer - world.min) / scale;
            tools.cursor = Position::new(q.x as f64, q.y as f64);
        }
        if tools.trail {
            for (e, f) in tools.points.iter().zip(tools.points.iter().skip(1)) {
                painter.line_segment([project(e.at), project(f.at)], Stroke::new(1.5, FOOD));
            }
        }
        for s in sim.sources() {
            let p = project(s.at);
            painter.circle_stroke(p, 7., Stroke::new(2., Color32::WHITE));
            painter.text(
                p,
                Align2::CENTER_CENTER,
                "+",
                FontId::monospace(11.),
                Color32::WHITE,
            );
        }
        for rock in sim.rocks() {
            let p = project(rock.at);
            painter.circle_filled(p, rock.radius as f32 * scale, rgb(rock.color));
            if tools.object == Some(Object::Rock(rock.id)) {
                painter.circle_stroke(
                    p,
                    rock.radius as f32 * scale + 2.,
                    Stroke::new(1., Color32::WHITE),
                );
            }
        }
        if response.clicked()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            if tools.pick != 0 {
                command = tools.command(*selection);
                tools.pick = 0;
            } else {
                let picked = sim
                    .organisms()
                    .iter()
                    .map(|o| (o.id, project(o.position).distance(pointer)))
                    .filter(|(_, distance)| *distance <= radius + 5.0)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(id, _)| id);
                tools.object = None;
                if picked.is_some() && !ui.input(|i| i.modifiers.shift) {
                    if picked != *selection {
                        tools.points.clear();
                    }
                    *selection = picked;
                } else if let Some(f) = sim.food().iter().find(|f| {
                    project(f.position).distance(pointer) < FOOD_RADIUS as f32 * scale + 4.
                }) {
                    tools.object = Some(Object::Food(f.id));
                    tools.brush = f.composition;
                } else if let Some(r) = sim
                    .rocks()
                    .iter()
                    .find(|f| project(f.at).distance(pointer) < f.radius as f32 * scale)
                {
                    tools.object = Some(Object::Rock(r.id));
                }
            }
        }
        for pellet in sim.food() {
            let p = project(pellet.position);
            let r = scale * FOOD_RADIUS as f32;
            painter.circle_filled(p, r, rgb(pellet.composition.color));
            if tools.object == Some(Object::Food(pellet.id)) {
                painter.circle_stroke(p, r + 3., Stroke::new(1., Color32::WHITE));
            }
        }
        for o in sim.organisms() {
            let p = project(o.position);
            let color = if !o.alive() {
                MUTED
            } else if o.integrity < 0.5 {
                ALERT
            } else {
                rgb(h.color)
            };
            painter.circle_filled(p, radius, color.gamma_multiply(0.23));
            painter.circle_stroke(p, radius, Stroke::new(1.4, color));
            if o.alive() {
                let local = |v: Position| project(o.position + v.rotate(o.motion.angle));
                let mouth = local(h.mouth);
                painter.line_segment([p, mouth], Stroke::new(1.4, color));
                painter.circle_filled(mouth, 1.6 + o.action.actual[2] as f32 * 2., FOOD);
                let focus = *selection == Some(o.id);
                for (i, side) in [-1., 1.].iter().enumerate() {
                    let m = local(Position::new(-0.3, h.separation * side * 0.5));
                    painter.circle_filled(m, 1.4, color);
                    if focus && tools.forces {
                        painter.arrow(
                            m,
                            (mouth - p).normalized() * o.motion.force[i] as f32 * 8.,
                            Stroke::new(2., FOOD),
                        );
                    }
                }
                if focus && tools.rays {
                    painter.circle_stroke(mouth, h.reach as f32 * scale, Stroke::new(1., FOOD));
                    for (s, r) in body.sensors.iter().zip(&o.senses.readings) {
                        if !r.powered {
                            continue;
                        }
                        match s.kind {
                            Sense::Ray { .. } => {
                                let end = project(r.end);
                                painter.line_segment(
                                    [project(r.origin), end],
                                    Stroke::new(1., AQUA.gamma_multiply(0.5)),
                                );
                                if r.values[0] > 0. {
                                    painter.circle_filled(end, 2., Color32::WHITE);
                                }
                                if let Some(q) = r.hidden {
                                    painter.circle_stroke(project(q), 3., Stroke::new(1., ALERT));
                                }
                            }
                            Sense::Odor(k) => {
                                painter.circle_stroke(
                                    project(r.origin),
                                    3. + k as f32,
                                    Stroke::new(1., if k == 0 { AQUA } else { ALERT }),
                                );
                            }
                            Sense::Touch { angle, width } => {
                                for j in 0..6 {
                                    let a = angle - width / 2. + j as f64 * width / 6.;
                                    let edge = |a| local(Position::axis(a) * (h.radius + 0.35));
                                    painter.line_segment(
                                        [edge(a), edge(a + width / 6.)],
                                        Stroke::new(
                                            1.5,
                                            if r.values[0] > 0. { ALERT } else { MUTED },
                                        ),
                                    );
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            if Some(o.id) == *selection {
                painter.circle_stroke(p, radius + 4.0, Stroke::new(1.5, Color32::WHITE));
                painter.text(
                    p + vec2(radius + 7.0, -radius),
                    Align2::LEFT_BOTTOM,
                    format!("#{:03}", o.id.0),
                    FontId::monospace(13.0),
                    Color32::WHITE,
                );
            }
        }
        painter.text(
            rect.left_top() + vec2(12.0, 10.0),
            Align2::LEFT_TOP,
            format!(
                "WORLD   /   {:.0} × {:.0} u     {:.0}%",
                size.x,
                size.y,
                self.zoom * 100.0
            ),
            FontId::monospace(12.0),
            MUTED,
        );
        painter.text(
            rect.center_bottom() - vec2(0.0, 10.0),
            Align2::CENTER_BOTTOM,
            "Click to inspect   /   Shift + click object   /   Drag to pan   /   Scroll to zoom",
            FontId::proportional(12.0),
            MUTED,
        );
        command
    }
}
