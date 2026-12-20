use crate::{Error, Result, biochemistry::*};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeuronId(pub usize);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynapseId(pub usize);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelId(pub usize);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Input,
    Internal,
    Output,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Polarity {
    Excitatory,
    Inhibitory,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Disabled,
    Direct,
    Modulated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Neuron {
    pub id: NeuronId,
    pub role: Role,
    pub tau: f64,
    pub rest: f64,
    pub reset: f64,
    pub threshold: f64,
    pub resistance: f64,
    pub refractory: f64,
    pub bias: f64,
    pub maintenance: f64,
    pub spike_cost: f64,
    pub homeostasis: Option<Homeostasis>,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Homeostasis {
    pub target_hz: f64,
    pub tau: f64,
    pub span: f64,
}
impl Neuron {
    pub fn new(i: usize, role: Role) -> Self {
        Self {
            id: NeuronId(i),
            role,
            tau: 0.02,
            rest: 0.,
            reset: 0.,
            threshold: 1.,
            resistance: 1.,
            refractory: 0.002,
            bias: 0.,
            maintenance: 0.0002,
            spike_cost: 0.00001,
            homeostasis: None,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Synapse {
    pub id: SynapseId,
    pub source: NeuronId,
    pub target: NeuronId,
    pub initial: f64,
    pub min: f64,
    pub max: f64,
    pub polarity: Polarity,
    pub delay: usize,
    pub tau: f64,
    pub mode: Mode,
    pub sensitivity: f64,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Encoding {
    Current,
    Periodic { hz: f64 },
    Poisson { hz: f64 },
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Input {
    pub target: NeuronId,
    pub receptor: Option<Receptor>,
    pub encoding: Encoding,
    pub baseline: f64,
    pub gain: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Output {
    pub source: NeuronId,
    pub tau: f64,
    pub increment: f64,
    pub emitter: Option<Emitter>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Learning {
    pub plus: f64,
    pub minus: f64,
    pub tau_plus: f64,
    pub tau_minus: f64,
    pub tau_e: f64,
    pub rate: f64,
    pub reward: Receptor,
    pub aversion: Receptor,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Costs {
    pub connection: f64,
    pub transmission: f64,
    pub update: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NeuralArchitecture {
    pub dt: f64,
    pub neurons: Vec<Neuron>,
    pub synapses: Vec<Synapse>,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    pub learning: Learning,
    pub costs: Costs,
}

impl NeuralArchitecture {
    pub fn single() -> Self {
        Self {
            dt: 0.001,
            neurons: vec![Neuron::new(0, Role::Input)],
            synapses: vec![],
            inputs: vec![],
            outputs: vec![],
            learning: Learning {
                plus: 0.1,
                minus: 0.105,
                tau_plus: 0.02,
                tau_minus: 0.02,
                tau_e: 1.,
                rate: 0.5,
                reward: Receptor {
                    chemical: REWARD,
                    half_saturation: 1.,
                },
                aversion: Receptor {
                    chemical: DAMAGE,
                    half_saturation: 1.,
                },
            },
            costs: Costs {
                connection: 0.00002,
                transmission: 0.000002,
                update: 0.00000005,
            },
        }
    }
    pub fn connect(&mut self, src: usize, dst: usize, weight: f64) -> &mut Synapse {
        self.synapses.push(Synapse {
            id: SynapseId(self.synapses.len()),
            source: NeuronId(src),
            target: NeuronId(dst),
            initial: weight,
            min: 0.,
            max: 32.,
            polarity: Polarity::Excitatory,
            delay: 1,
            tau: 0.01,
            mode: Mode::Disabled,
            sensitivity: 1.,
        });
        self.synapses.last_mut().unwrap()
    }
    pub fn validate(&self, world_dt: f64, registry: &Registry) -> Result<usize> {
        let ratio = world_dt / self.dt;
        if !(0.00001..=0.01).contains(&self.dt)
            || !ratio.is_finite()
            || !(1.0..=100000.0).contains(&ratio.round())
            || (ratio - ratio.round()).abs() > 1e-9
        {
            return Err(Error::Invalid("integer world/neural timestep ratio"));
        }
        let finite = |v: f64| v.abs() <= 1e6;
        let cost = |v: f64| v > 0. && finite(v);
        let tau = |v: f64| (1e-6..=1000.).contains(&v);
        let binding =
            |r: Receptor| r.chemical.0 < registry.entries().len() && cost(r.half_saturation);
        if self.neurons.is_empty() {
            return Err(Error::Invalid("empty brain"));
        }
        for (i, n) in self.neurons.iter().enumerate() {
            if n.id.0 != i
                || !tau(n.tau)
                || ![n.rest, n.reset, n.threshold, n.bias]
                    .into_iter()
                    .all(finite)
                || n.threshold <= n.rest.max(n.reset)
                || !cost(n.resistance)
                || !(0.0..=10.).contains(&n.refractory)
                || !cost(n.maintenance)
                || !cost(n.spike_cost)
                || n.homeostasis.is_some_and(|h| {
                    !cost(h.target_hz)
                        || !tau(h.tau)
                        || h.tau <= n.tau.max(0.1)
                        || !cost(h.span)
                        || h.span >= n.threshold - n.rest.max(n.reset)
                })
            {
                return Err(Error::Invalid("neuron"));
            }
        }
        for (i, s) in self.synapses.iter().enumerate() {
            if s.id.0 != i
                || s.source.0 >= self.neurons.len()
                || s.target.0 >= self.neurons.len()
                || !(1..=64).contains(&s.delay)
                || !tau(s.tau)
                || !finite(s.max)
                || !(0.0..=s.max).contains(&s.min)
                || !(s.min..=s.max).contains(&s.initial)
                || !finite(s.sensitivity)
                || s.sensitivity < 0.
                || (s.polarity == Polarity::Inhibitory && s.mode != Mode::Disabled)
            {
                return Err(Error::Invalid("synapse"));
            }
        }
        for b in &self.inputs {
            if self
                .neurons
                .get(b.target.0)
                .is_none_or(|n| n.role != Role::Input)
                || b.receptor.is_some_and(|r| !binding(r))
                || !finite(b.gain)
                || !finite(b.baseline)
                || match b.encoding {
                    Encoding::Current => false,
                    Encoding::Periodic { hz } | Encoding::Poisson { hz } => {
                        !(0.0..=1. / self.dt).contains(&hz)
                    }
                }
            {
                return Err(Error::Invalid("input binding"));
            }
        }
        for b in &self.outputs {
            if self
                .neurons
                .get(b.source.0)
                .is_none_or(|n| n.role != Role::Output)
                || !tau(b.tau)
                || !cost(b.increment)
                || b.emitter.is_some_and(|e| {
                    !matches!(e.chemical, DAMAGE | STRESS | HUNGER | REWARD)
                        || e.chemical.0 >= registry.entries().len()
                        || !cost(e.max_rate)
                })
            {
                return Err(Error::Invalid("output binding"));
            }
        }
        let l = &self.learning;
        if ![l.tau_plus, l.tau_minus, l.tau_e].into_iter().all(tau)
            || ![l.plus, l.minus, l.rate]
                .into_iter()
                .all(|x| finite(x) && x >= 0.)
            || !binding(l.reward)
            || !binding(l.aversion)
            || ![
                self.costs.connection,
                self.costs.update,
                self.costs.transmission,
            ]
            .into_iter()
            .all(cost)
        {
            return Err(Error::Invalid("learning or metabolic parameters"));
        }
        Ok(ratio.round() as usize)
    }
}
