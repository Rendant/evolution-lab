use crate::{Error, Result, nonnegative, positive};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationConfig {
    pub seed: u64,
    #[serde(default)]
    pub body: Option<crate::body::Body>,
    #[serde(default)]
    pub field: crate::environment::FieldConfig,
    #[serde(default)]
    pub neural: Option<crate::neural::NeuralArchitecture>,
    pub dt: f64,
    pub width: f64,
    pub height: f64,
    pub population: usize,
    pub initial_food: usize,
    pub food_capacity: usize,
    /// Whole food pellets accrue from a fractional supply per second.
    pub food_per_second: f64,
    pub pellet_nutrients: f64,
    pub organism: OrganismConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrganismConfig {
    pub mass: f64,
    pub nutrients: f64,
    pub glucose: f64,
    pub atp: f64,
    pub adp: f64,
    pub oxygen_target: f64,
    pub oxygen_per_second: f64,
    pub digestion: f64,
    pub respiration: f64,
    /// ATP units per simulation second per organism.
    pub basal_demand: f64,
    /// Integrity lost per unit of unpaid ATP.
    pub damage_per_atp: f64,
}

impl Default for OrganismConfig {
    fn default() -> Self {
        Self {
            mass: 1.0,
            nutrients: 20.0,
            glucose: 5.0,
            atp: 6.0,
            adp: 4.0,
            oxygen_target: 6.0,
            oxygen_per_second: 1.0,
            digestion: 0.15,
            respiration: 0.04,
            basal_demand: 0.45,
            damage_per_atp: 0.05,
        }
    }
}

impl Default for SimulationConfig {
    fn default() -> Self {
        Self {
            seed: 42,
            body: None,
            field: Default::default(),
            neural: None,
            dt: 0.05,
            width: 100.0,
            height: 75.0,
            population: 36,
            initial_food: 120,
            food_capacity: 160,
            food_per_second: 1.5,
            pellet_nutrients: 12.0,
            organism: OrganismConfig::default(),
        }
    }
}

pub(crate) fn parameter(value: f64, name: &'static str) -> Result<()> {
    nonnegative(value, name)?;
    if value > 1e6 {
        return Err(Error::Invalid(name));
    }
    Ok(())
}

impl SimulationConfig {
    pub fn size(&self) -> crate::world::Position {
        crate::world::Position::new(self.width, self.height)
    }
    pub fn validate(&self) -> Result<()> {
        if !(1e-6..=1.0).contains(&self.dt) {
            return Err(Error::Invalid("dt (expected 0.000001 to 1 s)"));
        }
        if self.initial_food > self.food_capacity
            || self.population > 100_000
            || self.food_capacity > 100_000
        {
            return Err(Error::Invalid("population or food count"));
        }
        let o = &self.organism;
        for (value, name) in [
            (self.width, "width"),
            (self.height, "height"),
            (o.mass, "mass"),
            (self.pellet_nutrients, "pellet nutrients"),
        ] {
            positive(value, name)?;
            parameter(value, name)?;
        }
        for (value, name) in [
            (self.food_per_second, "regeneration"),
            (o.nutrients, "nutrients"),
            (o.glucose, "glucose"),
            (o.atp, "ATP"),
            (o.adp, "ADP"),
            (o.oxygen_target, "oxygen target"),
            (o.oxygen_per_second, "oxygen uptake"),
            (o.digestion, "digestion"),
            (o.respiration, "respiration"),
            (o.basal_demand, "demand"),
            (o.damage_per_atp, "damage"),
        ] {
            parameter(value, name)?;
        }
        Ok(())
    }
}
