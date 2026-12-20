use anyhow::{Result, ensure};
use clap::ValueEnum;
use serde_json::{Value, json};
use simulation_core::{
    biochemistry::*,
    config::SimulationConfig,
    neural::*,
    simulation::{Intervention, Simulation},
    world::OrganismId,
};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Experiment {
    LifResponse,
    Transmission,
    StdpWindow,
    DelayedReward,
    Conditioning,
    NeuralStarvation,
    NeuralStability,
    Vision,
    Diffusion,
    Odor,
    Motor,
    Feeding,
    ToxicFood,
    Association,
    Generalization,
    Survival,
}
const ID: OrganismId = OrganismId(0);

fn trial(seed: u64, a: NeuralArchitecture) -> Result<Simulation> {
    Ok(Simulation::new(SimulationConfig {
        seed,
        dt: a.dt,
        population: 1,
        initial_food: 0,
        food_per_second: 0.,
        neural: Some(a),
        ..Default::default()
    })?)
}
fn brain(s: &Simulation) -> &Brain {
    &s.organisms()[0].brain
}
fn pulse(s: &mut Simulation, i: usize) -> Result<()> {
    s.apply(
        ID,
        Intervention::Neural(NeuralCommand::Stimulus(
            ChannelId(i),
            Pulse {
                value: 1.,
                remaining: 1,
            },
        )),
    )?;
    Ok(())
}
fn report(s: &Simulation, measurement: Value) -> Value {
    let b = brain(s);
    let a = s.circuit().architecture();
    json!({"config":s.config(),"commands":s.log(),"weight_updates":b.updates,"seconds":s.elapsed(),"steps":b.steps,"spikes":b.spikes,"mean_hz":b.spikes as f64/(s.elapsed()*b.cells.len() as f64),
 "cell_spikes":b.cells.iter().map(|n|n.spikes).collect::<Vec<_>>(),
 "atp":b.total_atp,"transmissions":b.transmissions,
 "initial_weights":a.synapses.iter().map(|l|l.initial).collect::<Vec<_>>(),
 "final_weights":b.links.iter().map(|l|l.weight).collect::<Vec<_>>(),
 "measurement":measurement})
}
fn lif(seed: u64) -> Result<Vec<Value>> {
    let mut rows = vec![];
    for current in [0.5, 1., 1.2, 1.5, 2., 3.] {
        let mut a = NeuralArchitecture::single();
        let n = &mut a.neurons[0];
        n.bias = current;
        let limit = n.rest + n.resistance * current;
        let expected = if limit > n.threshold {
            1. / (n.refractory + n.tau * ((limit - n.reset) / (limit - n.threshold)).ln())
        } else {
            0.
        };
        let mut s = trial(seed, a)?;
        s.advance(2000)?;
        rows.push(report(&s,json!({"current":current,"analytical_hz":expected,"observed_hz":brain(&s).spikes as f64/2.})));
    }
    Ok(rows)
}
fn transmission(seed: u64) -> Result<Vec<Value>> {
    let mut rows = vec![];
    for sign in [Polarity::Excitatory, Polarity::Inhibitory] {
        let mut a = examples::chain();
        a.synapses[0].polarity = sign;
        a.synapses[0].initial = 1.;
        let mut s = trial(seed, a)?;
        pulse(&mut s, 0)?;
        let mut arrival = None;
        let mut response = 0.;
        for _ in 0..10 {
            s.step()?;
            if brain(&s).links[0].arrived {
                arrival = Some(s.tick());
                response = brain(&s).cells[1].voltage;
            }
        }
        ensure!(
            arrival == Some(4)
                && (response > 0.) == (sign == Polarity::Excitatory)
                && response != 0.
        );
        rows.push(report(&s,json!({"polarity":format!("{sign:?}"),"source_step":1,"arrival_step":arrival,"voltage":response})));
    }
    Ok(rows)
}
fn timed(seed: u64, mode: Mode, offset: i32) -> Result<Simulation> {
    let mut a = examples::association(mode);
    a.learning.rate = 1.;
    let mut s = trial(seed, a)?;
    for i in 0..=110 {
        if i == 50 {
            pulse(&mut s, 0)?;
        }
        if i == 53 + offset {
            s.apply(
                ID,
                Intervention::Neural(NeuralCommand::Current(
                    NeuronId(1),
                    Pulse {
                        value: 100.,
                        remaining: 1,
                    },
                )),
            )?;
        }
        s.step()?;
    }
    Ok(s)
}
fn window(seed: u64) -> Result<Vec<Value>> {
    let mut rows = vec![];
    for dt in [-50, -20, -10, -5, 0, 5, 10, 20, 50] {
        let s = timed(seed, Mode::Direct, dt)?;
        rows.push(report(
            &s,
            json!({"post_minus_arrival_ms":dt,"delta":brain(&s).links[0].weight-0.4}),
        ));
    }
    Ok(rows)
}
fn delayed(seed: u64, delay: u64) -> Result<Vec<Value>> {
    let mut rows = vec![];
    for wait in [0, delay, delay * 2] {
        for chemical in [Some(REWARD), Some(DAMAGE), None] {
            let mut s = timed(seed, Mode::Modulated, 10)?;
            s.advance(wait)?;
            let eligibility = brain(&s).links[0].eligibility;
            let time = s.elapsed();
            if let Some(id) = chemical {
                s.apply(ID, Intervention::Inject(id, 2.))?;
            }
            s.advance(200)?;
            rows.push(report(&s,json!({"delay_after_pair_protocol_ms":wait,"onset_seconds":time,"signal":match chemical {Some(REWARD)=>"reward",Some(_)=>"damage",None=>"control"},"eligibility":eligibility,"delta":brain(&s).links[0].weight-0.4})));
        }
    }
    Ok(rows)
}
fn response(s: &mut Simulation) -> Result<u64> {
    let n = brain(s).cells[1].spikes;
    pulse(s, 0)?;
    s.advance(100)?;
    Ok(brain(s).cells[1].spikes - n)
}
fn conditioning(seed: u64, pairs: u64) -> Result<Vec<Value>> {
    let mut rows = vec![];
    for reinforced in [false, true] {
        let mut s = trial(seed, examples::association(Mode::Modulated))?;
        let before = response(&mut s)?;
        s.advance(500)?;
        let mut onsets = vec![];
        for _ in 0..pairs {
            pulse(&mut s, 0)?;
            s.advance(10)?;
            pulse(&mut s, 1)?;
            s.advance(40)?;
            if reinforced {
                onsets.push(s.elapsed());
                s.apply(ID, Intervention::Inject(REWARD, 4.))?;
            }
            s.advance(400)?;
            if reinforced {
                let remaining = s.organisms()[0].chemicals.get(REWARD)?;
                s.apply(ID, Intervention::Remove(REWARD, remaining))?;
            }
            s.advance(150)?;
        }
        s.advance(1000)?;
        let after = response(&mut s)?;
        rows.push(report(&s,json!({"reinforced":reinforced,"before_spikes":before,"after_spikes":after,"readout":brain(&s).outputs[0],"reward_times":onsets,"pairs":pairs,"probe_ms":100})));
    }
    Ok(rows)
}
fn deprivation(seed: u64) -> Result<Vec<Value>> {
    let mut rows = vec![];
    for depleted in [false, true] {
        let mut a = NeuralArchitecture::single();
        a.neurons[0].bias = 2.;
        let mut s = trial(seed, a)?;
        if depleted {
            for id in [NUTRIENT, GLUCOSE, ATP] {
                let amount = s.organisms()[0].chemicals.get(id)?;
                s.apply(ID, Intervention::Remove(id, amount))?;
            }
        }
        s.advance(5000)?;
        rows.push(report(&s,json!({"depleted":depleted,"suppressed":brain(&s).suppressed,"integrity":s.organisms()[0].integrity,"remaining_atp":s.organisms()[0].chemicals.get(ATP)?})));
    }
    Ok(rows)
}
fn stability(seed: u64, ticks: u64) -> Result<Vec<Value>> {
    ensure!(ticks > 0, "stability needs at least one world tick");
    let mut rows = vec![];
    for (name, a) in [
        ("sparse", examples::sparse(seed, 64)),
        ("recurrent", examples::recurrent()),
        ("balanced", examples::balanced()),
    ] {
        let mut s = Simulation::new(SimulationConfig {
            population: 1,
            seed,
            neural: Some(a),
            initial_food: 0,
            food_per_second: 0.,
            ..Default::default()
        })?;
        let mut scope = Scope::new(ID, NeuronId(0), SynapseId(0));
        if name != "sparse" {
            pulse(&mut s, 0)?;
        }
        let mut peak = 0f64;
        for _ in 0..ticks {
            s.step_observed(Some(&mut scope))?;
            let b = brain(&s);
            for n in &b.cells {
                ensure!(
                    [n.voltage, n.threshold, n.hz, n.current]
                        .iter()
                        .all(|x| x.is_finite()),
                    "invalid cell"
                );
                peak = peak.max(n.hz);
            }
            for (l, d) in b.links.iter().zip(&s.circuit().architecture().synapses) {
                ensure!(
                    (d.min..=d.max).contains(&l.weight)
                        && [l.pre, l.post, l.current, l.eligibility]
                            .iter()
                            .all(|x| x.is_finite()),
                    "invalid synapse"
                );
            }
            ensure!(scope.history.len() <= HISTORY);
        }
        rows.push(report(&s,json!({"network":name,"peak_filtered_hz":peak,"above_300_hz":peak>300.,"samples":scope.history.len(),"survived":s.survivors()==1,"suppressed":brain(&s).suppressed})));
    }
    Ok(rows)
}
pub fn run(
    experiment: Experiment,
    seed: u64,
    ticks: u64,
    delay: u64,
    pairs: u64,
    n: usize,
    runs: usize,
) -> Result<Value> {
    ensure!(
        delay <= 30_000 && (1..=50).contains(&pairs),
        "delay must be <= 30000 ms and pairs in 1..=50"
    );
    let rows = match experiment {
        Experiment::LifResponse => lif(seed),
        Experiment::Transmission => transmission(seed),
        Experiment::StdpWindow => window(seed),
        Experiment::DelayedReward => delayed(seed, delay),
        Experiment::Conditioning => conditioning(seed, pairs),
        Experiment::NeuralStarvation => deprivation(seed),
        Experiment::NeuralStability => stability(seed, ticks),
        _ => return crate::behavior::run(experiment, seed, ticks, pairs, n, runs),
    }?;
    Ok(
        json!({"experiment":experiment.to_possible_value().unwrap().get_name(),"seed":seed,"neural_dt":0.001,"world_dt":if matches!(experiment,Experiment::NeuralStability){0.05}else{0.001},"trials":rows}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conditioning_requires_reinforcement() {
        let rows = conditioning(42, 8).unwrap();
        let m = &rows[1]["measurement"];
        let control = &rows[0]["measurement"];

        assert_eq!(control["after_spikes"], 0);
        assert_eq!(m["before_spikes"], 0);
        assert!(m["after_spikes"].as_u64().unwrap() > 0);
    }
    #[test]
    fn biochemical_sign_and_delay() {
        let r = delayed(42, 500).unwrap();
        let d = |i: usize| r[i]["measurement"]["delta"].as_f64().unwrap();
        assert!(d(0) > d(3) && d(3) > d(6) && d(6) > 0.);
        assert!(d(1) < 0.);
        assert_eq!(d(2), 0.);
    }
}
