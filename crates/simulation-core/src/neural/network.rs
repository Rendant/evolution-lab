use super::*;
use crate::{Result, biochemistry::Registry};
use rand::RngExt;

/// Immutable compiled graph, shared by the population.
pub struct Circuit {
    pub(crate) arch: NeuralArchitecture,
    pub(crate) substeps: usize,
    offsets: Vec<usize>,
    edges: Vec<usize>,
    membrane: Vec<f64>,
    synaptic: Vec<f64>,
    pub(super) idle: f64,
    pub(super) reserve: f64,
    rate_decay: f64,
    trace_decay: [f64; 3],
}
impl Circuit {
    pub fn architecture(&self) -> &NeuralArchitecture {
        &self.arch
    }
    pub fn new(arch: NeuralArchitecture, world_dt: f64, registry: &Registry) -> Result<Self> {
        let substeps = arch.validate(world_dt, registry)?;
        let mut offsets = vec![0; arch.neurons.len() + 1];
        for s in &arch.synapses {
            offsets[s.source.0 + 1] += 1;
        }
        for i in 1..offsets.len() {
            offsets[i] += offsets[i - 1];
        }
        let mut edges = vec![0; arch.synapses.len()];
        let mut cursor = offsets.clone();
        for s in &arch.synapses {
            let p = &mut cursor[s.source.0];
            edges[*p] = s.id.0;
            *p += 1;
        }
        let decay = |tau: f64| (-arch.dt / tau).exp();
        let idle = (arch.neurons.iter().map(|n| n.maintenance).sum::<f64>()
            + arch.synapses.len() as f64 * arch.costs.connection)
            * arch.dt;
        let reserve = idle
            + arch.neurons.iter().map(|n| n.spike_cost).sum::<f64>()
            + arch.synapses.len() as f64 * (arch.costs.transmission + arch.costs.update);
        Ok(Self {
            idle,
            reserve: reserve * (1. + 1e-10),
            substeps,
            offsets,
            edges,
            membrane: arch.neurons.iter().map(|n| decay(n.tau)).collect(),
            synaptic: arch.synapses.iter().map(|s| decay(s.tau)).collect(),
            rate_decay: decay(0.1),
            trace_decay: [
                decay(arch.learning.tau_plus),
                decay(arch.learning.tau_minus),
                decay(arch.learning.tau_e),
            ],
            arch,
        })
    }
    pub fn substeps(&self) -> usize {
        self.substeps
    }
    pub fn outgoing(&self, id: NeuronId) -> &[usize] {
        &self.edges[self.offsets[id.0]..self.offsets[id.0 + 1]]
    }
    pub(crate) fn dynamics(&self, b: &mut Brain) -> f64 {
        let mut energy = self.idle;
        let sent = b.transmissions;
        let learned = b.updates;
        let a = &self.arch;
        b.steps += 1;
        let slot = 1u64 << (b.steps % 64);
        for ((cell, n), pulse) in b.cells.iter_mut().zip(&a.neurons).zip(&mut b.pulses) {
            cell.current = n.bias + pulse.sample();
        }
        for (input, state) in a.inputs.iter().zip(&mut b.channels) {
            let signal = if state.pulse.remaining > 0 {
                state.pulse.sample()
            } else {
                state.signal
            };
            let value = match input.encoding {
                Encoding::Current => signal,
                Encoding::Periodic { hz } => {
                    state.phase += hz * a.dt * signal;
                    if state.phase >= 1. {
                        state.phase -= 1.;
                        1.
                    } else {
                        0.
                    }
                }
                Encoding::Poisson { hz } => {
                    f64::from(b.rng.random::<f64>() < -(-hz * a.dt * signal).exp_m1())
                }
            };
            b.cells[input.target.0].current += input.baseline + input.gain * value;
        }
        for ((s, l), decay) in a.synapses.iter().zip(&mut b.links).zip(&self.synaptic) {
            l.arrived = l.pending & slot != 0 && !l.disabled;
            l.pending &= !slot;
            l.current *= decay;
            if l.arrived {
                l.current += match s.polarity {
                    Polarity::Excitatory => l.weight,
                    Polarity::Inhibitory => -l.weight,
                };
            }
            if !l.disabled {
                b.cells[s.target.0].current += l.current;
            }
        }
        for ((cell, n), decay) in b.cells.iter_mut().zip(&a.neurons).zip(&self.membrane) {
            cell.evolve(n, b.steps, a.dt, *decay, self.rate_decay);
            if cell.fired {
                b.spikes += 1;
                energy += n.spike_cost;
                for &i in self.outgoing(n.id) {
                    let link = &mut b.links[i];
                    if !link.disabled {
                        link.pending |= 1u64 << ((b.steps + a.synapses[i].delay as u64) % 64);
                        b.transmissions += 1;
                    }
                }
            }
        }
        self.learn(b);
        for (d, y) in a.outputs.iter().zip(&mut b.outputs) {
            *y = (*y * (-a.dt / d.tau).exp() + d.increment * f64::from(b.cells[d.source.0].fired))
                .min(1.);
        }
        energy
            + (b.transmissions - sent) as f64 * a.costs.transmission
            + (b.updates - learned) as f64 * a.costs.update
    }
}
impl Circuit {
    fn learn(&self, b: &mut Brain) {
        let p = &self.arch.learning;
        for (s, l) in self.arch.synapses.iter().zip(&mut b.links) {
            l.delta = 0.;
            if s.mode == Mode::Disabled || l.disabled || !b.learning {
                continue;
            }
            l.pre *= self.trace_decay[0];
            l.post *= self.trace_decay[1];
            let post = b.cells[s.target.0].fired;
            // Only earlier events contribute, so a coincident pair adds no term.
            let timing = if post { p.plus * l.pre } else { 0. }
                - if l.arrived { p.minus * l.post } else { 0. };
            l.pre += f64::from(l.arrived);
            l.post += f64::from(post);
            l.eligibility = l.eligibility * self.trace_decay[2] + timing;
            let change = match s.mode {
                Mode::Disabled => 0.,
                Mode::Direct => timing,
                Mode::Modulated => {
                    p.rate * s.sensitivity * b.modulation * l.eligibility * self.arch.dt
                }
            };
            let next = (l.weight + change).clamp(s.min, s.max);
            l.delta = next - l.weight;
            if next != l.weight {
                b.updates += 1;
            }
            l.weight = next;
        }
    }
}
