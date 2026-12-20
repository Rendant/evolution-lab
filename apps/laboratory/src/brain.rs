use crate::{
    Lab,
    ui::{ALERT, AQUA, FOOD, MUTED, row, section},
};
use bevy_egui::egui::*;
use simulation_core::{
    biochemistry::{DAMAGE, REWARD},
    neural::*,
    simulation::{Intervention, Simulation},
    world::OrganismId,
};
use std::time::{Duration, Instant};

#[derive(PartialEq)]
pub enum Tab {
    World,
    Graph,
    Scope,
}
pub struct Inspector {
    pub tab: Tab,
    pub scope: Option<Scope>,
    n: usize,
    s: usize,
    channel: usize,
    current: f64,
    duration: u64,
    signal: f64,
    zoom: f32,
    pan: Vec2,
    role: Option<Role>,
    active: bool,
    minimum: f64,
    neighbors: bool,
    positions: Vec<Vec2>,
    plots: Vec<Sample>,
    refresh: Instant,
    window: usize,
}
impl Default for Inspector {
    fn default() -> Self {
        Self {
            tab: Tab::World,
            scope: None,
            n: 0,
            s: 0,
            channel: 5,
            current: 3.,
            duration: 50,
            signal: 1.,
            zoom: 1.,
            pan: Vec2::ZERO,
            role: None,
            active: false,
            minimum: 0.,
            neighbors: false,
            positions: vec![],
            plots: vec![],
            refresh: Instant::now(),
            window: 500,
        }
    }
}
impl Inspector {
    pub fn observe(&mut self, id: Option<OrganismId>) {
        if self.tab == Tab::World || id.is_none() {
            self.scope = None;
            self.plots.clear();
            return;
        }
        let target = id.unwrap();
        if self
            .scope
            .as_ref()
            .is_none_or(|p| p.target != target || p.neuron.0 != self.n || p.synapse.0 != self.s)
        {
            self.scope = Some(Scope::new(target, NeuronId(self.n), SynapseId(self.s)));
            self.plots.clear();
        }
    }
}
pub fn panels(root: &mut Ui, frame: Frame, lab: &mut Lab, id: OrganismId) {
    let state = &mut lab.inspector;
    let sim = &lab.sim;
    let a = sim.circuit().architecture();
    let b = &sim.organisms()[id.0].brain;
    state.observe(Some(id));
    let mut action = None;
    Panel::left("drive")
        .exact_size(258.)
        .frame(frame)
        .show(root, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                ui.heading(format!("Brain   #{:03}", id.0));
                summary(ui, sim, b);
                section(ui, "PROBES");
                ui.horizontal(|ui| {
                    ui.label("Cell");
                    ui.add(DragValue::new(&mut state.n).range(0..=a.neurons.len() - 1));
                    ui.label("Link");
                    ui.add(DragValue::new(&mut state.s).range(0..=a.synapses.len() - 1));
                });
                ui.add_enabled_ui(sim.organisms()[id.0].alive(), |ui| {
                    section(ui, "STIMULUS");
                    ui.add(
                        Slider::new(&mut state.duration, 1..=2000)
                            .logarithmic(true)
                            .suffix(" steps"),
                    );
                    ui.add(Slider::new(&mut state.current, -10.0..=100.).text("I"));
                    if ui.button("Inject current").clicked() {
                        action = Some(Intervention::Neural(NeuralCommand::Current(
                            NeuronId(state.n),
                            Pulse {
                                value: state.current,
                                remaining: state.duration,
                            },
                        )));
                    }
                    ui.horizontal(|ui| {
                        ui.label("Channel");
                        ui.add(DragValue::new(&mut state.channel).range(0..=a.inputs.len() - 1));
                        ui.add(
                            DragValue::new(&mut state.signal)
                                .speed(0.01)
                                .range(0.0..=1.0),
                        );
                    });
                    if ui.button("Pulse input").clicked() {
                        action = Some(Intervention::Neural(NeuralCommand::Stimulus(
                            ChannelId(state.channel),
                            Pulse {
                                value: state.signal,
                                remaining: state.duration,
                            },
                        )));
                    }
                    ui.horizontal(|ui| {
                        for (name, id) in [("+1 Reward", REWARD), ("+1 Damage", DAMAGE)] {
                            if ui.button(name).clicked() {
                                action = Some(Intervention::Inject(id, 1.));
                            }
                        }
                    });
                    let mut enabled = b.learning;
                    if ui.checkbox(&mut enabled, "Enable plasticity").changed() {
                        action = Some(Intervention::Neural(NeuralCommand::Learning(enabled)));
                    }
                    if ui.button("Reset neural state").clicked() {
                        action = Some(Intervention::Neural(NeuralCommand::Reset));
                    }
                });
            });
        });
    Panel::right("probes")
        .exact_size(290.)
        .frame(frame)
        .show(root, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                details(ui, a, b, state, &mut action);
            });
        });
    CentralPanel::default()
        .frame(
            Frame::new()
                .fill(Color32::from_rgb(9, 17, 25))
                .inner_margin(12),
        )
        .show(root, |ui| {
            if state.tab == Tab::Graph {
                graph(ui, state, a, b);
            } else {
                plots(ui, state, a.dt);
            }
        });
    if let Some(cmd) = action {
        match lab.sim.apply(id, cmd) {
            Ok(()) => {
                if matches!(cmd, Intervention::Neural(NeuralCommand::Reset)) {
                    state.scope = None;
                }
                lab.event(format!("#{}  {cmd:?}", id.0));
            }
            Err(e) => lab.event(e),
        }
    }
}

