use simulation_core::{
    biochemistry::*,
    config::{OrganismConfig, SimulationConfig},
    simulation::{Intervention::*, Record, Simulation},
    world::OrganismId,
};

fn isolated() -> SimulationConfig {
    SimulationConfig {
        population: 1,
        initial_food: 0,
        food_per_second: 0.0,
        ..Default::default()
    }
}

fn close(x: f64, y: f64) {
    // Absolute tolerance covers accumulated f64 roundoff for these small pools.
    assert!((x - y).abs() < 1e-10, "{x} != {y}");
}

#[test]
fn invalid_inputs_and_config_round_trip() {
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, 2.0] {
        assert!(
            Simulation::new(SimulationConfig {
                dt: bad,
                ..isolated()
            })
            .is_err()
        );
    }
    assert!(
        Simulation::new(SimulationConfig {
            width: 0.0,
            ..isolated()
        })
        .is_err()
    );
    let mut config = isolated();
    assert_eq!(
        serde_json::from_str::<SimulationConfig>(&serde_json::to_string(&config).unwrap()).unwrap(),
        config
    );
    config.organism.respiration = f64::NAN;
    assert!(Simulation::new(config).is_err());
}

#[test]
fn clock_pause_reset_and_reproducibility() {
    let mut a = Simulation::new(SimulationConfig::default()).unwrap();
    let mut b = Simulation::new(SimulationConfig::default()).unwrap();
    let other = Simulation::new(SimulationConfig {
        seed: 43,
        ..Default::default()
    })
    .unwrap();
    assert_ne!(a.food(), other.food());
    a.set_paused(true);
    a.advance(500).unwrap();
    assert_eq!(a.tick(), 0);
    a.step().unwrap();
    assert!(a.paused());
    close(a.elapsed(), 0.05);
    a.set_paused(false);
    a.advance(399).unwrap();
    b.advance(400).unwrap();
    assert_eq!(a.organisms(), b.organisms());
    assert_eq!(a.food(), b.food());
    close(a.elapsed(), 20.0);
    a.reset().unwrap();
    assert_eq!(a.tick(), 0);
    a.advance(400).unwrap();
    assert_eq!(a.organisms(), b.organisms());
    assert_eq!(a.food(), b.food());
}

#[test]
fn independent_states_and_command_replay() {
    let mut a = Simulation::new(SimulationConfig {
        population: 2,
        ..isolated()
    })
    .unwrap();
    let id = OrganismId(0);
    a.apply(id, Inject(REWARD, 3.0)).unwrap();
    close(a.organisms()[1].chemicals.get(REWARD).unwrap(), 0.0);
    a.advance(7).unwrap();
    a.apply(id, Remove(REWARD, 1.0)).unwrap();
    a.apply(id, SetRate(0, 0.0)).unwrap();
    assert!(a.apply(id, SetRate(1, -1.0)).is_err());
    assert!(a.apply(id, Inject(ATP, f64::INFINITY)).is_err());
    assert_eq!(a.log().len(), 3);
    let records: Vec<Record> =
        serde_json::from_str(&serde_json::to_string(a.log()).unwrap()).unwrap();
    let mut b = Simulation::new(a.config().clone()).unwrap();
    for record in records {
        b.advance(record.tick - b.tick()).unwrap();
        b.apply(record.target, record.action).unwrap();
    }
    a.advance(60).unwrap();
    b.advance(60).unwrap();
    assert_eq!(a.organisms(), b.organisms());
}

#[test]
fn respiration_needs_all_substrates_and_pays_for_maintenance() {
    for missing in [Some(GLUCOSE), Some(ADP), Some(OXYGEN), None] {
        let mut cfg = isolated();
        cfg.organism.oxygen_per_second = 0.0;
        let mut s = Simulation::new(cfg).unwrap();
        if let Some(id) = missing {
            let amount = s.organisms()[0].chemicals.get(id).unwrap();
            s.apply(OrganismId(0), Remove(id, amount)).unwrap();
        }
        let before = s.organisms()[0].chemicals.clone();
        s.step().unwrap();
        let o = &s.organisms()[0];
        let c = |id| o.chemicals.get(id).unwrap();
        let old = |id| before.get(id).unwrap();
        let paid = o.basal_demand * s.config().dt + o.brain.last_atp + o.senses.cost + o.action.atp;
        let produced = c(ATP) - old(ATP) + paid;
        if missing.is_some() {
            close(produced, 0.0);
        } else {
            assert!(produced > paid);
            assert!(c(WASTE) > 0.0);
        }
        close(c(ATP) + c(ADP), old(ATP) + old(ADP));
        close(old(OXYGEN) - c(OXYGEN), produced);
        close(
            old(NUTRIENT) + old(GLUCOSE) + old(ATP),
            c(NUTRIENT) + c(GLUCOSE) + c(ATP) + paid,
        );
    }
}

#[test]
fn contact_feeds_only_once_and_regeneration_uses_new_ids() {
    let mut s = Simulation::new(SimulationConfig {
        population: 2,
        initial_food: 1,
        food_capacity: 1,
        food_per_second: 2.0,
        pellet_nutrients: 0.5,
        dt: 0.25,
        ..isolated()
    })
    .unwrap();
    let first = s.food()[0].id;
    use simulation_core::environment::Composition;
    use simulation_core::world::{Edit, Position};
    s.edit(Edit::RemoveFood(first)).unwrap();
    s.edit(Edit::AddFood(
        Position::new(10., 10.),
        0.5,
        Composition::RICH,
    ))
    .unwrap();
    let first = s.food()[0].id;
    for (i, x, a) in [(0, 9., 0.), (1, 11., std::f64::consts::PI)] {
        s.apply(OrganismId(i), Move(Position::new(x, 10.), a))
            .unwrap();
        s.apply(OrganismId(i), Drive([0., 0., 1., 0.], 1)).unwrap();
    }
    s.step().unwrap();
    assert!(s.food().is_empty());
    let n = |i: usize| s.organisms()[i].chemicals.get(NUTRIENT).unwrap();
    close(n(0) - n(1), 0.5);
    close(s.organisms()[1].stats.eaten, 0.);
    s.step().unwrap();
    assert_ne!(first, s.food()[0].id);
}

#[test]
fn starvation_then_death_freezes_tissues() {
    let mut s = Simulation::new(SimulationConfig {
        organism: OrganismConfig {
            atp: 0.0,
            glucose: 0.0,
            nutrients: 0.0,
            ..Default::default()
        },
        ..isolated()
    })
    .unwrap();
    s.advance(100).unwrap();
    let o = &s.organisms()[0];
    assert!(o.alive() && o.integrity < 1.0);
    assert!(o.chemicals.get(DAMAGE).unwrap() > 0.0);
    s.advance(900).unwrap();
    assert_eq!(s.survivors(), 0);
    let dead = s.organisms()[0].clone();
    assert_eq!(dead.integrity, 0.0);
    s.advance(50).unwrap();
    assert_eq!(s.organisms()[0], dead);
    assert!(s.apply(OrganismId(0), Inject(ATP, 2.0)).is_err());
}
