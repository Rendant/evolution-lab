use crate::environment::{Composition, Field, Rock, Source};
use crate::{Result, biochemistry::Registry, config::SimulationConfig, creature::Organism};
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganismId(pub usize);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoodId(pub u64);

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

impl Position {
    fn sample(rng: &mut ChaCha8Rng, cfg: &SimulationConfig) -> Self {
        Self {
            x: rng.random::<f64>() * cfg.width,
            y: rng.random::<f64>() * cfg.height,
        }
    }
    pub(crate) fn touches(self, other: Self, radius: f64) -> bool {
        (self.x - other.x).powi(2) + (self.y - other.y).powi(2) <= radius.powi(2)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Food {
    pub id: FoodId,
    pub remaining: f64,
    pub composition: crate::environment::Composition,
    pub position: Position,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct World {
    pub organisms: Vec<Organism>,
    pub food: Vec<Food>,
    pub rocks: Vec<Rock>,
    pub sources: Vec<Source>,
    pub field: Field,
    rng: ChaCha8Rng,
    next_id: u64,
    supply: f64,
}

impl World {
    pub fn new(
        cfg: &SimulationConfig,
        registry: &Registry,
        a: &crate::neural::NeuralArchitecture,
    ) -> Result<Self> {
        let mut rng = ChaCha8Rng::seed_from_u64(cfg.seed);
        let mut organisms = Vec::with_capacity(cfg.population);
        for id in 0..cfg.population {
            organisms.push(Organism::new(
                OrganismId(id),
                crate::neural::Brain::new(a, cfg.seed.wrapping_add(id as u64)),
                Position::sample(&mut rng, cfg),
                &cfg.organism,
                registry,
            )?);
        }
        if let Some(body) = &cfg.body {
            let r = body.hull.radius;
            for o in &mut organisms {
                o.position.x = r + o.position.x * (cfg.width - 2. * r) / cfg.width;
                o.position.y = r + o.position.y * (cfg.height - 2. * r) / cfg.height;
                o.motion.angle = rng.random::<f64>() * std::f64::consts::TAU;
                o.senses = crate::sensory::Senses::new(
                    body.sensors.len(),
                    cfg.seed.wrapping_add(o.id.0 as u64),
                );
            }
        }
        let field = Field::new(cfg.field, cfg.size())?;
        field.substeps(cfg.dt)?;
        let mut world = Self {
            rocks: vec![],
            sources: vec![],
            field,
            organisms,
            food: Vec::with_capacity(cfg.food_capacity),
            rng,
            next_id: 0,
            supply: 0.0,
        };
        for _ in 0..cfg.initial_food {
            world.spawn(cfg);
        }
        Ok(world)
    }
    fn spawn(&mut self, cfg: &SimulationConfig) {
        self.food.push(Food {
            id: FoodId(self.next_id),
            remaining: cfg.pellet_nutrients,
            composition: match self.next_id % 10 {
                0 => Composition::TOXIC,
                1 | 2 => Composition::LEAN,
                _ => Composition::RICH,
            },
            position: Position::sample(&mut self.rng, cfg),
        });
        self.next_id += 1;
    }
    pub fn regenerate(&mut self, cfg: &SimulationConfig) {
        self.supply += cfg.food_per_second * cfg.dt;
        let count = (self.supply.floor() as usize).min(cfg.food_capacity - self.food.len());
        self.supply = self.supply.fract();
        for _ in 0..count {
            self.spawn(cfg);
        }
    }
}

pub const FOOD_RADIUS: f64 = 0.45;
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Edit {
    AddFood(Position, f64, Composition),
    RemoveFood(FoodId),
    ChangeFood(FoodId, Composition),
    Obstacle(Position, f64, crate::environment::Color, f64),
    RemoveObstacle(u64),
    Source(Source),
    Inject(Position, usize, f64),
}
impl World {
    pub fn edit(&mut self, cfg: &SimulationConfig, edit: Edit) -> Result<()> {
        use crate::Error;
        let invalid = Error::Invalid("world edit");
        let inside = |p: Position| p.inside(cfg.size(), 0.);
        match edit {
            Edit::AddFood(position, remaining, composition)
                if inside(position)
                    && composition.valid()
                    && (1e-9..=1e6).contains(&remaining)
                    && self.food.len() < cfg.food_capacity =>
            {
                self.food.push(Food {
                    id: FoodId(self.next_id),
                    position,
                    remaining,
                    composition,
                });
                self.next_id += 1;
            }
            Edit::RemoveFood(id) => {
                let i = self.food.iter().position(|f| f.id == id).ok_or(invalid)?;
                self.food.remove(i);
            }
            Edit::ChangeFood(id, c) if c.valid() => {
                self.food
                    .iter_mut()
                    .find(|f| f.id == id)
                    .ok_or(invalid)?
                    .composition = c
            }
            Edit::Obstacle(at, radius, color, hazard)
                if (0.1..=100.).contains(&radius)
                    && at.inside(cfg.size(), radius)
                    && (0.0..=100.).contains(&hazard) =>
            {
                self.rocks.push(Rock {
                    id: self.next_id,
                    at,
                    radius,
                    color,
                    hazard,
                });
                self.next_id += 1;
            }
            Edit::RemoveObstacle(id) => {
                let i = self.rocks.iter().position(|r| r.id == id).ok_or(invalid)?;
                self.rocks.remove(i);
            }
            Edit::Source(s) if inside(s.at) && s.rates.iter().all(|v| (0.0..=1e4).contains(v)) => {
                self.sources.push(s)
            }
            Edit::Inject(p, k, dose) if inside(p) => self.field.deposit(p, k, dose)?,
            _ => return Err(invalid),
        }
        Ok(())
    }
    pub fn environment(&mut self, dt: f64) -> Result<()> {
        for s in &self.sources {
            for (k, rate) in s.rates.iter().enumerate() {
                self.field.deposit(s.at, k, rate * dt)?;
            }
        }
        for s in &self.rocks {
            if s.hazard > 0. {
                self.field.deposit(s.at, 1, s.hazard * dt)?;
            }
        }
        for f in &self.food {
            for (k, rate) in f.composition.odor.iter().enumerate() {
                if *rate > 0. {
                    self.field.deposit(f.position, k, rate * dt)?;
                }
            }
        }
        self.field.advance(dt)
    }
}
impl World {
    pub(crate) fn validate_objects(&self, cfg: &SimulationConfig) -> Result<()> {
        let size = cfg.size();
        let mut ids = std::collections::BTreeSet::new();
        if !(0.0..1.).contains(&self.supply)
            || self.next_id == u64::MAX
            || self.food.iter().any(|f| {
                !f.position.inside(size, 0.)
                    || f.id.0 >= self.next_id
                    || !ids.insert(f.id.0)
                    || !f.composition.valid()
                    || f.remaining <= 0.
                    || f.remaining > 1e6
            })
            || self.rocks.iter().any(|r| {
                !(0.1..=100.).contains(&r.radius)
                    || !r.at.inside(size, r.radius)
                    || r.id >= self.next_id
                    || !ids.insert(r.id)
                    || !(0.0..=100.).contains(&r.hazard)
            })
            || self
                .sources
                .iter()
                .any(|s| !s.at.inside(size, 0.) || s.rates.iter().any(|x| !(0.0..=1e4).contains(x)))
        {
            return Err(crate::Error::Invalid("world objects in checkpoint"));
        }
        Ok(())
    }
}
