use crate::{Result, biochemistry::Registry, config::SimulationConfig, creature::Organism};
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganismId(pub usize);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoodId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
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
    pub position: Position,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct World {
    pub organisms: Vec<Organism>,
    pub food: Vec<Food>,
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
        let mut world = Self {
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
