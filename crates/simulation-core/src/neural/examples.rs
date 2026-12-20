//! Small experimental circuits and a sparse seeded population architecture.
use super::*;
use crate::biochemistry::*;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
fn external(i: usize) -> Input {
    Input {
        target: NeuronId(i),
        receptor: None,
        encoding: Encoding::Current,
        baseline: 0.,
        gain: 100.,
    }
}
fn output(i: usize) -> Output {
    Output {
        source: NeuronId(i),
        tau: 0.05,
        increment: 0.5,
        emitter: None,
    }
}
pub fn chain() -> NeuralArchitecture {
    let mut a = NeuralArchitecture::single();
    a.neurons.push(Neuron::new(1, Role::Output));
    a.connect(0, 1, 24.).delay = 3;
    a.inputs.push(external(0));
    a.outputs.push(output(1));
    a
}
pub fn recurrent() -> NeuralArchitecture {
    let mut a = chain();
    a.connect(1, 0, 24.).delay = 4;
    a
}
pub fn balanced() -> NeuralArchitecture {
    let mut a = recurrent();
    a.neurons.push(Neuron::new(2, Role::Internal));
    a.connect(1, 2, 24.);
    a.connect(2, 0, 32.).polarity = Polarity::Inhibitory;
    a
}
pub fn association(mode: Mode) -> NeuralArchitecture {
    let mut a = chain();
    a.neurons.push(Neuron::new(2, Role::Input));
    a.inputs.push(external(2));
    let s = &mut a.synapses[0];
    s.initial = 0.4;
    s.max = 9.;
    s.mode = mode;
    a.connect(2, 1, 24.);
    a.learning.rate = 12.;
    a
}
pub fn sparse(seed: u64, count: usize) -> NeuralArchitecture {
    assert!(count >= 10);
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut a = NeuralArchitecture::single();
    a.neurons.clear();
    for i in 0..count {
        let mut n = Neuron::new(
            i,
            if i < 6 {
                Role::Input
            } else if i >= count - 2 {
                Role::Output
            } else {
                Role::Internal
            },
        );
        n.bias = rng.random_range(0.15..1.06);
        n.homeostasis = Some(Homeostasis {
            target_hz: rng.random_range(6.0..20.),
            tau: 3.,
            span: 0.25,
        });
        a.neurons.push(n);
        for j in 0..3 {
            let to = if j == 0 {
                (i + 1) % count
            } else {
                rng.random_range(0..count)
            };
            let s = a.connect(i, to, rng.random_range(0.3..2.4));
            s.delay = rng.random_range(1..=8);
            s.max = 4.;
            if i % 5 == 4 {
                s.polarity = Polarity::Inhibitory;
            } else if j == 0 {
                s.mode = Mode::Modulated;
            }
        }
    }
    for (i, chemical) in [HUNGER, STRESS, DAMAGE, ATP, NUTRIENT]
        .into_iter()
        .enumerate()
    {
        a.inputs.push(Input {
            target: NeuronId(i),
            receptor: Some(Receptor {
                chemical,
                half_saturation: 1.,
            }),
            encoding: if i == 4 {
                Encoding::Poisson { hz: 35. }
            } else {
                Encoding::Current
            },
            baseline: 0.,
            gain: if i == 4 { 35. } else { 1.5 },
        });
    }
    a.inputs.push(external(5));
    a.outputs = vec![output(count - 2), output(count - 1)];
    a.outputs[1].emitter = Some(Emitter {
        chemical: STRESS,
        max_rate: 0.1,
    });
    a
}
