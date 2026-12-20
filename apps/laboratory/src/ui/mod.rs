use crate::Lab;
use bevy::prelude::{ResMut, Result};
use bevy_egui::{
    EguiContexts,
    egui::{self, Color32, RichText, Ui, vec2},
};
use simulation_core::{
    biochemistry::{ChemicalId, NUTRIENT},
    creature::Organism,
    physiology::RECEPTORS,
    simulation::Intervention,
};

pub const AQUA: Color32 = Color32::from_rgb(77, 222, 192);
pub const FOOD: Color32 = Color32::from_rgb(249, 195, 93);
pub const MUTED: Color32 = Color32::from_rgb(148, 171, 187);
pub const ALERT: Color32 = Color32::from_rgb(255, 127, 115);
const PANEL: Color32 = Color32::from_rgb(19, 28, 39);
const BASE: Color32 = Color32::from_rgb(9, 17, 25);
const BLUE: Color32 = Color32::from_rgb(107, 175, 254);
const PATHS: [&str; 2] = ["Digestion", "Respiration"];

pub(crate) fn section(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).strong().color(AQUA).size(13.0));
    ui.separator();
}

pub(crate) fn row(ui: &mut Ui, label: &str, value: impl std::fmt::Display) {
    ui.horizontal(|ui| {
        ui.colored_label(MUTED, label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.monospace(value.to_string());
        });
    });
}

pub fn draw(mut contexts: EguiContexts, mut lab: ResMut<Lab>) -> Result {
    let ctx = contexts.ctx_mut()?;
    let mut root = Ui::new(
        ctx.clone(),
        "viewport".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    let style = root.style_mut();
    style.spacing.item_spacing = vec2(9.0, 6.0);
    style.spacing.button_padding = vec2(10.0, 6.0);
    style.visuals.panel_fill = PANEL;
    style.visuals.override_text_color = Some(Color32::from_rgb(220, 234, 243));
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(37, 53, 69);
    style.visuals.selection.bg_fill = Color32::from_rgb(24, 95, 102);
    let lab = &mut *lab;
    let frame = egui::Frame::new().fill(PANEL).inner_margin(14);
    egui::Panel::top("toolbar")
        .frame(frame)
        .show(&mut root, |ui| toolbar(ui, lab));
    egui::Panel::bottom("events")
        .default_size(112.0)
        .resizable(true)
        .frame(frame)
        .show(&mut root, |ui| statistics(ui, lab));
    if lab.inspector.tab != crate::brain::Tab::World
        && let Some(id) = lab.selected
    {
        crate::brain::panels(&mut root, frame, lab, id);
        return Ok(());
    }
    egui::Panel::left("experiment")
        .exact_size(242.0)
        .frame(frame)
        .show(&mut root, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| settings(ui, lab));
        });
    egui::Panel::right("inspector")
        .exact_size(308.0)
        .frame(frame)
        .show(&mut root, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                if let Some(id) = lab.selected {
                    if lab.tools.page == crate::instrument::Page::Chemistry {
                        inspect(ui, lab, &lab.sim.organisms()[id.0]);
                    } else {
                        crate::instrument::inspect(ui, lab, id);
                    }
                } else {
                    ui.label("Click an organism to inspect it.");
                }
            });
        });
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(BASE))
        .show(&mut root, |ui| {
            if let Some(cmd) = lab
                .view
                .draw(ui, &lab.sim, &mut lab.selected, &mut lab.tools)
            {
                crate::instrument::apply(lab, cmd);
            }
        });
    Ok(())
}

