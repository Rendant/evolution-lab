use crate::neural::{Circuit, NeuralCommand, Scope};
use crate::{
    Error, Result,
    biochemistry::*,
    config::{SimulationConfig, parameter},
    creature::Organism,
    world::{Food, OrganismId, World},
};
use crate::{
    body::{Body, autonomous},
    environment::{Field, Rock, Source},
    physics::{Disc, Grid, Kind, integrate},
    sensory::{Scene, sample},
    world::{Edit, FOOD_RADIUS, Position},
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Intervention {
    Neural(NeuralCommand),
    Move(Position, f64),
    Drive([f64; 4], u64),
    Edit(Edit),
    Inject(ChemicalId, f64),
    Remove(ChemicalId, f64),
    SetRate(usize, f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub tick: u64,
    pub target: OrganismId,
    pub action: Intervention,
}

pub struct Simulation {
    config: SimulationConfig,
    registry: Registry,
    world: World,
    tick: u64,
    paused: bool,
    log: Vec<Record>,
    solver: Integrator,
    circuit: Circuit,
    grid: Grid,
    near: Vec<Disc>,
}

impl Simulation {
    pub fn new(mut config: SimulationConfig) -> Result<Self> {
        config.validate()?;
        let registry = Registry::standard();
        let a = if let Some(a) = config.neural.clone() {
            a
        } else {
            autonomous(config.seed, config.body.get_or_insert_with(Body::default))
        };
        if let Some(b) = &config.body {
            b.validate(&config, &a)?;
        }
        let circuit = Circuit::new(a, config.dt, &registry)?;
        let world = World::new(&config, &registry, circuit.architecture())?;
        Ok(Self {
            config,
            registry,
            world,
            tick: 0,
            paused: false,
            log: Vec::new(),
            solver: Integrator::default(),
            grid: Grid::default(),
            near: vec![],
            circuit,
        })
    }
    pub fn field(&self) -> &Field {
        &self.world.field
    }
    pub fn rocks(&self) -> &[Rock] {
        &self.world.rocks
    }
    pub fn sources(&self) -> &[Source] {
        &self.world.sources
    }
    pub fn edit(&mut self, edit: Edit) -> Result<()> {
        self.apply(OrganismId(0), Intervention::Edit(edit))
    }
    pub fn circuit(&self) -> &Circuit {
        &self.circuit
    }
    pub fn config(&self) -> &SimulationConfig {
        &self.config
    }
    pub fn registry(&self) -> &Registry {
        &self.registry
    }
    pub fn organisms(&self) -> &[Organism] {
        &self.world.organisms
    }
    pub fn food(&self) -> &[Food] {
        &self.world.food
    }
    pub fn log(&self) -> &[Record] {
        &self.log
    }
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn elapsed(&self) -> f64 {
        self.tick as f64 * self.config.dt
    }
    pub fn paused(&self) -> bool {
        self.paused
    }
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }
    pub fn survivors(&self) -> usize {
        self.organisms().iter().filter(|o| o.alive()).count()
    }

    pub fn reset(&mut self) -> Result<()> {
        self.world = World::new(&self.config, &self.registry, self.circuit.architecture())?;
        self.tick = 0;
        self.log.clear();
        Ok(())
    }

    pub fn apply(&mut self, target: OrganismId, action: Intervention) -> Result<()> {
        if let Intervention::Edit(edit) = action {
            self.world.edit(&self.config, edit)?;
            self.log.push(Record {
                tick: self.tick,
                target,
                action,
            });
            return Ok(());
        }
        let o = self
            .world
            .organisms
            .get_mut(target.0)
            .filter(|o| o.alive())
            .ok_or(Error::Invalid("living organism ID"))?;
        match action {
            Intervention::Move(p, a)
                if a.is_finite()
                    && p.inside(
                        self.config.size(),
                        self.config.body.as_ref().map_or(0., |b| b.hull.radius),
                    ) =>
            {
                o.position = p;
                o.motion = crate::physics::Motion {
                    angle: a.rem_euclid(std::f64::consts::TAU),
                    travel: o.motion.travel,
                    ..Default::default()
                };
            }
            Intervention::Drive(values, ticks)
                if self.config.body.is_some()
                    && ticks > 0
                    && values.iter().all(|x| (-1.0..=1.).contains(x)) =>
            {
                o.action.stimulus = Some((values, ticks))
            }
            Intervention::Neural(cmd) => o.brain.apply(
                self.circuit.architecture(),
                cmd,
                self.config.seed.wrapping_add(target.0 as u64),
            )?,
            Intervention::Inject(id, amount) => {
                parameter(amount, "injection")?;
                o.chemicals.add(&self.registry, id, amount)?;
            }
            Intervention::Remove(id, amount) => {
                let old = o.chemicals.get(id)?;
                o.chemicals.consume(id, amount)?;
                if id == NUTRIENT && old > 0. {
                    o.stats.meal *= 1. - amount / old;
                }
            }
            Intervention::SetRate(index, k) => {
                parameter(k, "rate")?;
                o.reactions
                    .get_mut(index)
                    .ok_or(Error::Invalid("reaction index"))?
                    .k = k;
            }
            _ => return Err(Error::Invalid("body command")),
        }
        self.log.push(Record {
            tick: self.tick,
            target,
            action,
        });
        Ok(())
    }

    /// Run automatic ticks unless paused.
    pub fn advance(&mut self, ticks: u64) -> Result<()> {
        if !self.paused {
            for _ in 0..ticks {
                self.step()?;
            }
        }
        Ok(())
    }

    /// Force exactly one tick, retaining the pause state.
    pub fn step(&mut self) -> Result<()> {
        self.step_observed(None)
    }
    pub fn step_observed(&mut self, mut scope: Option<&mut Scope>) -> Result<()> {
        let next = self.tick.checked_add(1).ok_or(Error::Numerical)?;
        let cfg = &self.config;
        if let Some(body) = &cfg.body {
            self.world.environment(cfg.dt)?;
            self.grid.bodies(
                cfg.size(),
                &body.hull,
                &self.world.organisms,
                &self.world.rocks,
            );
            for (i, f) in self.world.food.iter().enumerate() {
                self.grid.insert(Disc {
                    kind: Kind::Pellet(i),
                    at: f.position,
                    radius: FOOD_RADIUS,
                    color: f.composition.color,
                });
            }
        }
        for o in &mut self.world.organisms {
            if !o.alive() {
                continue;
            }
            let before = o.chemicals.get(NUTRIENT)?;
            o.metabolize(&self.registry, &mut self.solver, &cfg.organism, cfg.dt)?;
            if let Some(body) = &cfg.body {
                o.stats.basal_atp += o.last_maintenance * cfg.dt;
                body.feedback(o, &self.registry, before, cfg.dt)?;
                if o.alive() {
                    sample(
                        o,
                        body,
                        &Scene {
                            size: cfg.size(),
                            field: &self.world.field,
                            food: &self.world.food,
                            grid: &self.grid,
                            registry: &self.registry,
                        },
                        self.tick,
                        &mut self.near,
                    )?;
                    o.stats.sensory_atp += o.senses.cost;
                }
            }
            if o.alive() {
                self.circuit.run(
                    &mut o.brain,
                    &mut o.chemicals,
                    &self.registry,
                    scope.as_deref_mut().filter(|s| s.target == o.id),
                )?;
                if let Some(body) = &cfg.body {
                    body.motors.activate(o, &self.registry, cfg.dt)?;
                    o.stats.motor_atp += o.action.atp;
                }
            } else {
                o.action = Default::default();
                o.motion.force = [0.; 2];
                o.senses.cost = 0.;
                o.brain.powered = false;
                o.brain.last_atp = 0.;
            }
            o.age = next as f64 * cfg.dt;
        }
        if let Some(body) = &cfg.body {
            integrate(
                &mut self.world.organisms,
                &self.world.rocks,
                &body.hull,
                cfg.size(),
                cfg.dt,
                &mut self.grid,
            );
            for o in self.world.organisms.iter_mut().filter(|o| o.alive()) {
                body.interact(
                    o,
                    &mut self.world.food,
                    &mut self.world.field,
                    &self.registry,
                    cfg.dt,
                )?;
            }
            self.world.food.retain(|f| f.remaining > 0.);
        }
        self.world.regenerate(cfg);
        self.tick = next;
        Ok(())
    }
}

/// A checkpoint taken between complete world ticks. Diagnostic samples are not causal.
#[derive(Serialize, Deserialize)]
pub struct Checkpoint {
    pub version: u32,
    config: SimulationConfig,
    world: World,
    tick: u64,
    paused: bool,
    log: Vec<Record>,
}
impl Simulation {
    pub fn checkpoint(&self) -> Checkpoint {
        let mut config = self.config.clone();
        config.neural = Some(self.circuit.architecture().clone());
        Checkpoint {
            version: 3,
            config,
            world: self.world.clone(),
            tick: self.tick,
            paused: self.paused,
            log: self.log.clone(),
        }
    }
    pub fn restore(saved: Checkpoint) -> Result<Self> {
        if saved.version != 3 {
            return Err(Error::Invalid("snapshot version (expected 3)"));
        }
        let Checkpoint {
            version: _,
            config,
            world,
            tick,
            paused,
            log,
        } = saved;
        config.validate()?;
        let registry = Registry::standard();
        let a = config
            .neural
            .clone()
            .ok_or(Error::Invalid("missing architecture"))?;
        let circuit = Circuit::new(a, config.dt, &registry)?;
        world.field.check(config.field, config.size())?;
        world.field.substeps(config.dt)?;
        world.validate_objects(&config)?;
        if let Some(b) = &config.body {
            b.validate(&config, circuit.architecture())?;
        }
        if world.organisms.len() != config.population || world.food.len() > config.food_capacity {
            return Err(Error::Invalid("checkpoint population"));
        }
        for (i, o) in world.organisms.iter().enumerate() {
            o.chemicals.validate(&registry)?;
            let b = &o.brain;
            let a = circuit.architecture();
            if o.senses.readings.len() != config.body.as_ref().map_or(0, |b| b.sensors.len())
                || !o.position.inside(
                    config.size(),
                    config.body.as_ref().map_or(0., |b| b.hull.radius),
                )
                || !o.motion.angle.is_finite()
                || !o.motion.omega.is_finite()
                || o.motion.v.length() > 1e6
                || o.action
                    .stimulus
                    .is_some_and(|(v, t)| t == 0 || v.iter().any(|x| x.abs() > 1.))
                || !o.motion.v.length().is_finite()
                || o.mass != config.organism.mass
                || i != o.id.0
                || !(0.0..=1.).contains(&o.integrity)
                || b.cells.len() != a.neurons.len()
                || b.pulses.len() != b.cells.len()
                || b.links.len() != a.synapses.len()
                || b.channels.len() != a.inputs.len()
                || b.outputs.len() != a.outputs.len()
                || b.links
                    .iter()
                    .zip(&a.synapses)
                    .any(|(l, s)| !(s.min..=s.max).contains(&l.weight))
                || b.cells
                    .iter()
                    .any(|c| !c.voltage.is_finite() || !c.threshold.is_finite())
                || (o.alive() && Some(b.steps) != tick.checked_mul(circuit.substeps() as u64))
            {
                return Err(Error::Invalid("checkpoint organism"));
            }
        }
        Ok(Self {
            config,
            registry,
            circuit,
            world,
            tick,
            paused,
            log,
            solver: Integrator::default(),
            grid: Grid::default(),
            near: vec![],
        })
    }
}
