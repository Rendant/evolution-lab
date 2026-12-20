//! Hand-wired instruments for controlled experiments, separate from random networks.
use crate::{body::Body, neural::*, sensory::Sense};
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preset {
    Motor,
    Visual,
    Odor,
    Feeding,
    Association,
}
pub fn reference(body: &Body, preset: Preset) -> NeuralArchitecture {
    let count = body
        .sensors
        .iter()
        .map(|s| s.input.0 + s.width())
        .max()
        .unwrap_or(6)
        .max(6);
    let mut a = NeuralArchitecture::single();
    a.neurons.clear();
    for i in 0..count {
        a.neurons.push(Neuron::new(i, Role::Input));
        a.inputs.push(Input {
            target: NeuronId(i),
            baseline: 0.,
            gain: if i < 6 { 4. } else { 0. },
            receptor: None,
            encoding: Encoding::Current,
        });
    }
    for i in 0..6 {
        a.neurons.push(Neuron::new(count + i, Role::Output));
        a.outputs.push(Output {
            source: NeuronId(count + i),
            tau: 0.04,
            increment: 0.4,
            emitter: None,
        });
        a.connect(i, count + i, 10.);
    }
    if matches!(preset, Preset::Odor | Preset::Visual) {
        for output in &mut a.outputs {
            output.tau = 0.12;
            output.increment = 0.04;
        }
    }
    for s in &body.sensors {
        let k = s.input.0;
        match (preset, s.kind) {
            (Preset::Visual, Sense::Ray { angle, .. }) => {
                a.inputs[k].gain = 4.;
                if angle <= 0. {
                    a.connect(k, count + 2, 4.);
                }
                if angle >= 0. {
                    a.connect(k, count, 4.);
                }
            }
            (Preset::Odor, Sense::Odor(0)) => {
                a.inputs[k].gain = 4.;
                a.connect(k, if s.offset.y < 0. { count + 2 } else { count }, 3.);
            }
            (Preset::Feeding, Sense::Taste(0)) => {
                a.inputs[k].gain = 4.;
                a.connect(k, count + 4, 9.);
            }
            (Preset::Association, Sense::Taste(1 | 2)) => {
                a.inputs[k].gain = 6.;
                let l = a.connect(k, count + 4, 0.35);
                l.mode = Mode::Modulated;
                l.max = 9.;
                l.min = 0.05;
            }
            _ => {}
        }
    }
    if preset == Preset::Association {
        a.learning.tau_e = 0.3;
        a.learning.rate = 250.;
    }
    a
}
