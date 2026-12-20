use super::*;
use crate::world::OrganismId;
use std::collections::VecDeque;
pub const HISTORY: usize = 4096;
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    pub step: u64,
    pub values: [f64; 8],
    pub raster: u32,
}
pub struct Scope {
    pub target: OrganismId,
    pub neuron: NeuronId,
    pub synapse: SynapseId,
    pub first: usize,
    pub history: VecDeque<Sample>,
}
impl Scope {
    pub fn new(target: OrganismId, neuron: NeuronId, synapse: SynapseId) -> Self {
        Self {
            target,
            neuron,
            synapse,
            first: neuron.0 / 32 * 32,
            history: VecDeque::with_capacity(HISTORY),
        }
    }
    pub(super) fn sample(&mut self, b: &Brain, atp: f64) {
        let Some(cell) = b.cells.get(self.neuron.0) else {
            return;
        };
        let link = b.links.get(self.synapse.0);
        let raster = b
            .cells
            .iter()
            .skip(self.first)
            .take(32)
            .enumerate()
            .fold(0, |bits, (i, n)| bits | (u32::from(n.fired) << i));
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(Sample {
            step: b.steps,
            values: [
                cell.voltage,
                cell.current,
                f64::from(cell.fired),
                cell.hz,
                link.map_or(0., |s| s.weight),
                link.map_or(0., |s| s.eligibility),
                b.modulation,
                atp,
            ],
            raster,
        });
    }
}
