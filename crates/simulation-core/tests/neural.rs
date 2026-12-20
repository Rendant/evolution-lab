use simulation_core::{
    biochemistry::*,
    config::SimulationConfig,
    neural::*,
    simulation::{Intervention, Simulation},
    world::OrganismId,
};
fn config(a: NeuralArchitecture) -> SimulationConfig {
    SimulationConfig {
        population: 1,
        initial_food: 0,
        food_per_second: 0.,
        neural: Some(a),
        ..Default::default()
    }
}
fn brain(s: &Simulation) -> &Brain {
    &s.organisms()[0].brain
}
fn act(s: &mut Simulation, c: NeuralCommand) {
    s.apply(OrganismId(0), Intervention::Neural(c)).unwrap();
}
#[test]
fn independent_brains_and_reset() {
    let mut cfg = config(examples::chain());
    cfg.population = 2;
    let mut s = Simulation::new(cfg).unwrap();
    act(
        &mut s,
        NeuralCommand::Stimulus(
            ChannelId(0),
            Pulse {
                value: 1.,
                remaining: 1,
            },
        ),
    );
    act(&mut s, NeuralCommand::Weight(SynapseId(0), 10.));
    s.step().unwrap();
    assert_eq!(brain(&s).steps, 50);
    assert!(brain(&s).spikes > 0);
    assert_eq!(s.organisms()[1].brain.spikes, 0);
    act(&mut s, NeuralCommand::Reset);
    assert_eq!(brain(&s).spikes, 0);
    assert_eq!(brain(&s).links[0].weight, 24.);
    assert_eq!(brain(&s).steps, 50);
    assert_eq!(s.log().len(), 3);
}
#[test]
fn checkpoint_retains_events_learning_rng_and_pulses() {
    let mut a = examples::association(Mode::Direct);
    a.inputs[1].encoding = Encoding::Poisson { hz: 100. };
    let mut cfg = config(a);
    cfg.dt = 0.001;
    cfg.food_per_second = 10.;
    let mut s = Simulation::new(cfg).unwrap();
    act(&mut s, NeuralCommand::Weight(SynapseId(0), 1.23));
    for i in 0..2 {
        act(
            &mut s,
            NeuralCommand::Stimulus(
                ChannelId(i),
                Pulse {
                    value: 1.,
                    remaining: 50,
                },
            ),
        );
    }
    s.step().unwrap();
    assert_ne!(brain(&s).links[0].pending, 0);
    let restore = |s: &Simulation| {
        Simulation::restore(
            serde_json::from_str(&serde_json::to_string(&s.checkpoint()).unwrap()).unwrap(),
        )
        .unwrap()
    };
    let mut t = restore(&s);
    s.advance(100).unwrap();
    t.advance(100).unwrap();
    assert_eq!(s.organisms(), t.organisms());
    assert_eq!(s.food(), t.food());
    assert_ne!(brain(&s).links[0].weight, 1.23);
    t = restore(&s);
    t.advance(500).unwrap();
    s.advance(500).unwrap();
    assert_eq!(s.organisms(), t.organisms());
}
#[test]
fn energy_depletion_and_death() {
    let mut a = NeuralArchitecture::single();
    a.neurons[0].bias = 3.;
    let mut cfg = config(a);
    cfg.organism.respiration = 0.;
    cfg.organism.atp = 0.1;
    cfg.organism.damage_per_atp = 2.;
    let mut s = Simulation::new(cfg).unwrap();
    s.step().unwrap();
    let paid = brain(&s).last_atp;
    assert!(paid > 0. && brain(&s).spikes > 0);
    assert!(
        (0.1 - 0.45 * 0.05 - paid - s.organisms()[0].chemicals.get(ATP).unwrap()).abs() < 1e-12
    );
    s.advance(6).unwrap();
    assert!(!brain(&s).powered);
    assert_eq!(brain(&s).last_atp, 0.);
    let count = brain(&s).spikes;
    s.advance(30).unwrap();
    assert_eq!(brain(&s).spikes, count);
    assert_eq!(s.survivors(), 0);
    let dead = brain(&s).clone();
    s.advance(100).unwrap();
    assert_eq!(brain(&s), &dead);
}
#[test]
fn invalid_bindings_and_synapses() {
    let a = examples::chain();
    for i in 0..6 {
        let mut bad = a.clone();
        match i {
            0 => bad.synapses[0].delay = 0,
            1 => bad.synapses[0].target = NeuronId(9),
            2 => bad.synapses[0].min = 25.,
            3 => {
                bad.outputs[0].emitter = Some(Emitter {
                    chemical: ATP,
                    max_rate: 1.,
                })
            }
            4 => bad.learning.reward.chemical = ChemicalId(100),
            _ => bad.neurons[1].threshold = f64::INFINITY,
        }
        assert!(Simulation::new(config(bad)).is_err());
    }
}
#[test]
fn bounded_scope_and_timestep_sensitivity() {
    let mut rates = Vec::new();
    for dt in [0.001, 0.0005] {
        let mut a = NeuralArchitecture::single();
        a.dt = dt;
        a.neurons[0].bias = 2.;
        let mut s = Simulation::new(config(a)).unwrap();
        let mut scope = Scope::new(OrganismId(0), NeuronId(0), SynapseId(0));
        for _ in 0..100 {
            s.step_observed(Some(&mut scope)).unwrap();
        }
        assert_eq!(scope.history.len(), HISTORY);
        rates.push(brain(&s).spikes as f64 / 5.);
    }
    // Threshold crossing rounds up to one substep, plus a finite observation window.
    let expected = 1. / (0.02 * 2f64.ln() + 0.002);
    assert!(rates.iter().all(|rate| (rate - expected).abs() < 4.));
}