fn summary(ui: &mut Ui, sim: &Simulation, b: &Brain) {
    let a = sim.circuit().architecture();
    let exc = a
        .synapses
        .iter()
        .filter(|s| s.polarity == Polarity::Excitatory)
        .count();
    let plastic = a
        .synapses
        .iter()
        .filter(|s| s.mode != Mode::Disabled)
        .count();
    row(
        ui,
        "Cells / links",
        format!("{} / {}", b.cells.len(), b.links.len()),
    );
    row(ui, "Exc / inh", format!("{exc} / {}", b.links.len() - exc));
    row(ui, "Plastic links", plastic);
    row(
        ui,
        "Learning",
        if !b.learning {
            "Off"
        } else if a.synapses.iter().any(|s| s.mode == Mode::Modulated) {
            "Modulated"
        } else {
            "Direct / fixed"
        },
    );
    row(ui, "Step", format!("{:.2} ms", a.dt * 1000.));
    row(
        ui,
        "Neural clock",
        format!("{} / {:.3}s", b.steps, b.steps as f64 * a.dt),
    );
    row(ui, "Spikes", b.spikes);
    row(
        ui,
        "Mean rate",
        format!(
            "{:.2} Hz",
            b.cells.iter().map(|n| n.hz).sum::<f64>() / b.cells.len() as f64
        ),
    );
    row(ui, "ATP / tick", format!("{:.6}", b.last_atp));
    row(ui, "Total ATP", format!("{:.5}", b.total_atp));
    row(ui, "Modulation", format!("{:+.4}", b.modulation));
    row(ui, "Suppressed", b.suppressed);
    ui.colored_label(
        if b.powered { AQUA } else { ALERT },
        if b.powered { "POWERED" } else { "INACTIVE" },
    );
    for (i, y) in b.outputs.iter().enumerate() {
        row(ui, &format!("Output {i}"), format!("{y:.4}"));
    }
}

