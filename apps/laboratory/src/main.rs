mod brain;
mod instrument;
mod rendering;
mod ui;

use bevy::prelude::*;
use bevy_egui::{EguiPlugin, EguiPrimaryContextPass};
use simulation_core::{config::SimulationConfig, simulation::Simulation, world::OrganismId};
use std::{collections::VecDeque, time::Duration};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Evolution Lab".into(),
                resolution: (1440, 900).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .insert_resource(Lab::new())
        .add_systems(Startup, setup)
        .add_systems(Update, advance)
        .add_systems(EguiPrimaryContextPass, ui::draw)
        .run();
}

fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);
}

#[derive(Resource)]
struct Lab {
    sim: Simulation,
    view: rendering::View,
    tools: instrument::Tools,
    inspector: brain::Inspector,
    selected: Option<OrganismId>,
    preset: Option<simulation_core::controllers::Preset>,
    speed: f64,
    pending: Duration,
    next_seed: String,
    chemical: usize,
    dose: f64,
    events: VecDeque<String>,
}

impl Lab {
    fn new() -> Self {
        let mut sim =
            Simulation::new(SimulationConfig::default()).expect("valid default configuration");
        sim.set_paused(true);
        Self {
            next_seed: sim.config().seed.to_string(),
            sim,
            view: default(),
            tools: default(),
            inspector: default(),
            selected: Some(OrganismId(0)),
            preset: None,
            speed: 1.0,
            pending: Duration::ZERO,
            chemical: 0,
            dose: 5.0,
            events: VecDeque::from(["000000   World initialized. Ready to run.".into()]),
        }
    }

    fn restart(&mut self, seed: u64) {
        let config = SimulationConfig {
            seed,
            neural: self.preset.map(|p| {
                simulation_core::controllers::reference(self.sim.config().body.as_ref().unwrap(), p)
            }),
            ..self.sim.config().clone()
        };
        self.sim = Simulation::new(config).expect("only the seed changed");
        self.sim.set_paused(true);
        self.pending = Duration::ZERO;
        self.inspector = default();
        self.tools = default();
        self.next_seed = seed.to_string();
        self.events.clear();
        self.event(format!("World reset with seed {seed}"));
    }

    fn update_clock(&mut self, delta: Duration) {
        if self.sim.paused() {
            return;
        }
        let dt = Duration::from_secs_f64(self.sim.config().dt);
        self.pending += delta.mul_f64(self.speed);
        // Keep the backlog across frames without changing simulation dt.
        let count = (self.pending.as_nanos() / dt.as_nanos()).min(256) as u32;
        self.pending -= dt * count;
        if count > 0 {
            self.run_ticks(u64::from(count));
        }
    }
    fn event(&mut self, message: impl std::fmt::Display) {
        tracing::info!(tick = self.sim.tick(), "{message}");
        self.events
            .push_front(format!("{:06}   {message}", self.sim.tick()));
        self.events.truncate(100);
    }
    fn run_ticks(&mut self, count: u64) {
        let before = self.sim.survivors();
        self.inspector.observe(self.selected);
        for _ in 0..count {
            if let Err(e) = self.sim.step_observed(self.inspector.scope.as_mut()) {
                self.sim.set_paused(true);
                self.event(e);
                return;
            }
            self.tools.record(&self.sim, self.selected);
        }
        let deaths = before - self.sim.survivors();
        if deaths > 0 {
            self.event(format!("Tissue failure in {deaths} organism(s)"));
        }
    }
}

fn advance(time: Res<Time<Real>>, mut lab: ResMut<Lab>) {
    lab.update_clock(time.delta());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn different_frame_schedules_match_headless() {
        let mut lab = Lab::new();
        lab.update_clock(Duration::from_secs(1));
        assert_eq!(lab.sim.tick(), 0);
        let mut reference = Simulation::new(lab.sim.config().clone()).unwrap();
        reference.advance(400).unwrap();
        for (frames, ms) in [(1000, 10), (10, 1000), (1, 10000)] {
            lab.restart(reference.config().seed);
            lab.sim.set_paused(false);
            lab.speed = 2.0;
            for _ in 0..frames {
                lab.update_clock(Duration::from_millis(ms));
            }
            lab.update_clock(Duration::ZERO);
            assert_eq!(lab.sim.tick(), 400);
            assert_eq!(lab.sim.organisms(), reference.organisms());
            assert_eq!(lab.sim.food(), reference.food());
        }
    }
}