#[test]
fn neural_secretion_reaches_receptors_next_tick() {
    let mut a = examples::chain();
    a.outputs[0].emitter = Some(Emitter {
        chemical: REWARD,
        max_rate: 3.,
    });
    a.inputs[0].receptor = Some(Receptor {
        chemical: REWARD,
        half_saturation: 1.,
    });
    let mut s = Simulation::new(config(a)).unwrap();
    act(
        &mut s,
        NeuralCommand::Stimulus(
            ChannelId(0),
            Pulse {
                value: 1.,
                remaining: 1,
            },
        ),
    );
    s.step().unwrap();
    assert_eq!(brain(&s).modulation, 0.);
    assert!(s.organisms()[0].chemicals.get(REWARD).unwrap() > 0.);
    s.step().unwrap();
    assert!(brain(&s).channels[0].signal > 0.);
    assert_eq!(brain(&s).channels[0].signal, brain(&s).modulation);
}
#[test]
fn disabling_learning_and_connections_blocks_effects() {
    let mut a = examples::chain();
    a.synapses[0].mode = Mode::Direct;
    let mut s = Simulation::new(config(a)).unwrap();
    act(&mut s, NeuralCommand::Learning(false));
    act(
        &mut s,
        NeuralCommand::Stimulus(
            ChannelId(0),
            Pulse {
                value: 1.,
                remaining: 1,
            },
        ),
    );
    s.step().unwrap();
    assert!(brain(&s).cells[1].spikes > 0);
    assert_eq!(brain(&s).links[0].weight, 24.);
    assert_eq!(brain(&s).updates, 0);
    act(&mut s, NeuralCommand::Reset);
    act(&mut s, NeuralCommand::DisableLink(SynapseId(0), true));
    act(
        &mut s,
        NeuralCommand::Stimulus(
            ChannelId(0),
            Pulse {
                value: 1.,
                remaining: 1,
            },
        ),
    );
    s.step().unwrap();
    assert_eq!(brain(&s).cells[1].spikes, 0);
    assert_eq!(brain(&s).transmissions, 0);
}