fn details(
    ui: &mut Ui,
    a: &NeuralArchitecture,
    b: &Brain,
    v: &mut Inspector,
    action: &mut Option<Intervention>,
) {
    let n = &a.neurons[v.n];
    let c = &b.cells[v.n];
    section(ui, &format!("CELL {}   /   {:?}", v.n, n.role));
    for (name, x) in [
        ("Voltage", c.voltage),
        ("Threshold", c.threshold),
        ("Rest", n.rest),
        ("Reset", n.reset),
        ("Current", c.current),
        ("Firing rate (Hz)", c.hz),
        ("ATP / spike", n.spike_cost),
        ("ATP / s", n.maintenance),
    ] {
        row(ui, name, format!("{x:.5}"));
    }
    row(ui, "Refractory steps", c.refractory);
    row(ui, "Spike count", c.spikes);
    let mut off = c.disabled;
    if ui.checkbox(&mut off, "Disable neuron").changed() {
        *action = Some(Intervention::Neural(NeuralCommand::DisableCell(n.id, off)));
    }
    for (label, incoming) in [("Incoming", true), ("Outgoing", false)] {
        ui.horizontal_wrapped(|ui| {
            ui.label(label);
            for s in &a.synapses {
                if (if incoming { s.target } else { s.source }) == n.id {
                    ui.selectable_value(&mut v.s, s.id.0, s.id.0.to_string());
                }
            }
        });
    }
    let s = &a.synapses[v.s];
    let l = &b.links[v.s];
    section(
        ui,
        &format!("LINK {}   /   {} → {}", v.s, s.source.0, s.target.0),
    );
    row(ui, "Polarity", format!("{:?}", s.polarity));
    row(ui, "Mode", format!("{:?}", s.mode));
    row(
        ui,
        "Delay",
        format!("{:.1} ms", s.delay as f64 * a.dt * 1000.),
    );
    for (name, x) in [
        ("Initial weight", s.initial),
        ("Learned weight", l.weight),
        ("Pre", l.pre),
        ("Post", l.post),
        ("Eligibility", l.eligibility),
        ("Modulation", b.modulation * s.sensitivity),
        ("Last change", l.delta),
    ] {
        row(ui, name, format!("{x:.7}"));
    }
    let mut w = l.weight;
    if ui
        .add(Slider::new(&mut w, s.min..=s.max).text("Weight"))
        .changed()
    {
        *action = Some(Intervention::Neural(NeuralCommand::Weight(s.id, w)));
    }
    let mut off = l.disabled;
    if ui.checkbox(&mut off, "Disable link").changed() {
        *action = Some(Intervention::Neural(NeuralCommand::DisableLink(s.id, off)));
    }
}

