use super::*;
use crate::{
    Result,
    biochemistry::{ATP, ChemicalState, Registry},
};
impl Circuit {
    pub(crate) fn run(
        &self,
        b: &mut Brain,
        state: &mut ChemicalState,
        registry: &Registry,
        mut scope: Option<&mut Scope>,
    ) -> Result<()> {
        let a = &self.arch;
        b.modulation = a.learning.reward.read(state)? - a.learning.aversion.read(state)?;
        for (binding, ch) in a.inputs.iter().zip(&mut b.channels) {
            ch.signal = match binding.receptor {
                Some(r) => r.read(state)?,
                None => ch.signal,
            };
        }
        b.last_atp = 0.;
        let mut available = state.get(ATP)?;
        for _ in 0..self.substeps {
            b.powered = available >= self.reserve;
            let cost = if b.powered {
                let cost = self.dynamics(b);
                available -= cost;
                b.last_atp += cost;
                for (o, &y) in a.outputs.iter().zip(&b.outputs) {
                    if let Some(e) = o.emitter {
                        e.emit(registry, state, y, a.dt)?;
                    }
                }
                cost
            } else {
                // Brownout drops in-flight activity. Time and pulse durations still advance.
                b.steps += 1;
                b.suppressed += 1;
                for (cell, n) in b.cells.iter_mut().zip(&a.neurons) {
                    cell.voltage = n.reset;
                    cell.fired = false;
                    cell.current = 0.;
                    cell.refractory = 0;
                    cell.hz = 0.;
                }
                for p in &mut b.pulses {
                    p.sample();
                }
                for ch in &mut b.channels {
                    ch.pulse.sample();
                    ch.phase = 0.;
                }
                for l in &mut b.links {
                    l.clear_activity();
                }
                b.outputs.fill(0.);
                0.
            };
            if let Some(s) = scope.as_deref_mut() {
                s.sample(b, cost);
            }
        }
        state.pay_atp(registry, b.last_atp)?;
        b.total_atp += b.last_atp;
        Ok(())
    }
}
