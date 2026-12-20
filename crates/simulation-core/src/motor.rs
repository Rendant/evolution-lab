use crate::{Error, Result, biochemistry::*, creature::Organism};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Drive {
    pub output: usize,
    pub reverse: Option<usize>,
    pub max: f64,
    pub tau: f64,
    pub cost: f64,
    pub maintenance: f64,
}
impl Drive {
    fn new(output: usize, reverse: Option<usize>, max: f64) -> Self {
        Self {
            output,
            reverse,
            max,
            tau: 0.06,
            cost: 0.025,
            maintenance: 0.001,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Motors {
    /// Stable slot IDs: left, right, mouth, gland.
    pub drives: [Drive; 4],
    pub effort: f64,
    pub work: f64,
    pub opening: f64,
    pub capacity: f64,
    pub material: ChemicalId,
    pub plume: usize,
}
impl Default for Motors {
    fn default() -> Self {
        Self {
            drives: [
                Drive::new(0, Some(1), 6.),
                Drive::new(2, Some(3), 6.),
                Drive::new(4, None, 4.),
                Drive::new(5, None, 0.2),
            ],
            effort: 0.01,
            work: 0.003,
            opening: 0.1,
            capacity: 50.,
            material: WASTE,
            plume: 0,
        }
    }
}
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Action {
    pub neural: [f64; 4],
    pub requested: [f64; 4],
    pub actual: [f64; 4],
    pub atp: f64,
    pub limited: bool,
    pub ingested: f64,
    pub secreted: f64,
    pub stimulus: Option<([f64; 4], u64)>,
}
impl Motors {
    pub fn validate(&self, count: usize) -> Result<()> {
        if self.drives.iter().any(|d| {
            d.output >= count
                || d.reverse.is_some_and(|r| r >= count)
                || ![d.max, d.tau, d.cost, d.maintenance]
                    .into_iter()
                    .all(|x| (1e-9..=100.).contains(&x))
        }) || ![self.effort, self.work, self.capacity]
            .into_iter()
            .all(|x| (1e-9..=10000.).contains(&x))
            || !(0.0..=1.).contains(&self.opening)
            || !matches!(self.material, WASTE | crate::biochemistry::FLAVOR)
            || self.plume >= 2
        {
            return Err(Error::Invalid("actuator settings"));
        }
        Ok(())
    }
    pub fn activate(&self, o: &mut Organism, reg: &Registry, dt: f64) -> Result<()> {
        let m = &mut o.action;
        m.ingested = 0.;
        m.secreted = 0.;
        for (i, d) in self.drives.iter().enumerate() {
            m.neural[i] = o.brain.outputs[d.output] - d.reverse.map_or(0., |j| o.brain.outputs[j]);
        }
        let target = if let Some((values, left)) = m.stimulus {
            m.stimulus = if left > 1 {
                Some((values, left - 1))
            } else {
                None
            };
            values
        } else {
            m.neural
        };
        let mut base = 0.;
        let mut demand = 0.;
        for (i, d) in self.drives.iter().enumerate() {
            let x = if i >= 2 { target[i].max(0.) } else { target[i] };
            m.requested[i] = x + (m.actual[i] - x) * (-dt / d.tau).exp();
            base += d.maintenance * dt;
            demand += d.cost * m.requested[i].abs() * dt;
            if i < 2 {
                let force = d.max * m.requested[i];
                demand += (self.effort * force.abs()
                    + self.work
                        * (force * o.motion.v.dot(crate::world::Position::axis(o.motion.angle)))
                            .max(0.))
                    * dt;
            }
        }
        let budget = o.chemicals.get(ATP)?;
        let scale = if budget <= base {
            0.
        } else if budget < base + demand {
            (budget - base) / demand
        } else {
            1.
        };
        m.limited = scale < 1.;
        m.atp = (base + demand * scale).min(budget);
        o.chemicals.pay_atp(reg, m.atp)?;
        m.actual = m.requested.map(|x| x * scale);
        o.motion.force = [
            self.drives[0].max * m.actual[0],
            self.drives[1].max * m.actual[1],
        ];
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation::Simulation;
    #[test]
    fn budget_limits_thrust() {
        let sim = Simulation::new(Default::default()).unwrap();
        let mut o = sim.organisms()[0].clone();
        let m = Motors::default();
        o.brain.outputs = vec![1., 0., 1., 0., 1., 1.];
        let reg = sim.registry();
        m.activate(&mut o, reg, 0.05).unwrap();
        assert!(o.motion.force[0] > 0. && o.action.atp > 0.);
        let amount = o.chemicals.get(ATP).unwrap();
        assert!((amount + o.action.atp - 6.).abs() < 1e-12);
        o.chemicals.consume(ATP, amount).unwrap();
        m.activate(&mut o, reg, 0.05).unwrap();
        assert_eq!(o.action.actual, [0.; 4]);
        assert!(o.action.limited);
        assert_eq!(o.motion.force, [0.; 2]);
    }
}