fn toolbar(ui: &mut Ui, lab: &mut Lab) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("EVOLUTION  LAB")
                .color(AQUA)
                .size(18.0)
                .strong(),
        );
        ui.add_space(14.0);
        use crate::brain::Tab;
        ui.selectable_value(&mut lab.inspector.tab, Tab::World, "World");
        ui.add_enabled_ui(lab.selected.is_some(), |ui| {
            ui.selectable_value(&mut lab.inspector.tab, Tab::Graph, "Brain");
            ui.selectable_value(&mut lab.inspector.tab, Tab::Scope, "Scope");
        });
        ui.separator();
        let paused = lab.sim.paused();
        let text = if paused { "Start" } else { "Pause" };
        if ui
            .add_sized(
                [78.0, 30.0],
                egui::Button::new(RichText::new(text).color(BASE).strong()).fill(AQUA),
            )
            .clicked()
        {
            lab.sim.set_paused(!paused);
            lab.event(if paused { "Started" } else { "Paused" });
        }
        if ui.add_enabled(paused, egui::Button::new("Step")).clicked() {
            lab.run_ticks(1);
        }
        if ui.button("Reset").clicked() {
            lab.restart(lab.sim.config().seed);
        }
        ui.separator();
        ui.label("Speed");
        ui.add(
            egui::Slider::new(&mut lab.speed, 0.25..=16.0)
                .logarithmic(true)
                .suffix("×"),
        );
        ui.separator();
        ui.monospace(format!(
            "Tick {:06}    {:.2} s",
            lab.sim.tick(),
            lab.sim.elapsed()
        ));
        ui.colored_label(
            if lab.sim.paused() { FOOD } else { AQUA },
            if lab.sim.paused() {
                "PAUSED"
            } else {
                "RUNNING"
            },
        );
    });
}

fn settings(ui: &mut Ui, lab: &mut Lab) {
    section(ui, "WORLD");
    let cfg = lab.sim.config();
    row(ui, "Seed", cfg.seed);
    row(ui, "Fixed step", format!("{} s", cfg.dt));
    row(ui, "Food supply", format!("{} /s", cfg.food_per_second));
    row(ui, "Capacity", cfg.food_capacity);
    ui.collapsing("Change seed", |ui| {
        ui.text_edit_singleline(&mut lab.next_seed);
        match lab.next_seed.parse::<u64>() {
            Ok(seed) => {
                if ui.button("Start new experiment").clicked() {
                    lab.restart(seed);
                }
            }
            Err(_) => {
                ui.colored_label(ALERT, "Enter an unsigned integer.");
            }
        }
    });
    ui.collapsing("Network preset", |ui| {
        use simulation_core::controllers::Preset;
        for (label, preset) in [
            ("Random", None),
            ("Reference · motor", Some(Preset::Motor)),
            ("Reference · vision", Some(Preset::Visual)),
            ("Reference · odor", Some(Preset::Odor)),
            ("Reference · mouth", Some(Preset::Feeding)),
            ("Plastic · association", Some(Preset::Association)),
        ] {
            if ui.selectable_label(lab.preset == preset, label).clicked() {
                lab.preset = preset;
                lab.restart(lab.sim.config().seed);
            }
        }
        ui.small("Selecting a network resets this world.");
    });
    if let Some(preset) = lab.preset {
        ui.colored_label(FOOD, format!("Reference / {preset:?}"));
    }
    if ui.button("Fit world").clicked() {
        lab.tools.follow = false;
        lab.view = Default::default();
    }
    ui.add_space(4.0);
    for (color, name) in [
        (AQUA, "Living"),
        (FOOD, "Rich food"),
        (ALERT, "Injured"),
        (MUTED, "Dead"),
    ] {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 4.0, color);
            ui.label(name);
        });
    }
    crate::instrument::settings(ui, lab);
    section(ui, "INTERVENTION");
    let Some(id) = lab.selected else {
        ui.label("Select a living organism.");
        return;
    };
    let o = &lab.sim.organisms()[id.0];
    if !o.alive() {
        ui.colored_label(ALERT, "Organism is dead");
        return;
    }
    ui.monospace(format!("Target   #{:03}", id.0));
    let mut command = None;
    let entries = lab.sim.registry().entries();
    egui::ComboBox::from_id_salt("chemical")
        .width(ui.available_width())
        .selected_text(&entries[lab.chemical].name)
        .show_ui(ui, |ui| {
            for (i, c) in entries.iter().enumerate() {
                ui.selectable_value(&mut lab.chemical, i, &c.name);
            }
        });
    ui.horizontal(|ui| {
        ui.label("Dose");
        ui.add(
            egui::DragValue::new(&mut lab.dose)
                .speed(0.1)
                .range(0.01..=1000.0)
                .suffix(" CU"),
        );
    });
    ui.horizontal(|ui| {
        let chemical = ChemicalId(lab.chemical);
        if ui.button("Inject").clicked() {
            command = Some(Intervention::Inject(chemical, lab.dose));
        }
        if ui.button("Remove").clicked() {
            command = Some(Intervention::Remove(chemical, lab.dose));
        }
    });
    if ui.button("Feed  +10 CU nutrient").clicked() {
        command = Some(Intervention::Inject(NUTRIENT, 10.0));
    }
    section(ui, "RATE COEFFICIENTS");
    for (i, name) in PATHS.iter().enumerate() {
        ui.horizontal(|ui| {
            let mut k = o.reactions[i].k;
            if ui
                .add(
                    egui::DragValue::new(&mut k)
                        .speed(0.001)
                        .range(0.0..=2.0)
                        .fixed_decimals(3),
                )
                .changed()
            {
                command = Some(Intervention::SetRate(i, k));
            }
            ui.label(*name);
        });
    }
    ui.small("Drag a value or click to type.");
    if let Some(action) = command {
        match lab.sim.apply(id, action) {
            Ok(()) => lab.event(format!("#{:03}   {action:?}", id.0)),
            Err(e) => lab.event(format!("Rejected • {e}")),
        }
    }
}

