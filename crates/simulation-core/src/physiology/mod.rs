use crate::{Result, biochemistry::*, config::OrganismConfig, creature::Organism};

pub const RECEPTORS: [Receptor; 3] = [
    Receptor {
        chemical: NUTRIENT,
        half_saturation: 4.0,
    },
    Receptor {
        chemical: ATP,
        half_saturation: 2.0,
    },
    Receptor {
        chemical: DAMAGE,
        half_saturation: 0.25,
    },
];

impl ChemicalState {
    pub(crate) fn pay_atp(&mut self, registry: &Registry, amount: f64) -> Result<()> {
        self.consume(ATP, amount)?;
        self.add(registry, ADP, amount)
    }
}
impl Organism {
    pub(crate) fn metabolize(
        &mut self,
        registry: &Registry,
        solver: &mut Integrator,
        config: &OrganismConfig,
        dt: f64,
    ) -> Result<()> {
        let state = &mut self.chemicals;
        let space = (config.oxygen_target - state.get(OXYGEN)?).max(0.0);
        state.add(registry, OXYGEN, space.min(config.oxygen_per_second * dt))?;
        solver.integrate(registry, state, &self.reactions, dt)?;

        let required = self.basal_demand * dt;
        let paid = required.min(state.get(ATP)?);
        state.pay_atp(registry, paid)?;
        self.last_maintenance = paid / dt;
        self.integrity = (self.integrity - (required - paid) * config.damage_per_atp).max(0.0);

        let deficit = if required > 0.0 {
            (required - paid) / required
        } else {
            0.0
        };
        for (chemical, signal) in [
            (DAMAGE, deficit),
            (HUNGER, 1.0 - RECEPTORS[0].read(state)?),
            (STRESS, 1.0 - self.integrity),
        ] {
            Emitter {
                chemical,
                max_rate: 1.0,
            }
            .emit(registry, state, signal, dt)?;
        }
        state.decay(registry, dt)
    }
}
