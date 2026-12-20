mod reaction;
pub use reaction::{Integrator, Reaction, Term};

use crate::{Error, Result, nonnegative, positive};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChemicalId(pub usize);

pub const NUTRIENT: ChemicalId = ChemicalId(0);
pub const GLUCOSE: ChemicalId = ChemicalId(1);
pub const OXYGEN: ChemicalId = ChemicalId(2);
pub const ATP: ChemicalId = ChemicalId(3);
pub const ADP: ChemicalId = ChemicalId(4);
pub const WASTE: ChemicalId = ChemicalId(5);
pub const DAMAGE: ChemicalId = ChemicalId(6);
pub const HUNGER: ChemicalId = ChemicalId(7);
pub const STRESS: ChemicalId = ChemicalId(8);
pub const TOXIN: ChemicalId = ChemicalId(10);
pub const FLAVOR: ChemicalId = ChemicalId(11);
pub const BITTER: ChemicalId = ChemicalId(12);
pub const REWARD: ChemicalId = ChemicalId(9);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chemical {
    pub name: String,
    pub description: String,
    /// Removal rate in inverse simulation seconds.
    pub decay: f64,
    pub maximum: Option<f64>,
}

#[derive(Default)]
pub struct Registry(Vec<Chemical>);

impl Registry {
    pub fn standard() -> Self {
        let mut registry = Self::default();
        for (name, description, decay) in [
            ("Nutrient", "Undigested food", 0.0),
            ("Glucose", "Fuel for respiration", 0.0),
            ("Oxygen", "Environmental oxidant", 0.0),
            ("ATP", "Available maintenance energy", 0.0),
            ("ADP", "Discharged energy carrier", 0.0),
            ("Waste", "Respiration byproduct", 0.08),
            ("Damage", "Unmet maintenance signal", 0.2),
            ("Hunger", "Low nutrient signal", 0.4),
            ("Stress", "Tissue damage signal", 0.3),
            ("Reward", "Metabolic reinforcement", 0.5),
            ("Toxin", "Tissue exposure", 0.4),
            ("Flavor", "Soluble compound A", 0.7),
            ("Bitter", "Soluble compound B", 0.7),
        ] {
            registry
                .register(Chemical {
                    name: name.into(),
                    description: description.into(),
                    decay,
                    maximum: None,
                })
                .expect("valid standard chemical");
        }
        registry
    }

    pub fn register(&mut self, chemical: Chemical) -> Result<ChemicalId> {
        nonnegative(chemical.decay, "decay")?;
        if let Some(max) = chemical.maximum {
            positive(max, "concentration limit")?;
        }
        if chemical.name.trim().is_empty() || self.0.iter().any(|c| c.name == chemical.name) {
            return Err(Error::Invalid("chemical name"));
        }
        let id = ChemicalId(self.0.len());
        self.0.push(chemical);
        Ok(id)
    }

    pub fn entries(&self) -> &[Chemical] {
        &self.0
    }

    fn check(&self, id: ChemicalId, value: f64) -> Result<()> {
        let chemical = self.0.get(id.0).ok_or(Error::Invalid("chemical ID"))?;
        if !value.is_finite() || value < 0.0 {
            return Err(Error::Numerical);
        }
        if chemical.maximum.is_some_and(|max| value > max) {
            return Err(Error::Invalid("concentration above maximum"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<f64>")]
pub struct ChemicalState(Vec<f64>);

impl TryFrom<Vec<f64>> for ChemicalState {
    type Error = Error;
    fn try_from(values: Vec<f64>) -> Result<Self> {
        for &value in &values {
            nonnegative(value, "concentration")?;
        }
        Ok(Self(values))
    }
}

impl ChemicalState {
    pub fn new(registry: &Registry) -> Self {
        Self(vec![0.0; registry.0.len()])
    }
    pub fn validate(&self, registry: &Registry) -> Result<()> {
        if self.0.len() != registry.0.len() {
            return Err(Error::Invalid("state length"));
        }
        for (i, &c) in self.0.iter().enumerate() {
            registry.check(ChemicalId(i), c)?;
        }
        Ok(())
    }
    pub fn get(&self, id: ChemicalId) -> Result<f64> {
        self.0
            .get(id.0)
            .copied()
            .ok_or(Error::Invalid("chemical ID"))
    }
    pub fn values(&self) -> &[f64] {
        &self.0
    }
    pub fn add(&mut self, registry: &Registry, id: ChemicalId, amount: f64) -> Result<()> {
        nonnegative(amount, "amount")?;
        let next = self.get(id)? + amount;
        registry.check(id, next)?;
        self.0[id.0] = next;
        Ok(())
    }
    pub fn consume(&mut self, id: ChemicalId, amount: f64) -> Result<()> {
        nonnegative(amount, "amount")?;
        if self.get(id)? < amount {
            return Err(Error::Insufficient);
        }
        self.0[id.0] -= amount;
        Ok(())
    }
    pub fn decay(&mut self, registry: &Registry, dt: f64) -> Result<()> {
        positive(dt, "dt")?;
        self.validate(registry)?;
        for (value, chemical) in self.0.iter_mut().zip(&registry.0) {
            if chemical.decay > 0.0 {
                *value *= (-chemical.decay * dt).exp();
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Receptor {
    pub chemical: ChemicalId,
    pub half_saturation: f64,
}

impl Receptor {
    pub fn read(self, state: &ChemicalState) -> Result<f64> {
        positive(self.half_saturation, "half saturation")?;
        self.response(state.get(self.chemical)?)
    }
    pub fn response(self, c: f64) -> Result<f64> {
        positive(self.half_saturation, "half saturation")?;
        nonnegative(c, "receptor concentration")?;
        // Ratio form avoids overflow of K + C.
        if c == 0.0 {
            Ok(0.0)
        } else {
            Ok(1.0 / (1.0 + self.half_saturation / c))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Emitter {
    pub chemical: ChemicalId,
    pub max_rate: f64,
}

impl Emitter {
    pub fn emit(
        &self,
        registry: &Registry,
        state: &mut ChemicalState,
        signal: f64,
        dt: f64,
    ) -> Result<()> {
        positive(dt, "dt")?;
        nonnegative(self.max_rate, "emission rate")?;
        if !(0.0..=1.0).contains(&signal) {
            return Err(Error::Invalid("signal"));
        }
        state.add(registry, self.chemical, signal * self.max_rate * dt)
    }
}

#[cfg(test)]
mod tests;
