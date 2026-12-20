use crate::{
    Lab,
    ui::{ALERT, AQUA, FOOD, MUTED, row, section},
};
use bevy_egui::egui::*;
use simulation_core::{
    biochemistry::{ATP, TOXIN},
    environment::{Composition, Source},
    sensory::Sense,
    simulation::{Intervention, Simulation},
    world::{Edit, FoodId, OrganismId, Position as P},
};
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Page {
    #[default]
    Chemistry,
    Senses,
    Motor,
    History,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Object {
    Food(FoodId),
    Rock(u64),
}
pub struct Point {
    pub at: P,
    pub tick: u64,
    angle: f64,
    speed: f64,
    contact: bool,
    bite: f64,
    odor: f64,
    toxin: f64,
    loss: f64,
    atp: f64,
    reward: f64,
    modulation: f64,
    out: [f64; 4],
    weight_change: f64,
}
pub struct Tools {
    pub page: Page,
    pub rays: bool,
    pub trail: bool,
    pub forces: bool,
    pub follow: bool,
    pub field: bool,
    pub channel: usize,
    pub opacity: f32,
    pub scale: f32,
    pub cursor: P,
    pub object: Option<Object>,
    pub points: VecDeque<Point>,
    target: Option<OrganismId>,
    drive: [f64; 4],
    ticks: u64,
    pub pick: usize,
    pub brush: Composition,
    pub dose: f64,
    pub radius: f64,
}
impl Default for Tools {
    fn default() -> Self {
        Self {
            page: Page::Chemistry,
            rays: false,
            trail: false,
            forces: false,
            follow: false,
            field: false,
            channel: 0,
            opacity: 0.75,
            scale: 0.4,
            cursor: P::default(),
            object: None,
            points: VecDeque::new(),
            target: None,
            drive: [1., 1., 0., 0.],
            ticks: 10,
            pick: 0,
            brush: Composition::RICH,
            dose: 3.,
            radius: 2.,
        }
    }
}
impl Tools {
    pub fn record(&mut self, sim: &Simulation, id: Option<OrganismId>) {
        if id != self.target {
            self.target = id;
            self.points.clear();
        }
        let Some(id) = id else { return };
        let o = &sim.organisms()[id.0];
        if !o.alive()
            && self
                .points
                .back()
                .is_some_and(|e| e.tick as f64 * sim.config().dt >= o.age)
        {
            return;
        }
        if self.points.len() >= 600 {
            self.points.pop_front();
        }
        let change = o
            .brain
            .links
            .iter()
            .zip(&sim.circuit().architecture().synapses)
            .map(|(l, d)| (l.weight - d.initial).abs())
            .sum();
        self.points.push_back(Point {
            at: o.position,
            tick: sim.tick(),
            angle: o.motion.angle,
            speed: o.motion.v.length(),
            contact: o.stats.touching,
            bite: o.action.ingested,
            odor: sim.field().sample(o.position, 0),
            toxin: o.chemicals.values()[TOXIN.0],
            loss: 1. - o.integrity,
            atp: o.chemicals.values()[ATP.0],
            reward: o.stats.reward,
            modulation: o.brain.modulation,
            out: o.action.neural,
            weight_change: change,
        });
    }
    pub fn command(&self, id: Option<OrganismId>) -> Option<Intervention> {
        let p = self.cursor;
        let mut rates = [0.; 2];
        rates[self.channel] = self.dose;
        Some(match self.pick {
            1 => Intervention::Edit(Edit::AddFood(p, self.dose, self.brush)),
            2 => Intervention::Edit(Edit::Obstacle(p, self.radius, [116, 137, 161], 0.)),
            3 => Intervention::Edit(Edit::Obstacle(p, self.radius, [245, 100, 88], 0.15)),
            4 => Intervention::Edit(Edit::Source(Source { at: p, rates })),
            5 => Intervention::Edit(Edit::Inject(p, self.channel, self.dose)),
            6 if id.is_some() => Intervention::Move(p, 0.),
            _ => return None,
        })
    }
}
pub fn settings(ui: &mut Ui, lab: &mut Lab) {
    let v = &mut lab.tools;
    let sim = &lab.sim;
    section(ui, "VIEW");
    ui.horizontal_wrapped(|ui| {
        for (name, page) in [
            ("Chemistry", Page::Chemistry),
            ("Senses", Page::Senses),
            ("Motor", Page::Motor),
            ("History", Page::History),
        ] {
            if ui.selectable_value(&mut v.page, page, name).clicked() {
                v.rays = page == Page::Senses;
                v.forces = page == Page::Motor;
                v.trail = page == Page::History;
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut v.rays, "Sensors");
        ui.checkbox(&mut v.forces, "Forces");
        ui.checkbox(&mut v.trail, "Trail");
        ui.checkbox(&mut v.follow, "Follow");
    });
    section(ui, "CHEMICAL FIELD");
    ui.horizontal(|ui| {
        ui.checkbox(&mut v.field, "Map");
        ui.selectable_value(&mut v.channel, 0, "A");
        ui.selectable_value(&mut v.channel, 1, "B");
    });
    let k = v.channel;
    let f = sim.config().field;
    row(
        ui,
        "Local",
        format!("{:.4}", sim.field().sample(v.cursor, k)),
    );
    row(ui, "Total", format!("{:.3}", sim.field().total(k)));
    if v.field {
        ui.add(Slider::new(&mut v.opacity, 0.0..=1.).text("Opacity"));
        ui.add(
            Slider::new(&mut v.scale, 0.001..=100.)
                .logarithmic(true)
                .text("Scale"),
        );
        row(ui, "Grid", format!("{} × {}", f.cols, f.rows));
        row(
            ui,
            "D / decay",
            format!("{} / {}", f.diffusion[k], f.decay[k]),
        );
        row(
            ui,
            "Substeps",
            sim.field().substeps(sim.config().dt).unwrap(),
        );
        let valid = sim
            .field()
            .cells()
            .iter()
            .all(|c| c[k].is_finite() && c[k] >= 0.);
        ui.colored_label(
            if valid { AQUA } else { ALERT },
            if valid {
                "Finite • nonnegative"
            } else {
                "Invalid concentration"
            },
        );
    }
    section(ui, "WORLD EDITOR");
    let choices = [
        "Select",
        "Food",
        "Obstacle",
        "Hazard",
        "Source",
        "Inject field",
        "Move organism",
    ];
    ComboBox::from_id_salt("tool")
        .width(ui.available_width())
        .selected_text(choices[v.pick])
        .show_ui(ui, |ui| {
            for (i, name) in choices.iter().enumerate() {
                ui.selectable_value(&mut v.pick, i, *name);
            }
        });
    if v.pick != 0 {
        ui.colored_label(FOOD, "Click in world to apply once");
        if matches!(v.pick, 2 | 3) {
            ui.add(
                DragValue::new(&mut v.radius)
                    .range(0.1..=10.)
                    .prefix("Radius "),
            );
        } else if v.pick != 6 {
            ui.add(
                DragValue::new(&mut v.dose)
                    .range(0.01..=1000.)
                    .prefix("Amount / rate "),
            );
        }
    }
    let mut edit = None;
    if let Some(Object::Food(id)) = v.object
        && let Some(food) = sim.food().iter().find(|f| f.id == id)
    {
        row(
            ui,
            &format!("Food #{}", id.0),
            format!("{:.3} left", food.remaining),
        );
        if ui.button("Remove food").clicked() {
            edit = Some(Edit::RemoveFood(id));
        }
    }
    if v.pick == 1 || matches!(v.object, Some(Object::Food(_))) {
        ui.horizontal(|ui| {
            for (label, c) in [
                ("Rich", Composition::RICH),
                ("Lean", Composition::LEAN),
                ("Toxic", Composition::TOXIC),
            ] {
                if ui.button(label).clicked() {
                    v.brush = c;
                }
            }
        });
        ui.color_edit_button_srgb(&mut v.brush.color);
        for (i, name) in ["Nutrient", "Flavor", "Bitter", "Toxin"].iter().enumerate() {
            ui.add(
                DragValue::new(&mut v.brush.compounds[i])
                    .range(0.0..=10.)
                    .speed(0.01)
                    .prefix(format!("{name} ")),
            );
        }
        for (i, rate) in v.brush.odor.iter_mut().enumerate() {
            ui.add(
                DragValue::new(rate)
                    .range(0.0..=10.)
                    .speed(0.01)
                    .prefix(format!("Emission {i} ")),
            );
        }
        if let Some(Object::Food(id)) = v.object
            && ui.button("Apply to food").clicked()
        {
            edit = Some(Edit::ChangeFood(id, v.brush));
        }
    }
    if let Some(Object::Rock(id)) = v.object
        && let Some(r) = sim.rocks().iter().find(|r| r.id == id)
    {
        row(ui, "Obstacle", id);
        row(ui, "Hazard / s", r.hazard);
        if ui.button("Remove obstacle").clicked() {
            edit = Some(Edit::RemoveObstacle(id));
        }
    }
    if let Some(cmd) = edit {
        v.object = None;
        apply(lab, Intervention::Edit(cmd));
    }
}
pub fn apply(lab: &mut Lab, cmd: Intervention) {
    match lab.sim.apply(lab.selected.unwrap_or(OrganismId(0)), cmd) {
        Ok(()) => lab.event(format!("Experiment  {cmd:?}")),
        Err(e) => lab.event(e),
    }
}
pub fn inspect(ui: &mut Ui, lab: &mut Lab, id: OrganismId) {
    let sim = &lab.sim;
    let b = sim.config().body.as_ref().unwrap();
    let o = &sim.organisms()[id.0];
    let v = &mut lab.tools;
    ui.heading(format!("Organism #{:03}", id.0));
    match v.page {
        Page::Senses => {
            section(ui, "VISUAL INPUT");
            ui.horizontal(|ui| {
                for (s, r) in b.sensors.iter().zip(&o.senses.readings) {
                    if matches!(s.kind, Sense::Ray { .. }) {
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(19., 32.), bevy_egui::egui::Sense::hover());
                        let c = r.values.map(|x| (x * 255.) as u8);
                        ui.painter()
                            .rect_filled(rect, 2, Color32::from_rgb(c[1], c[2], c[3]));
                        resp.on_hover_text(format!("Ray {}   {:.3}", s.id, r.values[0]));
                    }
                }
            });
            row(ui, "ATP / tick", format!("{:.6}", o.senses.cost));
            for (s, r) in b.sensors.iter().zip(&o.senses.readings) {
                let name = format!("{:?}", s.kind);
                let label = name.split([' ', '(']).next().unwrap();
                ui.collapsing(
                    format!(
                        "{:02}   {label}   → {}     {:.3}",
                        s.id, s.input.0, r.values[0]
                    ),
                    |ui| {
                        ui.label(name);
                        ui.monospace(format!(
                            "x {:.2}  y {:.2}   t {}",
                            r.origin.x, r.origin.y, r.tick
                        ));
                        ui.label(format!(
                            "Channels {}–{}   {:.2} Hz",
                            s.input.0,
                            s.input.0 + s.width() - 1,
                            1. / (sim.config().dt * s.every as f64)
                        ));
                        ui.label(format!("Raw {:.4}   K {:.2}", r.raw, s.half));
                        ui.label(match s.kind {
                            Sense::Ray { .. } => "1 / (1 + (d/K)²) × RGB",
                            Sense::Touch { .. } => "Binary contact",
                            Sense::Spin | Sense::Forward | Sense::Activation(0 | 1) => {
                                "0.5 + 0.5 tanh(x/K)"
                            }
                            Sense::Activation(_) => "Activation",
                            _ => "C / (K + C)",
                        });
                        ui.label(format!("ATP {:.6} / sample", s.atp));
                    },
                );
            }
        }
        Page::Motor => {
            section(ui, "ACTUATORS");
            for (i, name) in ["Left", "Right", "Mouth", "Gland"].iter().enumerate() {
                ui.strong(*name);
                row(
                    ui,
                    "Neural / target / actual",
                    format!(
                        "{:.2} / {:.2} / {:.2}",
                        o.action.neural[i], o.action.requested[i], o.action.actual[i]
                    ),
                );
            }
            let m = o.motion;
            row(
                ui,
                "Force L / R",
                format!("{:.2} / {:.2}", m.force[0], m.force[1]),
            );
            row(ui, "Velocity x / y", format!("{:.2} / {:.2}", m.v.x, m.v.y));
            for (name, x) in [
                ("Torque", m.torque),
                ("Angle (rad)", m.angle),
                ("Angular rate", m.omega),
                ("Ingestion / s", o.action.ingested / sim.config().dt),
                ("Secretion / s", o.action.secreted / sim.config().dt),
                ("Motor ATP", o.action.atp),
            ] {
                row(ui, name, format!("{x:.5}"));
            }
            if o.action.limited {
                ui.colored_label(ALERT, "ATP limited");
            }
            if o.action.stimulus.is_some() {
                ui.colored_label(FOOD, "Experimental override");
            }
            section(ui, "EXPERIMENTAL PULSE");
            for (i, name) in ["Left", "Right", "Mouth", "Gland"].iter().enumerate() {
                ui.add(
                    Slider::new(&mut v.drive[i], (if i < 2 { -1. } else { 0. })..=1.).text(*name),
                );
            }
            ui.add(
                DragValue::new(&mut v.ticks)
                    .range(1..=1000)
                    .suffix(" ticks"),
            );
            if ui.button("Stimulate actuators").clicked() {
                let cmd = Intervention::Drive(v.drive, v.ticks);
                apply(lab, cmd);
            }
        }
        Page::History => {
            section(ui, "TIMELINE   /   600 TICKS");
            row(
                ui,
                "Contacts / bites",
                format!("{} / {}", o.stats.contacts, o.stats.bites),
            );
            row(ui, "Travel", format!("{:.2}", o.motion.travel));
            ui.colored_label(MUTED, "Newest first • expand to inspect");
            for e in v.points.iter().rev() {
                ui.collapsing(format!("{}   ATP {:.2}    Bite {:.2}",e.tick,e.atp,e.bite),|ui|{
 ui.monospace(format!("XY {:.2} {:.2}   θ {:.2}\nSpeed {:.3}   Contact {}\nOdor {:.3}  Toxin {:.3}\nTissue loss {:.4}\nReward {:.5}  M {:.4}\nOutput {:.2?}\nSum |Δw| {:.6}",e.at.x,e.at.y,e.angle,e.speed,e.contact,e.odor,e.toxin,e.loss,e.reward,e.modulation,e.out,e.weight_change));
 });
            }
        }
        Page::Chemistry => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renders_overlays_and_caps_history() {
        let mut lab = Lab::new();
        lab.tools.field = true;
        lab.tools.trail = true;
        lab.tools.rays = true;
        lab.tools.forces = true;
        lab.run_ticks(1);
        for _ in 0..650 {
            lab.tools.record(&lab.sim, lab.selected);
        }
        assert_eq!(lab.tools.points.len(), 600);
        let ctx = Context::default();
        for page in [Page::Senses, Page::Motor, Page::History] {
            lab.tools.page = page;
            let mut out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 840.))),
                    ..Default::default()
                },
                |ui| {
                    Panel::left("test controls").show(ui, |ui| settings(ui, &mut lab));
                    Panel::right("test data").show(ui, |ui| inspect(ui, &mut lab, OrganismId(0)));
                    CentralPanel::default().show(ui, |ui| {
                        lab.view
                            .draw(ui, &lab.sim, &mut lab.selected, &mut lab.tools)
                    });
                },
            );
            out.textures_delta.clear();
            assert!(!out.shapes.is_empty());
        }
    }
}
