use super::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub voltage: f64,
    pub threshold: f64,
    pub current: f64,
    pub refractory: u32,
    pub fired: bool,
    pub last_spike: Option<u64>,
    pub spikes: u64,
    pub hz: f64,
    pub disabled: bool,
}
impl Cell {
    pub fn new(n: &Neuron) -> Self {
        Self {
            voltage: n.rest,
            threshold: n.threshold,
            current: 0.,
            refractory: 0,
            fired: false,
            last_spike: None,
            spikes: 0,
            hz: 0.,
            disabled: false,
        }
    }
    /// Exact subthreshold evolution for piecewise constant current.
    pub(super) fn evolve(&mut self, n: &Neuron, step: u64, dt: f64, decay: f64, rate_decay: f64) {
        self.fired = false;
        self.hz *= rate_decay;
        if self.disabled {
            self.voltage = n.reset;
            self.refractory = 0;
            return;
        }
        if self.refractory > 0 {
            self.refractory -= 1;
        } else {
            let limit = n.rest + n.resistance * self.current;
            self.voltage = limit + (self.voltage - limit) * decay;
            if self.voltage >= self.threshold {
                self.fired = true;
                self.spikes += 1;
                self.last_spike = Some(step);
                self.voltage = n.reset;
                self.refractory = (n.refractory / dt).ceil() as u32;
                self.hz += (1. - rate_decay) / dt;
            }
        }
        if let Some(h) = n.homeostasis {
            let target = n.threshold + h.span * ((self.hz - h.target_hz) / h.target_hz).tanh();
            self.threshold += (target - self.threshold) * (1. - (-dt / h.tau).exp());
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub weight: f64,
    pub current: f64,
    pub pre: f64,
    pub post: f64,
    pub eligibility: f64,
    pub delta: f64,
    pub disabled: bool,
    pub arrived: bool,
    pub pending: u64,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Pulse {
    pub value: f64,
    pub remaining: u64,
}
impl Pulse {
    pub(super) fn sample(&mut self) -> f64 {
        if self.remaining == 0 {
            0.
        } else {
            self.remaining -= 1;
            self.value
        }
    }
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Channel {
    pub pulse: Pulse,
    pub phase: f64,
    pub signal: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Brain {
    pub cells: Vec<Cell>,
    pub links: Vec<Link>,
    pub pulses: Vec<Pulse>,
    pub channels: Vec<Channel>,
    pub outputs: Vec<f64>,
    pub steps: u64,
    pub spikes: u64,
    pub transmissions: u64,
    pub updates: u64,
    pub learning: bool,
    pub modulation: f64,
    pub total_atp: f64,
    pub last_atp: f64,
    pub suppressed: u64,
    pub powered: bool,
    pub(super) rng: rand_chacha::ChaCha8Rng,
}
impl Brain {
    pub(crate) fn new(a: &NeuralArchitecture, seed: u64) -> Self {
        use rand::SeedableRng;
        Self {
            cells: a.neurons.iter().map(Cell::new).collect(),
            links: a
                .synapses
                .iter()
                .map(|s| Link {
                    weight: s.initial,
                    current: 0.,
                    pre: 0.,
                    post: 0.,
                    eligibility: 0.,
                    delta: 0.,
                    disabled: false,
                    arrived: false,
                    pending: 0,
                })
                .collect(),
            pulses: vec![Pulse::default(); a.neurons.len()],
            channels: vec![Channel::default(); a.inputs.len()],
            outputs: vec![0.; a.outputs.len()],
            steps: 0,
            spikes: 0,
            transmissions: 0,
            updates: 0,
            learning: true,
            modulation: 0.,
            total_atp: 0.,
            last_atp: 0.,
            suppressed: 0,
            powered: true,
            rng: rand_chacha::ChaCha8Rng::seed_from_u64(seed),
        }
    }
}
