use crate::neural::{Circuit, NeuralCommand, Scope, examples};
use crate::{
    Error, Result,
    biochemistry::*,
    config::{SimulationConfig, parameter},
    creature::Organism,
    world::{Food, OrganismId, World},
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Intervention {
    Neural(NeuralCommand),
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
}

impl Simulation {
    pub fn new(config: SimulationConfig) -> Result<Self> {
        config.validate()?;
        let registry = Registry::standard();
        let a = config
            .neural
            .clone()
            .unwrap_or_else(|| examples::sparse(config.seed, 64));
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
            circuit,
        })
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
        let o = self
            .world
            .organisms
            .get_mut(target.0)
            .filter(|o| o.alive())
            .ok_or(Error::Invalid("living organism ID"))?;
        match action {
            Intervention::Neural(cmd) => o.brain.apply(
                self.circuit.architecture(),
                cmd,
                self.config.seed.wrapping_add(target.0 as u64),
            )?,
            Intervention::Inject(id, amount) => {
                parameter(amount, "injection")?;
                o.chemicals.add(&self.registry, id, amount)?;
            }
            Intervention::Remove(id, amount) => o.chemicals.consume(id, amount)?,
            Intervention::SetRate(index, k) => {
                parameter(k, "rate")?;
                o.reactions
                    .get_mut(index)
                    .ok_or(Error::Invalid("reaction index"))?
                    .k = k;
            }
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
        for o in &mut self.world.organisms {
            if !o.alive() {
                continue;
            }
            if let Some(index) = self
                .world
                .food
                .iter()
                .position(|food| o.position.touches(food.position, cfg.contact_radius))
            {
                o.chemicals
                    .add(&self.registry, NUTRIENT, cfg.pellet_nutrients)?;
                self.world.food.swap_remove(index);
            }
            o.metabolize(&self.registry, &mut self.solver, &cfg.organism, cfg.dt)?;
            if o.alive() {
                self.circuit.run(
                    &mut o.brain,
                    &mut o.chemicals,
                    &self.registry,
                    scope.as_deref_mut().filter(|s| s.target == o.id),
                )?;
            } else {
                o.brain.powered = false;
                o.brain.last_atp = 0.;
            }
            o.age = next as f64 * cfg.dt;
        }
        self.world.regenerate(cfg);
        self.tick = next;
        Ok(())
    }
}

/// A checkpoint taken between complete world ticks. Diagnostic samples are not causal.
#[derive(Serialize, Deserialize)]
pub struct Checkpoint {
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
            config,
            world: self.world.clone(),
            tick: self.tick,
            paused: self.paused,
            log: self.log.clone(),
        }
    }
    pub fn restore(saved: Checkpoint) -> Result<Self> {
        let Checkpoint {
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
        if world.organisms.len() != config.population || world.food.len() > config.food_capacity {
            return Err(Error::Invalid("checkpoint population"));
        }
        for (i, o) in world.organisms.iter().enumerate() {
            o.chemicals.validate(&registry)?;
            let b = &o.brain;
            let a = circuit.architecture();
            if i != o.id.0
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
        })
    }
}
