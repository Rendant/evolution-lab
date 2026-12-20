use crate::{
    Result,
    biochemistry::*,
    config::OrganismConfig,
    world::{OrganismId, Position},
};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Organism {
    pub brain: crate::neural::Brain,
    pub id: OrganismId,
    pub position: Position,
    pub senses: crate::sensory::Senses,
    pub stats: crate::body::Stats,
    pub action: crate::motor::Action,
    pub motion: crate::physics::Motion,
    pub age: f64,
    pub mass: f64,
    pub integrity: f64,
    pub basal_demand: f64,
    pub chemicals: ChemicalState,
    pub reactions: [Reaction; 2],
    pub last_maintenance: f64,
}

impl Organism {
    pub(crate) fn new(
        id: OrganismId,
        brain: crate::neural::Brain,
        position: Position,
        cfg: &OrganismConfig,
        registry: &Registry,
    ) -> Result<Self> {
        let mut chemicals = ChemicalState::new(registry);
        for (id, amount) in [
            (NUTRIENT, cfg.nutrients),
            (GLUCOSE, cfg.glucose),
            (ATP, cfg.atp),
            (ADP, cfg.adp),
            (OXYGEN, cfg.oxygen_target),
        ] {
            chemicals.add(registry, id, amount)?;
        }
        Ok(Self {
            brain,
            id,
            position,
            senses: crate::sensory::Senses::new(0, 0),
            stats: Default::default(),
            action: Default::default(),
            motion: Default::default(),
            age: 0.0,
            mass: cfg.mass,
            integrity: 1.0,
            basal_demand: cfg.basal_demand,
            chemicals,
            reactions: [
                Reaction {
                    reactants: vec![Term(NUTRIENT, 1)],
                    products: vec![Term(GLUCOSE, 1)],
                    k: cfg.digestion,
                },
                Reaction {
                    reactants: vec![Term(GLUCOSE, 1), Term(OXYGEN, 1), Term(ADP, 1)],
                    products: vec![Term(ATP, 1), Term(WASTE, 1)],
                    k: cfg.respiration,
                },
            ],
            last_maintenance: 0.0,
        })
    }
    pub fn alive(&self) -> bool {
        self.integrity > 0.0
    }
}
