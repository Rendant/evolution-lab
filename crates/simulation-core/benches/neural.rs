use simulation_core::{
    biochemistry::REWARD,
    config::SimulationConfig,
    neural::*,
    simulation::{Intervention, Simulation},
    world::OrganismId,
};
use std::{
    hint::black_box,
    mem::{size_of, size_of_val},
    time::Instant,
};

fn measure(n: usize, pop: usize, learning: bool, trace: bool) {
    let mut arch = examples::sparse(42, n);
    if !learning {
        for s in &mut arch.synapses {
            s.mode = Mode::Disabled;
        }
    }
    let config = SimulationConfig {
        population: pop,
        neural: Some(arch),
        initial_food: 0,
        food_per_second: 0.,
        ..Default::default()
    };
    let mut times = Vec::new();
    let mut transmissions = 0;
    let mut memory = 0;
    let ticks = if pop == 1 {
        400
    } else if pop == 100 {
        20
    } else {
        4
    };
    for _ in 0..5 {
        let mut s = Simulation::new(config.clone()).unwrap();
        let mut scope = trace.then(|| Scope::new(OrganismId(0), NeuronId(0), SynapseId(0)));
        let b = &s.organisms()[0].brain;
        memory = pop
            * (size_of_val(b)
                + size_of_val(b.cells.as_slice())
                + size_of_val(b.links.as_slice())
                + size_of_val(b.pulses.as_slice())
                + size_of_val(b.channels.as_slice())
                + size_of_val(b.outputs.as_slice()))
            + if trace {
                HISTORY * size_of::<Sample>()
            } else {
                0
            };
        for id in 0..pop {
            s.apply(OrganismId(id), Intervention::Inject(REWARD, 1.))
                .unwrap();
        }
        s.advance(1).unwrap();
        let sent = |s: &Simulation| {
            s.organisms()
                .iter()
                .map(|o| o.brain.transmissions)
                .sum::<u64>()
        };
        let before = sent(&s);
        let start = Instant::now();
        for _ in 0..ticks {
            s.step_observed(scope.as_mut()).unwrap();
        }
        times.push(start.elapsed().as_secs_f64());
        transmissions = sent(&s) - before;
        black_box(scope);
    }
    times.sort_by(f64::total_cmp);
    let sec = times[2];
    println!(
        "{n} {pop} {learning} {trace} {:.0} {:.3} {:.0} {memory}",
        (pop * ticks * 50) as f64 / sec,
        ticks as f64 * 0.05 / sec,
        transmissions as f64 / sec
    );
}
fn main() {
    println!("neurons population learning scope brain_steps/s sim_s/s transmissions/s state_bytes");
    for (n, p) in [(64, 1), (128, 1), (256, 1), (64, 100), (64, 1000)] {
        measure(n, p, true, false);
    }
    measure(64, 1, false, false);
    measure(64, 1, true, true);
}