fn graph(ui: &mut Ui, v: &mut Inspector, a: &NeuralArchitecture, b: &Brain) {
    ui.horizontal_wrapped(|ui| {
        for (name, role) in [
            ("All", None),
            ("Input", Some(Role::Input)),
            ("Internal", Some(Role::Internal)),
            ("Output", Some(Role::Output)),
        ] {
            ui.selectable_value(&mut v.role, role, name);
        }
        ui.checkbox(&mut v.active, "≥ 1 Hz");
        ui.checkbox(&mut v.neighbors, "Neighborhood");
        ui.add(
            DragValue::new(&mut v.minimum)
                .range(0.0..=32.)
                .speed(0.02)
                .prefix("Min w "),
        );
        if ui.button("Fit").clicked() {
            v.zoom = 1.;
            v.pan = Vec2::ZERO;
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(AQUA, "Excitatory");
        ui.colored_label(ALERT, "Inhibitory");
        ui.colored_label(FOOD, "Selected link");
        ui.colored_label(MUTED, "Click a node or edge  /  Drag  /  Scroll");
    });
    let (r, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    v.pan += r.drag_delta();
    if r.hovered() {
        v.zoom = (v.zoom * (ui.input(|i| i.smooth_scroll_delta().y) * 0.003).exp()).clamp(0.4, 8.);
    }
    if v.positions.len() != a.neurons.len() {
        v.positions.clear();
        for n in &a.neurons {
            let i = n.id.0;
            let pos = match n.role {
                Role::Input => vec2(
                    -0.95 + (i / 17) as f32 * 0.1,
                    -0.88 + (i % 17) as f32 * 0.11,
                ),
                Role::Output => vec2(0.92, 0.75 - 0.3 * (a.neurons.len() - 1 - i) as f32),
                Role::Internal => {
                    let t = i as f32 * 2.399963;
                    vec2(t.cos(), t.sin())
                        * (0.12
                            + 0.42
                                * ((i - a.inputs.len()) as f32
                                    / (a.neurons.len() - a.inputs.len()) as f32)
                                    .sqrt())
                }
            };
            v.positions.push(pos);
        }
    }
    let scale = r.rect.width().min(r.rect.height()) * 0.47 * v.zoom;
    let pos = |i: usize| r.rect.center() + v.pan + v.positions[i] * scale;
    let visible = |i: usize| {
        v.role.is_none_or(|role| a.neurons[i].role == role) && (!v.active || b.cells[i].hz >= 1.)
    };
    let click = r.interact_pointer_pos().filter(|_| r.clicked());
    let mut nearest = 5.;
    for (s, l) in a.synapses.iter().zip(&b.links) {
        let (i, j) = (s.source.0, s.target.0);
        let near = i == v.n || j == v.n;
        if l.weight < v.minimum
            || !visible(i)
            || !visible(j)
            || ((v.neighbors || a.neurons.len() > 256) && !near)
        {
            continue;
        }
        let (x, y) = (pos(i), pos(j));
        let selected = s.id.0 == v.s;
        let color = if l.disabled {
            MUTED
        } else if selected {
            FOOD
        } else if s.polarity == Polarity::Inhibitory {
            ALERT
        } else {
            AQUA
        };
        let stroke = Stroke::new(
            0.6 + 2.4 * (l.weight / s.max.max(0.001)) as f32,
            color.gamma_multiply(if selected {
                1.
            } else if near {
                0.85
            } else {
                0.26
            }),
        );
        if i == j {
            let center = x - vec2(0., 13.);
            p.circle_stroke(center, 10., stroke);
            p.arrow(center + vec2(10., -4.), vec2(0., 9.), stroke);
            if click.is_some_and(|q| (q.distance(center) - 10.).abs() < 4.) {
                v.s = s.id.0;
            }
            continue;
        }
        let d = y - x;
        let dir = d.normalized();
        let end = y - dir * 10.;
        p.line_segment([x, end], stroke);
        p.arrow(end - dir * 19., dir * 19., stroke);
        if let Some(q) = click {
            let distance = q.distance(x + d * ((q - x).dot(d) / d.length_sq()).clamp(0., 1.));
            if distance < nearest {
                nearest = distance;
                v.s = s.id.0;
            }
        }
    }
    for (i, c) in b.cells.iter().enumerate() {
        if !visible(i)
            || v.neighbors
                && i != v.n
                && !a.synapses.iter().any(|s| {
                    (s.source.0 == i && s.target.0 == v.n) || (s.source.0 == v.n && s.target.0 == i)
                })
        {
            continue;
        }
        let at = pos(i);
        let color = if c.disabled {
            MUTED
        } else if c.hz >= 1. {
            AQUA
        } else {
            Color32::from_rgb(74, 111, 149)
        };
        if c.hz >= 1. {
            p.circle_filled(
                at,
                11. + (c.hz as f32 / 5.).min(12.),
                color.gamma_multiply(0.16),
            );
        }
        p.circle_filled(at, 9., color);
        if i == v.n {
            p.circle_stroke(at, 12., Stroke::new(2., Color32::WHITE));
        }
        p.text(
            at,
            Align2::CENTER_CENTER,
            i,
            FontId::monospace(11.),
            Color32::BLACK,
        );
        if click.is_some_and(|q| q.distance(at) < 11.) {
            v.n = i;
        }
    }
}
fn plots(ui: &mut Ui, v: &mut Inspector, dt: f64) {
    let Some(scope) = &v.scope else { return };
    ui.horizontal_wrapped(|ui| {
        ui.label(format!(
            "Cell {}   /   Link {}   /   {:.1} ms per sample",
            v.n,
            v.s,
            dt * 1000.
        ));
        ui.add(Slider::new(&mut v.window, 100..=HISTORY).text("samples"));
    });
    if v.refresh.elapsed() >= Duration::from_millis(50) {
        v.refresh = Instant::now();
        v.plots.clear();
        v.plots.extend(
            scope
                .history
                .iter()
                .skip(scope.history.len().saturating_sub(v.window))
                .copied(),
        );
    }
    if v.plots.len() < 2 {
        ui.label("Press Step or Start to collect neural samples.");
        return;
    }
    let rows = &v.plots;
    ui.label(format!(
        "{:.3} – {:.3} s    /    oldest to newest",
        rows[0].step as f64 * dt,
        rows.last().unwrap().step as f64 * dt
    ));
    let height = (ui.available_height() / 11.).max(28.);
    for (i, label) in [
        "Voltage",
        "Current",
        "Spike",
        "Rate (Hz)",
        "Weight",
        "Eligibility",
        "Modulation",
        "ATP / step",
    ]
    .iter()
    .enumerate()
    {
        let (r, p) = ui.allocate_painter(vec2(ui.available_width(), height), Sense::hover());
        let bounds = r.rect;
        let area = Rect::from_min_max(bounds.min + vec2(112., 4.), bounds.max - vec2(4., 4.));
        let (lo, hi) = rows
            .iter()
            .map(|s| s.values[i])
            .fold((0f64, 0f64), |(lo, hi), x| (lo.min(x), hi.max(x)));
        let color = if i < 4 { AQUA } else { FOOD };
        p.text(
            bounds.left_center() - vec2(0., 7.),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.),
            MUTED,
        );
        p.text(
            bounds.left_center() + vec2(0., 8.),
            Align2::LEFT_CENTER,
            format!("{:.3e}", rows.last().unwrap().values[i]),
            FontId::monospace(11.),
            color,
        );
        p.rect_filled(area, 2, Color32::from_rgb(13, 30, 40));
        let point = |j: usize, x: f64| {
            pos2(
                area.left() + area.width() * j as f32 / (rows.len() - 1) as f32,
                area.bottom() - area.height() * ((x - lo) / (hi - lo).max(1e-15)) as f32,
            )
        };
        p.line_segment(
            [point(0, 0.), point(rows.len() - 1, 0.)],
            Stroke::new(1., Color32::from_gray(55)),
        );
        p.add(Shape::line(
            rows.iter()
                .enumerate()
                .map(|(j, s)| point(j, s.values[i]))
                .collect(),
            Stroke::new(1.3, color),
        ));
        if let Some(q) = r.hover_pos() {
            let k = (((q.x - area.left()) / area.width()).clamp(0., 1.) * (rows.len() - 1) as f32)
                .round() as usize;
            r.on_hover_text(format!(
                "{:.3} s    {:.7}",
                rows[k].step as f64 * dt,
                rows[k].values[i]
            ));
        }
    }
    let (r, p) = ui.allocate_painter(ui.available_size(), Sense::hover());
    p.text(
        r.rect.left_center(),
        Align2::LEFT_CENTER,
        format!("Raster\n{} – {}", scope.first, scope.first + 31),
        FontId::monospace(12.),
        MUTED,
    );
    let start = r.rect.left() + 112.;
    for (j, s) in rows.iter().enumerate() {
        let x = start + (r.rect.right() - start) * j as f32 / (rows.len() - 1) as f32;
        let mut bits = s.raster;
        while bits != 0 {
            let n = bits.trailing_zeros();
            bits &= bits - 1;
            let y = r.rect.top() + n as f32 * r.rect.height() / 32.;
            p.line_segment(
                [pos2(x, y), pos2(x, y + 3.)],
                Stroke::new(
                    1.,
                    if n as usize + scope.first == v.n {
                        FOOD
                    } else {
                        AQUA
                    },
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspect_and_trace_selected_brain() {
        let ctx = Context::default();
        let mut lab = Lab::new();
        lab.inspector.tab = Tab::Graph;
        lab.run_ticks(2);
        for tab in [Tab::Graph, Tab::Scope] {
            lab.inspector.tab = tab;
            lab.inspector.refresh = Instant::now() - Duration::from_secs(1);
            let mut out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440., 820.))),
                    ..Default::default()
                },
                |ui| panels(ui, Frame::new(), &mut lab, OrganismId(0)),
            );
            // No GPU backend consumes font atlas updates in this test.
            out.textures_delta.clear();
            assert!(!out.shapes.is_empty());
        }
        assert_eq!(
            lab.inspector.positions.len(),
            lab.sim.circuit().architecture().neurons.len()
        );
        assert_eq!(lab.inspector.plots.len(), 100);
        lab.inspector.n = 5;
        lab.run_ticks(1);
        assert_eq!(lab.inspector.scope.unwrap().history.len(), 50);
    }
}
