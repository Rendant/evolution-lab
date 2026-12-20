use simulation_core::{
    biochemistry::*,
    config::SimulationConfig,
    environment::{Composition, Source},
    sensory::Sense,
    simulation::{Intervention::*, Simulation},
    world::{Edit, OrganismId, Position as P},
};
const ID: OrganismId = OrganismId(0);
fn setup() -> Simulation {
    let mut s = Simulation::new(SimulationConfig {
        population: 1,
        initial_food: 0,
        food_per_second: 0.,
        ..Default::default()
    })
    .unwrap();
    s.apply(ID, Move(P::new(10., 10.), 0.)).unwrap();
    s.apply(ID, Drive([0.; 4], 20)).unwrap();
    s
}
#[test]
fn senses_and_hold() {
    let mut s = setup();
    s.edit(Edit::AddFood(P::new(11., 10.), 3., Composition::RICH))
        .unwrap();
    s.edit(Edit::Inject(P::new(10.6, 9.35), 0, 1.)).unwrap();
    s.step().unwrap();
    let o = &s.organisms()[0];
    let readings = &o.senses.readings;
    assert_eq!(s.food()[0].remaining, 3.);
    assert!(
        o.senses.cost > 0.
            && readings[4].values[0] > 0.9
            && readings[9].values[0] > readings[10].values[0]
    );
    assert!(readings[13].values[0] > 0. && readings[19].values[0] > 0.);
    assert_eq!(readings[23].values[0], 0.5);
    for (sensor, v) in s
        .config()
        .body
        .as_ref()
        .unwrap()
        .sensors
        .iter()
        .zip(readings)
    {
        assert_eq!(o.brain.channels[sensor.input.0].signal, v.values[0]);
    }
    let old = readings[4];
    s.edit(Edit::RemoveFood(s.food()[0].id)).unwrap();
    s.step().unwrap();
    assert_eq!(s.organisms()[0].senses.readings[4], old);
    s.step().unwrap();
    assert_eq!(s.organisms()[0].senses.readings[4].values, [0.; 4]);
}
#[test]
fn meal_balance_toxicity_and_feedback() {
    for food in [Composition::RICH, Composition::TOXIC] {
        let mut s = setup();
        s.edit(Edit::AddFood(P::new(11., 10.), 5., food)).unwrap();
        s.apply(ID, Drive([0., 0., 1., 0.], 10)).unwrap();
        s.step().unwrap();
        let o = &s.organisms()[0];
        assert!(o.action.ingested > 0. && s.food()[0].remaining > 0.);
        assert!((o.action.ingested + s.food()[0].remaining - 5.).abs() < 1e-12);
        assert_eq!(o.stats.reward_total, 0.);
        s.advance(9).unwrap();
        let o = &s.organisms()[0];
        assert!(o.stats.reward_total > 0. && o.chemicals.get(REWARD).unwrap() > 0.);
        assert_eq!(o.integrity < 1., food == Composition::TOXIC);
        assert_eq!(
            o.chemicals.get(TOXIN).unwrap() > 0.,
            food == Composition::TOXIC
        );
    }
    let mut s = setup();
    s.edit(Edit::AddFood(P::new(5., 10.), 5., Composition::RICH))
        .unwrap();
    s.apply(ID, Drive([0., 0., 1., 0.], 10)).unwrap();
    s.advance(10).unwrap();
    assert_eq!(s.food()[0].remaining, 5.);
}
#[test]
fn secretion_transfers_existing_material() {
    let mut s = setup();
    s.apply(ID, Inject(WASTE, 1.)).unwrap();
    s.apply(ID, Drive([0., 0., 0., 1.], 1)).unwrap();
    let mut control = setup();
    control.apply(ID, Inject(WASTE, 1.)).unwrap();
    s.step().unwrap();
    control.step().unwrap();
    let amount = s.field().total(0);
    assert!(amount > 0. && s.organisms()[0].action.atp > control.organisms()[0].action.atp);
    assert!(
        (control.organisms()[0].chemicals.get(WASTE).unwrap()
            - s.organisms()[0].chemicals.get(WASTE).unwrap()
            - amount)
            .abs()
            < 1e-12
    );
}
#[test]
fn checkpoint_with_motion_noise_and_fields() {
    let mut cfg = setup().config().clone();
    cfg.population = 2;
    cfg.body.as_mut().unwrap().sensors[0].noise = 0.1;
    let mut s = Simulation::new(cfg).unwrap();
    s.edit(Edit::Source(Source {
        at: P::new(9., 9.),
        rates: [2., 1.],
    }))
    .unwrap();
    s.edit(Edit::Obstacle(P::new(20., 20.), 2., [2, 3, 4], 0.1))
        .unwrap();
    s.edit(Edit::AddFood(P::new(11., 10.), 3., Composition::TOXIC))
        .unwrap();
    s.apply(ID, Move(P::new(10., 10.), 0.)).unwrap();
    s.apply(ID, Drive([0.6, 0.4, 1., 0.4], 30)).unwrap();
    s.advance(7).unwrap();
    assert_ne!(s.organisms()[0].senses, s.organisms()[1].senses);
    let mut bad = s.checkpoint();
    bad.version = 2;
    assert!(Simulation::restore(bad).is_err());
    let mut t = Simulation::restore(
        serde_json::from_slice(&serde_json::to_vec(&s.checkpoint()).unwrap()).unwrap(),
    )
    .unwrap();
    s.advance(40).unwrap();
    t.advance(40).unwrap();
    assert_eq!(s.organisms(), t.organisms());
    assert_eq!(s.food(), t.food());
    assert_eq!(s.field().cells(), t.field().cells());
}
#[test]
fn validates_sensor_channels_and_stops_after_death() {
    let mut cfg = setup().config().clone();
    cfg.body.as_mut().unwrap().sensors[0].kind = Sense::Odor(5);
    assert!(Simulation::new(cfg).is_err());
    let mut s = setup();
    s.edit(Edit::Obstacle(P::new(11.8, 10.), 1., [0; 3], 100.))
        .unwrap();
    s.advance(3).unwrap();
    assert_eq!(s.survivors(), 0);
    let corpse = s.organisms()[0].clone();
    s.advance(10).unwrap();
    assert_eq!(&corpse, &s.organisms()[0]);
}

