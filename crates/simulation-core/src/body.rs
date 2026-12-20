use crate::{
    Error, Result,
    config::SimulationConfig,
    motor::Motors,
    neural::NeuralArchitecture,
    physics::Hull,
    sensory::{Sensor, suite},
};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Body {
    pub hull: Hull,
    pub motors: Motors,
    pub sensors: Vec<Sensor>,
    pub reward_rate: f64,
    pub toxicity: f64,
}
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct Stats {
    pub basal_atp: f64,
    pub meal: f64,
    pub reward_total: f64,
    pub harm_total: f64,
    pub contacts: u64,
    pub bites: u64,
    pub eaten: f64,
    pub sensory_atp: f64,
    pub motor_atp: f64,
    pub reward: f64,
    pub harm: f64,
    pub touching: bool,
}
impl Default for Body {
    fn default() -> Self {
        let hull = Hull::default();
        Self {
            sensors: suite(9, 2.4, &hull),
            hull,
            motors: Motors::default(),
            reward_rate: 2.,
            toxicity: 0.22,
        }
    }
}
impl Body {
    pub fn validate(&self, c: &SimulationConfig, a: &NeuralArchitecture) -> Result<()> {
        let h = &self.hull;
        if !(0.1..=10.).contains(&h.radius)
            || c.width.min(c.height) < 2. * h.radius
            || !(0.1..=1e4).contains(&c.organism.mass)
            || ![
                h.linear_drag,
                h.angular_drag,
                h.separation,
                h.reach,
                h.injury_speed,
            ]
            .into_iter()
            .all(|x| (0.01..=100.).contains(&x))
            || h.mouth.length() > 10.
            || ![self.reward_rate, self.toxicity]
                .into_iter()
                .all(|x| (0.0..=100.).contains(&x))
        {
            return Err(Error::Invalid("body parameters"));
        }
        if a.outputs
            .iter()
            .any(|out| out.emitter.is_some_and(|e| e.chemical == REWARD))
        {
            return Err(Error::Invalid("direct neural reward in embodied network"));
        }
        self.motors.validate(a.outputs.len())?;
        let mut used = vec![false; a.inputs.len()];
        for (i, s) in self.sensors.iter().enumerate() {
            if s.id != i || !s.valid() || s.input.0.saturating_add(s.width()) > a.inputs.len() {
                return Err(Error::Invalid("sensor parameters"));
            }
            for j in s.input.0..s.input.0 + s.width() {
                if a.inputs[j].receptor.is_some() || std::mem::replace(&mut used[j], true) {
                    return Err(Error::Invalid("sensor binding"));
                }
            }
        }
        Ok(())
    }
}

use crate::{
    biochemistry::*,
    creature::Organism,
    environment::Field,
    world::{FOOD_RADIUS, Food},
};
impl Body {
    pub fn feedback(&self, o: &mut Organism, reg: &Registry, before: f64, dt: f64) -> Result<()> {
        let st = &mut o.stats;
        let fraction = if before > 0. {
            (st.meal / before).min(1.)
        } else {
            0.
        };
        let digested = (before - o.chemicals.get(NUTRIENT)?).max(0.) * fraction;
        st.meal = (st.meal - digested).max(0.).min(o.chemicals.get(NUTRIENT)?);
        let signal = digested / (dt + digested);
        st.reward = self.reward_rate * dt * signal;
        st.reward_total += st.reward;
        Emitter {
            chemical: REWARD,
            max_rate: self.reward_rate,
        }
        .emit(reg, &mut o.chemicals, signal, dt)?;
        let toxin = Receptor {
            chemical: TOXIN,
            half_saturation: 1.,
        }
        .read(&o.chemicals)?;
        st.harm = (dt * toxin * self.toxicity
            + o.motion.exposure
            + 0.01 * (o.motion.impact - self.hull.injury_speed).max(0.))
        .min(o.integrity);
        st.harm_total += st.harm;
        o.integrity -= st.harm;
        o.chemicals.add(reg, DAMAGE, st.harm * 10.)?;
        Ok(())
    }
    pub fn interact(
        &self,
        o: &mut Organism,
        food: &mut [Food],
        field: &mut Field,
        reg: &Registry,
        dt: f64,
    ) -> Result<()> {
        let mouth = o.position + self.hull.mouth.rotate(o.motion.angle);
        let m = &self.motors;
        let st = &mut o.stats;
        st.touching = false;
        let mut budget = m.drives[2].max * dt * o.action.actual[2];
        for f in food {
            if f.remaining <= 0. || !mouth.touches(f.position, self.hull.reach + FOOD_RADIUS) {
                continue;
            }
            st.touching = true;
            if o.action.actual[2] < m.opening || budget <= 0. {
                continue;
            }
            let space = (m.capacity - o.chemicals.get(NUTRIENT)?).max(0.);
            let portion = budget.min(f.remaining).min(space);
            if portion <= 0. {
                break;
            }
            for (id, c) in [NUTRIENT, FLAVOR, BITTER, TOXIN]
                .into_iter()
                .zip(f.composition.compounds)
            {
                o.chemicals.add(reg, id, c * portion)?;
            }
            f.remaining -= portion;
            budget -= portion;
            st.meal += portion * f.composition.compounds[0];
            st.eaten += portion;
            o.action.ingested += portion;
        }
        st.contacts += u64::from(st.touching);
        st.bites += u64::from(o.action.ingested > 0.);
        let dose = (m.drives[3].max * o.action.actual[3] * dt).min(o.chemicals.get(m.material)?);
        if dose > 0. {
            o.chemicals.consume(m.material, dose)?;
            field.deposit(o.position, m.plume, dose)?;
            o.action.secreted = dose;
        }
        Ok(())
    }
}

/// Preserve the six original inputs and bind independent local observations.
pub fn autonomous(seed: u64, body: &Body) -> NeuralArchitecture {
    use crate::neural::*;
    let count = body
        .sensors
        .iter()
        .map(|s| s.input.0.saturating_add(s.width()))
        .max()
        .unwrap_or(6)
        .clamp(6, 512);
    let size = (count + 32).max(96);
    let mut a = examples::sparse(seed, size);
    for i in 6..count {
        a.neurons[i].role = Role::Input;
        a.inputs.push(Input {
            target: NeuronId(i),
            receptor: None,
            encoding: Encoding::Current,
            baseline: 0.,
            gain: 2.4,
        });
    }
    a.outputs.clear();
    for i in size - 6..size {
        a.neurons[i].role = Role::Output;
        a.outputs.push(Output {
            source: NeuronId(i),
            tau: 0.06,
            increment: 0.35,
            emitter: None,
        });
    }
    for s in &mut a.synapses {
        s.initial *= 0.65;
        s.max = 3.;
    }
    a
}
