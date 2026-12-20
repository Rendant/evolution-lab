use super::*;

fn close(x: f64, y: f64) {
    // Small test systems use O(1) magnitudes and at most 1000 steps.
    assert!((x - y).abs() < 1e-12, "{x} != {y}");
}

fn transfer(target: ChemicalId, k: f64) -> Reaction {
    Reaction {
        reactants: vec![Term(NUTRIENT, 1)],
        products: vec![Term(target, 1)],
        k,
    }
}

#[test]
fn stable_ids_bounds_and_atomic_failures() {
    let mut r = Registry::standard();
    let id = r
        .register(Chemical {
            name: "Tracer".into(),
            description: "Test".into(),
            decay: 0.0,
            maximum: Some(2.0),
        })
        .unwrap();
    assert_eq!(id, ChemicalId(13));
    assert_eq!(r.entries()[ATP.0].name, "ATP");
    assert_eq!(Registry::standard().entries()[REWARD.0].name, "Reward");
    let mut state = ChemicalState::new(&r);
    state.add(&r, id, 1.75).unwrap();
    state.consume(id, 0.25).unwrap();
    close(state.get(id).unwrap(), 1.5);
    for bad in [f64::NAN, f64::INFINITY, -1.0, 3.0] {
        assert!(state.add(&r, id, bad).is_err());
        assert!(state.consume(id, bad).is_err());
    }
    state.add(&r, NUTRIENT, 1.0).unwrap();
    let before = state.clone();
    assert!(
        Integrator::default()
            .integrate(&r, &mut state, &[transfer(id, 1.0)], 1.0)
            .is_err()
    );
    assert_eq!(state, before);
    let json = serde_json::to_string(&state).unwrap();
    assert_eq!(serde_json::from_str::<ChemicalState>(&json).unwrap(), state);
    assert!(serde_json::from_str::<ChemicalState>("[-1]").is_err());
}

#[test]
fn emission_saturation_and_analytic_decay() {
    let r = Registry::standard();
    let mut s = ChemicalState::new(&r);
    let receptor = Receptor {
        chemical: REWARD,
        half_saturation: 3.0,
    };
    close(receptor.read(&s).unwrap(), 0.0);
    let emitter = Emitter {
        chemical: REWARD,
        max_rate: 3.0,
    };
    emitter.emit(&r, &mut s, 0.5, 2.0).unwrap();
    close(receptor.read(&s).unwrap(), 0.5);
    for _ in 0..100 {
        s.decay(&r, 0.02).unwrap();
    }
    close(s.get(REWARD).unwrap(), 3.0 / std::f64::consts::E);
    s.add(&r, REWARD, 1e9).unwrap();
    assert!(receptor.read(&s).unwrap() > 0.99999);
    assert!(
        Receptor {
            half_saturation: 0.0,
            ..receptor
        }
        .read(&s)
        .is_err()
    );
    assert!(emitter.emit(&r, &mut s, 1.1, 1.0).is_err());
}

#[test]
fn nonlinear_stoichiometry_and_snapshot() {
    let r = Registry::standard();
    let mut s = ChemicalState::new(&r);
    s.add(&r, NUTRIENT, 2.0).unwrap();
    s.add(&r, OXYGEN, 3.0).unwrap();
    let reaction = Reaction {
        reactants: vec![Term(NUTRIENT, 2), Term(OXYGEN, 1)],
        products: vec![Term(GLUCOSE, 3)],
        k: 0.5,
    };
    close(reaction.rate(&s).unwrap(), 6.0);
    let follow = Reaction {
        reactants: vec![Term(GLUCOSE, 1)],
        products: vec![Term(WASTE, 1)],
        k: 1.0,
    };
    Integrator::default()
        .integrate(&r, &mut s, &[reaction, follow], 0.1)
        .unwrap();
    close(s.get(NUTRIENT).unwrap(), 0.8);
    close(s.get(OXYGEN).unwrap(), 2.4);
    close(s.get(GLUCOSE).unwrap(), 1.8);
    close(s.get(WASTE).unwrap(), 0.0);
}

#[test]
fn proportional_competition_preserves_closed_pool() {
    let r = Registry::standard();
    let mut reactions = [transfer(GLUCOSE, 10.0), transfer(WASTE, 30.0)];
    for _ in 0..2 {
        let mut s = ChemicalState::new(&r);
        s.add(&r, NUTRIENT, 1.0).unwrap();
        Integrator::default()
            .integrate(&r, &mut s, &reactions, 2.0)
            .unwrap();
        assert!(s.values().iter().all(|&x| x >= 0.0));
        close(s.get(GLUCOSE).unwrap(), 0.25);
        close(s.get(WASTE).unwrap(), 0.75);
        close(s.values().iter().sum(), 1.0);
        reactions.reverse();
    }
}

#[test]
fn first_order_convergence_to_exponential() {
    let r = Registry::standard();
    let mut solver = Integrator::default();
    let reactions = [transfer(GLUCOSE, 1.0)];
    let mut error = |n: u32| {
        let mut s = ChemicalState::new(&r);
        s.add(&r, NUTRIENT, 1.0).unwrap();
        for _ in 0..n {
            solver
                .integrate(&r, &mut s, &reactions, 1.0 / f64::from(n))
                .unwrap();
        }
        (s.get(NUTRIENT).unwrap() - (-1.0f64).exp()).abs()
    };
    let ratio = error(100) / error(200);
    assert!((1.99..2.02).contains(&ratio));
}
