use super::*;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum NeuralCommand {
    Current(NeuronId, Pulse),
    Stimulus(ChannelId, Pulse),
    Learning(bool),
    Weight(SynapseId, f64),
    DisableCell(NeuronId, bool),
    DisableLink(SynapseId, bool),
    Reset,
}
impl Link {
    pub(super) fn clear_activity(&mut self) {
        self.arrived = false;
        self.current = 0.;
        self.pending = 0;
        self.pre = 0.;
        self.post = 0.;
        self.delta = 0.;
        self.eligibility = 0.;
    }
}
impl Brain {
    pub(crate) fn apply(
        &mut self,
        a: &NeuralArchitecture,
        cmd: NeuralCommand,
        seed: u64,
    ) -> Result<()> {
        use NeuralCommand::*;
        let invalid = Error::Invalid("neural command");
        match cmd {
            Current(id, p) if p.value.abs() <= 1e6 && p.remaining > 0 => {
                *self.pulses.get_mut(id.0).ok_or(invalid)? = p
            }
            Stimulus(id, p) if (0.0..=1.).contains(&p.value) && p.remaining > 0 => {
                self.channels.get_mut(id.0).ok_or(invalid)?.pulse = p
            }
            Learning(enabled) => {
                self.learning = enabled;
                if !enabled {
                    for l in &mut self.links {
                        l.pre = 0.;
                        l.post = 0.;
                        l.eligibility = 0.;
                        l.delta = 0.;
                    }
                }
            }
            Weight(id, w) => {
                let Some(s) = a.synapses.get(id.0) else {
                    return Err(invalid);
                };
                if !(s.min..=s.max).contains(&w) {
                    return Err(invalid);
                }
                let l = &mut self.links[id.0];
                l.delta = w - l.weight;
                l.weight = w;
            }
            DisableCell(id, off) => {
                let c = self.cells.get_mut(id.0).ok_or(invalid)?;
                c.disabled = off;
                c.fired = false;
            }
            DisableLink(id, off) => {
                let l = self.links.get_mut(id.0).ok_or(invalid)?;
                l.disabled = off;
                l.clear_activity();
            }
            Reset => {
                let steps = self.steps;
                *self = Self::new(a, seed);
                self.steps = steps;
            }
            _ => return Err(invalid),
        }
        Ok(())
    }
}