use simulation_core::{
    body::Body,
    controllers::{Preset, reference},
    neural::{ChannelId, NeuralCommand, Pulse},
};
fn instrument(p: Preset) -> Simulation {
    let body = Body::default();
    let mut sim = Simulation::new(SimulationConfig {
        population: 1,
        initial_food: 0,
        food_per_second: 0.,
        neural: Some(reference(&body, p)),
        body: Some(body),
        ..Default::default()
    })
    .unwrap();
    sim.apply(ID, Move(P::new(10., 10.), 0.)).unwrap();
    sim
}
#[test]
fn reference_motors_and_mouth() {
    for (channel, dir) in [(0, 1.), (1, -1.)] {
        let mut s = instrument(Preset::Motor);
        for i in [channel, channel + 2] {
            s.apply(
                ID,
                Neural(NeuralCommand::Stimulus(
                    ChannelId(i),
                    Pulse {
                        value: 1.,
                        remaining: 500,
                    },
                )),
            )
            .unwrap();
        }
        s.advance(10).unwrap();
        let o = &s.organisms()[0];
        assert!((o.position.x - 10.) * dir > 0.1);
        assert_eq!(o.motion.omega, 0.);
    }
    let mut s = instrument(Preset::Feeding);
    s.edit(Edit::AddFood(P::new(11., 10.), 4., Composition::RICH))
        .unwrap();
    s.advance(10).unwrap();
    assert!(s.organisms()[0].stats.eaten > 0.1);
}
#[test]
fn reference_lateral_response() {
    for p in [Preset::Visual, Preset::Odor] {
        let mut s = instrument(p);
        if p == Preset::Visual {
            s.edit(Edit::AddFood(
                P::new(10., 10.) + P::axis(-0.6) * 5.,
                1.,
                Composition::RICH,
            ))
            .unwrap();
        } else {
            s.edit(Edit::Inject(P::new(10.6, 9.35), 0, 3.)).unwrap();
        }
        s.advance(2).unwrap();
        let o = &s.organisms()[0];
        assert!(
            o.action.neural[1] > o.action.neural[0],
            "{p:?} {:?}",
            o.action
        );
        assert!(o.motion.omega < 0.);
    }
}

#[test]
fn sensor_override_and_low_budget_do_not_create_energy() {
    let mut s = setup();
    s.apply(
        ID,
        Neural(NeuralCommand::Stimulus(
            ChannelId(6),
            Pulse {
                remaining: 50,
                value: 1.,
            },
        )),
    )
    .unwrap();
    s.step().unwrap();
    assert!(s.organisms()[0].brain.cells[6].current >= 2.4);
    for id in [ATP, NUTRIENT, GLUCOSE] {
        let x = s.organisms()[0].chemicals.get(id).unwrap();
        s.apply(ID, Remove(id, x)).unwrap();
    }
    s.apply(ID, Drive([1.; 4], 4)).unwrap();
    s.advance(2).unwrap();
    let o = &s.organisms()[0];
    assert!(o.senses.readings.iter().all(|r| !r.powered));
    assert_eq!(o.action.secreted, 0.);
    assert_eq!(o.action.atp, 0.);
}
#[test]
fn replay_edits_and_exact_partial_sharing() {
    let mut c = setup().config().clone();
    c.population = 2;
    let mut s = Simulation::new(c.clone()).unwrap();
    for (i, x, a) in [(0, 9., 0.), (1, 11., std::f64::consts::PI)] {
        s.apply(OrganismId(i), Move(P::new(x, 10.), a)).unwrap();
        s.apply(OrganismId(i), Drive([0., 0., 1., 0.], 1)).unwrap();
    }
    s.edit(Edit::AddFood(P::new(10., 10.), 0.17, Composition::LEAN))
        .unwrap();
    s.edit(Edit::ChangeFood(s.food()[0].id, Composition::RICH))
        .unwrap();
    s.edit(Edit::Inject(P::new(12., 12.), 0, 1.)).unwrap();
    let mut replay = Simulation::new(c).unwrap();
    for cmd in s.log() {
        replay.apply(cmd.target, cmd.action).unwrap();
    }
    s.step().unwrap();
    replay.step().unwrap();
    assert_eq!(replay.organisms(), s.organisms());
    assert!(s.food().is_empty());
    let taken = s.organisms().iter().map(|o| o.action.ingested).sum::<f64>();
    assert!((taken - 0.17).abs() < 1e-12);
    assert!(s.organisms().iter().all(|o| o.action.ingested > 0.));
}
