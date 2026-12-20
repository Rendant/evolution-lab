use crate::ui::{ALERT, AQUA, FOOD, MUTED};
use bevy_egui::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, Vec2, vec2};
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
    ) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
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
        let world = Rect::from_center_size(rect.center() + self.offset, size * scale);
        let project = |pos: Position| world.min + vec2(pos.x as f32, pos.y as f32) * scale;
        painter.rect_filled(world, 0, Color32::from_rgb(13, 29, 36));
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
        let radius = (scale * 1.12).clamp(5.0, 28.0);
        if response.clicked()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            *selection = sim
                .organisms()
                .iter()
                .map(|o| (o.id, project(o.position).distance(pointer)))
                .filter(|(_, distance)| *distance <= radius + 5.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(id, _)| id);
        }
        for pellet in sim.food() {
            let p = project(pellet.position);
            painter.circle_filled(p, radius * 0.6, FOOD.gamma_multiply(0.12));
            painter.circle_filled(p, radius * 0.32, FOOD);
        }
        for o in sim.organisms() {
            let p = project(o.position);
            let color = if !o.alive() {
                MUTED
            } else if o.integrity < 0.5 {
                ALERT
            } else {
                AQUA
            };
            painter.circle_filled(p, radius, color.gamma_multiply(0.23));
            painter.circle_stroke(p, radius, Stroke::new(1.4, color));
            if o.alive() {
                painter.circle_filled(p + vec2(-0.22, 0.12) * radius, radius * 0.37, color);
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
            "Click to inspect     /     Drag to pan     /     Scroll to zoom",
            FontId::proportional(12.0),
            MUTED,
        );
    }
}
