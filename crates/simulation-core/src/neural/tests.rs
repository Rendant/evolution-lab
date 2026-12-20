use super::*;
use crate::biochemistry::Registry;
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-10, "{a} vs {b}");
}
#[test]
fn validate_architecture() {
    let mut a = NeuralArchitecture::single();
    assert_eq!(a.validate(0.05, &Registry::standard()).unwrap(), 50);
    assert!(a.validate(0.0501, &Registry::standard()).is_err());
    a.neurons.push(a.neurons[0].clone());
    assert!(a.validate(0.05, &Registry::standard()).is_err());
    a.neurons.pop();
    a.neurons[0].tau = f64::NAN;
    assert!(a.validate(0.05, &Registry::standard()).is_err());
}
#[test]
fn analytical_lif_and_refractory() {
    let n = Neuron::new(0, Role::Input);
    let mut c = Cell::new(&n);
    let advance = |c: &mut Cell, i| c.evolve(&n, i, 0.001, (-0.05f64).exp(), (-0.01f64).exp());
    advance(&mut c, 0);
    close(c.voltage, n.rest);
    c.current = 2.;
    for i in 1..=10 {
        advance(&mut c, i);
    }
    close(c.voltage, 2. * (1. - (-0.5f64).exp()));
    for i in 11..=14 {
        advance(&mut c, i);
    }
    assert!(c.fired);
    close(c.voltage, n.reset);
    c.current = 100.;
    for i in 15..=16 {
        advance(&mut c, i);
        assert!(!c.fired);
    }
    advance(&mut c, 17);
    assert!(c.fired);
}
fn pair() -> NeuralArchitecture {
    let mut a = NeuralArchitecture::single();
    a.neurons.push(Neuron::new(1, Role::Output));
    a.connect(0, 1, 1.).delay = 3;
    a
}
fn setup(a: NeuralArchitecture) -> (Circuit, Brain) {
    let b = Brain::new(&a, 7);
    (Circuit::new(a, 0.05, &Registry::standard()).unwrap(), b)
}
fn fire(b: &mut Brain, i: usize) {
    b.pulses[i] = Pulse {
        value: 100.,
        remaining: 1,
    };
}
#[test]
fn transmission_delay_decay_and_polarity() {
    for sign in [1., -1.] {
        let mut a = pair();
        if sign < 0. {
            a.synapses[0].polarity = Polarity::Inhibitory;
        }
        let (c, mut b) = setup(a);
        fire(&mut b, 0);
        for _ in 0..3 {
            c.dynamics(&mut b);
            close(b.cells[1].voltage, 0.);
        }
        c.dynamics(&mut b);
        assert!(b.cells[1].voltage * sign > 0.);
        close(b.links[0].current, sign);
        c.dynamics(&mut b);
        close(b.links[0].current, sign * (-0.1f64).exp());
    }
}
#[test]
fn recurrent_activity_and_inhibitory_control() {
    for inhibit in [false, true] {
        let mut a = pair();
        a.synapses[0].initial = 24.;
        a.connect(1, 0, 24.).delay = 4;
        if inhibit {
            a.connect(0, 1, 24.).polarity = Polarity::Inhibitory;
            a.synapses[2].delay = 3;
        }
        let (c, mut b) = setup(a);
        fire(&mut b, 0);
        for _ in 0..200 {
            c.dynamics(&mut b);
        }
        if inhibit {
            assert_eq!(b.spikes, 1);
        } else {
            assert!(b.cells[0].last_spike.unwrap() > 180);
        }
    }
}
#[test]
fn bounded_homeostasis() {
    let mut a = pair();
    a.neurons[0].bias = 50.;
    a.neurons[0].homeostasis = Some(Homeostasis {
        target_hz: 10.,
        tau: 0.5,
        span: 0.4,
    });
    let (c, mut b) = setup(a);
    for _ in 0..5000 {
        c.dynamics(&mut b);
        assert!((0.6..=1.4).contains(&b.cells[0].threshold));
    }
    assert!(b.cells[0].threshold > 1.3);
}
#[test]
fn seeded_and_periodic_encoders() {
    for encoding in [
        Encoding::Poisson { hz: 50. },
        Encoding::Periodic { hz: 50. },
    ] {
        let mut a = pair();
        a.inputs.push(Input {
            target: NeuronId(0),
            receptor: None,
            encoding,
            baseline: 0.,
            gain: 100.,
        });
        a.outputs.push(Output {
            source: NeuronId(1),
            tau: 0.05,
            increment: 2.,
            emitter: None,
        });
        let (c, mut b) = setup(a);
        b.channels[0].signal = 1.;
        let mut copy = b.clone();
        for _ in 0..1000 {
            c.dynamics(&mut b);
            c.dynamics(&mut copy);
            assert_eq!(b.cells, copy.cells);
        }
        if matches!(encoding, Encoding::Periodic { .. }) {
            assert_eq!(b.spikes, 50);
        } else {
            assert!(b.spikes > 20 && b.spikes < 80);
        }
        fire(&mut b, 1);
        c.dynamics(&mut b);
        close(b.outputs[0], 1.);
        c.dynamics(&mut b);
        assert!(b.outputs[0] < 1.);
    }
}
fn timing(mode: Mode, offset: i32) -> (Circuit, Brain) {
    let mut a = pair();
    a.synapses[0].mode = mode;
    let (c, mut b) = setup(a);
    for i in 0..=30 {
        if i == 12 {
            fire(&mut b, 0);
        }
        if i == 15 + offset {
            fire(&mut b, 1);
        }
        c.dynamics(&mut b);
    }
    (c, b)
}
#[test]
fn stdp_uses_arrival_and_excludes_coincidence() {
    close(
        timing(Mode::Direct, 10).1.links[0].weight,
        1. + 0.1 * (-0.5f64).exp(),
    );
    close(
        timing(Mode::Direct, -10).1.links[0].weight,
        1. - 0.105 * (-0.5f64).exp(),
    );
    close(timing(Mode::Direct, 0).1.links[0].weight, 1.);
    close(timing(Mode::Disabled, 10).1.links[0].weight, 1.);
}
#[test]
fn eligibility_decays_without_modulation_and_modulates_either_way() {
    let (c, mut b) = timing(Mode::Modulated, 5);
    let before = b.links[0].eligibility;
    assert!(before > 0.);
    for _ in 0..1000 {
        c.dynamics(&mut b);
    }
    close(b.links[0].weight, 1.);
    close(b.links[0].eligibility, before / std::f64::consts::E);
    for sign in [-1., 1.] {
        let mut trial = b.clone();
        trial.modulation = sign;
        c.dynamics(&mut trial);
        assert!(trial.links[0].delta * sign > 0.);
    }
    assert!(timing(Mode::Modulated, -5).1.links[0].eligibility < 0.);
}
#[test]
fn polarity_and_bounds() {
    let mut a = pair();
    a.synapses[0].mode = Mode::Direct;
    a.synapses[0].polarity = Polarity::Inhibitory;
    assert!(a.validate(0.05, &Registry::standard()).is_err());
    for sign in [-1., 1.] {
        let (c, mut b) = timing(Mode::Modulated, 5);
        b.modulation = sign;
        b.links[0].eligibility = sign.abs() * 1e6;
        c.dynamics(&mut b);
        close(b.links[0].weight, if sign > 0. { 32. } else { 0. });
    }
}
