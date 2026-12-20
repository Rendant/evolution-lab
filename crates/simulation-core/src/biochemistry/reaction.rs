use super::{ChemicalId, ChemicalState, Registry};
use crate::{Error, Result, nonnegative, positive};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Term(pub ChemicalId, pub u8);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Reaction {
    pub reactants: Vec<Term>,
    pub products: Vec<Term>,
    pub k: f64,
}

impl Reaction {
    /// Instantaneous mass-action flux in concentration units per second.
    pub fn rate(&self, state: &ChemicalState) -> Result<f64> {
        nonnegative(self.k, "rate coefficient")?;
        if self.reactants.is_empty() {
            return Err(Error::Invalid("empty reactants"));
        }
        let mut rate = self.k;
        for &Term(id, n) in &self.reactants {
            if n == 0 {
                return Err(Error::Invalid("stoichiometry"));
            }
            rate *= state.get(id)?.powi(i32::from(n));
        }
        if !rate.is_finite() {
            return Err(Error::Numerical);
        }
        Ok(rate)
    }
}

/// Scratch storage is shared across sequential organism updates.
#[derive(Default)]
pub struct Integrator {
    extents: Vec<f64>,
    demand: Vec<f64>,
    spent: Vec<f64>,
    produced: Vec<f64>,
}

impl Integrator {
    pub fn integrate(
        &mut self,
        registry: &Registry,
        state: &mut ChemicalState,
        reactions: &[Reaction],
        dt: f64,
    ) -> Result<()> {
        positive(dt, "dt")?;
        state.validate(registry)?;
        let size = state.0.len();
        for buf in [&mut self.demand, &mut self.spent, &mut self.produced] {
            buf.resize(size, 0.0);
            buf.fill(0.0);
        }
        self.extents.clear();
        for reaction in reactions {
            let extent = reaction.rate(state)? * dt;
            self.extents.push(extent);
            for &Term(id, n) in &reaction.reactants {
                let demand = &mut self.demand[id.0];
                *demand += f64::from(n) * extent;
                if !demand.is_finite() {
                    return Err(Error::Numerical);
                }
            }
        }
        // A single limiting factor scales both sides of each reaction.
        for (reaction, &extent) in reactions.iter().zip(&self.extents) {
            let mut scale = 1.0_f64;
            for &Term(id, _) in &reaction.reactants {
                if self.demand[id.0] > state.0[id.0] {
                    scale = scale.min(state.0[id.0] / self.demand[id.0]);
                }
            }
            let actual = extent * scale;
            for &Term(id, n) in &reaction.reactants {
                self.spent[id.0] += f64::from(n) * actual;
            }
            for &Term(id, n) in &reaction.products {
                if n == 0 {
                    return Err(Error::Invalid("stoichiometry"));
                }
                let product = self
                    .produced
                    .get_mut(id.0)
                    .ok_or(Error::Invalid("product ID"))?;
                *product += f64::from(n) * actual;
            }
        }

        // Check every candidate before committing. Only forgive roundoff at depletion.
        for (i, &old) in state.0.iter().enumerate() {
            let remaining = old - self.spent[i];
            if remaining < -16.0 * f64::EPSILON * old {
                return Err(Error::Numerical);
            }
            self.produced[i] += remaining.max(0.0);
            registry.check(ChemicalId(i), self.produced[i])?;
        }
        state.0.copy_from_slice(&self.produced);
        Ok(())
    }
}