fn inspect(ui: &mut Ui, lab: &Lab, o: &Organism) {
    ui.horizontal(|ui| {
        ui.heading(format!("Organism  #{:03}", o.id.0));
        if o.alive() {
            ui.colored_label(AQUA, "ALIVE");
        } else {
            ui.colored_label(ALERT, "DEAD");
        }
    });
    ui.add_space(4.0);
    row(ui, "Age", format!("{:.2} s", o.age));
    row(
        ui,
        "Position",
        format!("{:.2}, {:.2}", o.position.x, o.position.y),
    );
    row(ui, "Mass", format!("{:.2} MU", o.mass));
    row(ui, "Integrity", format!("{:.1}%", o.integrity * 100.0));
    row(ui, "Basal demand", format!("{:.3} ATP/s", o.basal_demand));
    section(ui, "CONCENTRATIONS   /   CU");
    egui::Grid::new("chemicals")
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            for (chemical, &value) in lab
                .sim
                .registry()
                .entries()
                .iter()
                .zip(o.chemicals.values())
            {
                ui.label(&chemical.name)
                    .on_hover_text(&chemical.description);
                let (rect, _) = ui.allocate_exact_size(vec2(96.0, 6.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2, BASE);
                let fraction = (value / (value + 5.0)) as f32;
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(rect.min, vec2(rect.width() * fraction, 6.0)),
                    2,
                    BLUE,
                );
                ui.monospace(format!("{value:8.3}"));
                ui.end_row();
            }
        });
    ui.small("Half bar = 5 CU");
    section(ui, "REACTION RATES   /   CU/s");
    for (name, path) in PATHS.iter().zip(&o.reactions) {
        let rate = if o.alive() {
            path.rate(&o.chemicals).expect("validated reaction")
        } else {
            0.0
        };
        row(ui, name, format!("{rate:.4}"));
    }
    row(
        ui,
        "Maintenance · last step",
        format!("{:.4}", o.last_maintenance),
    );
    section(ui, "RECEPTOR OUTPUTS");
    for sensor in RECEPTORS {
        let name = &lab.sim.registry().entries()[sensor.chemical.0].name;
        row(
            ui,
            name,
            format!(
                "{:.4}",
                sensor.read(&o.chemicals).expect("standard receptor")
            ),
        );
    }
}

fn statistics(ui: &mut Ui, lab: &Lab) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("POPULATION").strong().color(AQUA));
        let alive = lab.sim.survivors();
        ui.monospace(format!(
            "Living  {alive} / {}     Deaths  {}     Food  {}     Interventions  {}",
            lab.sim.config().population,
            lab.sim.config().population - alive,
            lab.sim.food().len(),
            lab.sim.log().len()
        ));
    });
    ui.separator();
    ui.horizontal_top(|ui| {
        ui.colored_label(MUTED, "EVENT LOG");
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.vertical(|ui| {
                for event in &lab.events {
                    ui.monospace(event);
                }
            });
        });
    });
}
