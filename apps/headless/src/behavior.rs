use crate::experiments::Experiment;
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use simulation_core::{
    biochemistry::*,
    body::Body,
    config::SimulationConfig,
    controllers::{Preset, reference},
    environment::*,
    neural::*,
    simulation::{Intervention::*, Simulation},
    world::{Edit, OrganismId, Position as P},
};
const ID: OrganismId = OrganismId(0);
const START: P = P { x: 10., y: 10. };

fn setup(seed: u64, kind: Preset) -> SimulationConfig {
    let body = Body::default();
    SimulationConfig {
        seed,
        population: 1,
        width: 32.,
        height: 24.,
        initial_food: 0,
        food_per_second: 0.,
        field: FieldConfig {
            cols: 32,
            rows: 24,
            ..Default::default()
        },
        neural: Some(reference(&body, kind)),
        body: Some(body),
        ..Default::default()
    }
}
fn start(c: SimulationConfig) -> Result<Simulation> {
    let mut s = Simulation::new(c)?;
    s.apply(ID, Move(START, 0.))?;
    Ok(s)
}
fn cell(s: &Simulation) -> &simulation_core::creature::Organism {
    &s.organisms()[0]
}
fn drive(s: &mut Simulation, k: usize, steps: u64) -> Result<()> {
    s.apply(
        ID,
        Neural(NeuralCommand::Stimulus(
            ChannelId(k),
            Pulse {
                value: 1.,
                remaining: steps,
            },
        )),
    )?;
    Ok(())
}
fn report(s: &Simulation, preset: Preset, data: Value) -> Value {
    let o = cell(s);
    json!({"architecture":format!("{preset:?}"),"config":s.config(),"commands":s.log(),"seconds":s.elapsed(),"position":o.position,"motion":o.motion,"action":o.action,"events":o.stats,
 "chemistry":o.chemicals,"integrity":o.integrity,"spikes":o.brain.spikes,"brain_atp":o.brain.total_atp,"measurement":data})
}
fn vision(seed: u64) -> Result<Vec<Value>> {
    let mut rows = vec![];
    for (distance, angle, rotation, block) in [
        (3., 0., 0., false),
        (8., 0., 0., false),
        (8., 0., 0., true),
        (6., -0.6, 0., false),
        (6., -0.6, 1., false),
        (6., 1.2, 0., false),
        (6., 1.5, 0., false),
    ] {
        let mut s = start(setup(seed, Preset::Visual))?;
        s.apply(ID, Move(START, rotation))?;
        let axis = P::axis(angle + rotation);
        s.edit(Edit::AddFood(
            START + axis * distance,
            1.,
            Composition::RICH,
        ))?;
        if block {
            s.edit(Edit::Obstacle(START + axis * 3., 1., [0, 0, 255], 0.))?;
        }
        s.step()?;
        let rays: Vec<_> = cell(&s).senses.readings[..9]
            .iter()
            .map(|r| r.values)
            .collect();
        s.advance(9)?;
        rows.push(report(&s,Preset::Visual,json!({"distance":distance,"angle":angle,"rotation":rotation,"blocked":block,"rays":rays,"omega":cell(&s).motion.omega})));
    }
    Ok(rows)
}
fn diffusion() -> Result<Vec<Value>> {
    let mut rows = vec![];
    for (n, dt) in [(21, 0.05), (41, 0.05), (41, 0.025)] {
        let cfg = FieldConfig {
            cols: n,
            rows: n,
            diffusion: [2., 2.],
            decay: [0., 0.5],
        };
        let mut field = Field::new(cfg, P::new(10., 10.))?;
        for k in 0..2 {
            field.deposit(P::new(5., 5.), k, 10.)?;
        }
        for _ in 0..(1. / dt) as usize {
            field.advance(dt)?;
        }
        let profile = (0..=10)
            .map(|i| field.sample(P::new(i as f64, 5.), 0))
            .collect::<Vec<_>>();
        let total = field.total(0);
        let decay = field.total(1);
        ensure!((total - 10.).abs() < 1e-9 && (decay - 10. * (-0.5f64).exp()).abs() < 1e-9);
        rows.push(json!({"grid":cfg,"dt":dt,"substeps":field.substeps(dt)?,"seconds":1.,"profile":profile,"total":total,"decayed":decay,"analytic_decay":10.*(-0.5f64).exp()}));
    }
    Ok(rows)
}
fn odor(seed: u64) -> Result<Vec<Value>> {
    let mut rows = vec![];
    let target = P::new(15., 7.);
    for enabled in [false, true] {
        let mut c = setup(seed, Preset::Odor);
        if !enabled {
            for i in [42, 43] {
                c.neural.as_mut().unwrap().inputs[i].gain = 0.;
            }
        }
        let mut s = start(c)?;
        s.edit(Edit::Source(Source {
            at: target,
            rates: [10., 0.],
        }))?;
        let mut trajectory = vec![];
        let mut closest = (target - START).length();
        for i in 1..=100 {
            s.step()?;
            let o = cell(&s);
            let distance = (target - o.position).length();
            closest = closest.min(distance);
            if i % 5 == 0 {
                trajectory.push(json!({"tick":i,"at":o.position,"distance":distance,"odor":[o.senses.readings[9].values[0],o.senses.readings[10].values[0]],"motor":o.action.actual}));
            }
        }
        rows.push(report(&s,Preset::Odor,json!({"enabled":enabled,"initial":(target-START).length(),"final":(target-cell(&s).position).length(),"minimum":closest,"trajectory":trajectory})));
    }
    Ok(rows)
}
fn movement(seed: u64) -> Result<Vec<Value>> {
    let mut rows = vec![];
    for (label, channels) in [
        ("straight", vec![0, 2]),
        ("reverse", vec![1, 3]),
        ("spin", vec![0, 3]),
        ("curve", vec![0]),
        ("depleted", vec![0, 2]),
    ] {
        let mut s = start(setup(seed, Preset::Motor))?;
        if label == "depleted" {
            for k in [NUTRIENT, GLUCOSE, ATP] {
                let v = cell(&s).chemicals.get(k)?;
                s.apply(ID, Remove(k, v))?;
            }
        }
        for k in channels {
            drive(&mut s, k, 1000)?;
        }
        s.advance(20)?;
        let active = cell(&s).motion;
        s.advance(40)?;
        rows.push(report(&s,Preset::Motor,json!({"case":label,"at_one_second":active,"after_coasting":cell(&s).motion.v.length()})));
    }
    Ok(rows)
}
fn feeding(seed: u64, toxic: bool) -> Result<Vec<Value>> {
    let mut rows = vec![];
    for control in [true, false] {
        let mut s = start(setup(seed, Preset::Feeding))?;
        if !toxic && control {
            s.apply(
                ID,
                Neural(NeuralCommand::DisableCell(
                    s.circuit().architecture().outputs[4].source,
                    true,
                )),
            )?;
        }
        let food = if toxic && !control {
            Composition::TOXIC
        } else {
            Composition::RICH
        };
        s.edit(Edit::AddFood(P::new(11., 10.), 18., food))?;
        let mut timeline = vec![];
        for i in 1..=200 {
            s.step()?;
            let o = cell(&s);
            if i % 20 == 0 {
                timeline.push(json!({"tick":i,"ingested":o.stats.eaten,"integrity":o.integrity,"signals":o.chemicals,"mouth":o.action.actual[2]}));
            }
        }
        rows.push(report(&s,Preset::Feeding,json!({"control":control,"remaining":s.food().first().map_or(0.,|f|f.remaining),"survived":cell(&s).alive(),"timeline":timeline})));
    }
    Ok(rows)
}

// The cue is a soluble flavor without nutrient or toxin. Only later bites can reinforce it.
fn cue(s: &mut Simulation, k: usize) -> Result<()> {
    let mut f = Composition::RICH;
    f.compounds = [0.; 4];
    f.compounds[k] = 1.;
    s.edit(Edit::AddFood(
        cell(s).position + P::axis(cell(s).motion.angle),
        1.,
        f,
    ))?;
    let id = s.food()[0].id;
    s.step()?;
    s.edit(Edit::RemoveFood(id))?;
    Ok(())
}
fn probe(s: &Simulation, novel: bool) -> Result<[u64; 2]> {
    let mut response = [0; 2];
    for k in 1..=2 {
        let mut test = Simulation::restore(s.checkpoint())?;
        if novel {
            test.apply(ID, Move(P::new(23., 16.), 1.4))?;
        }
        test.apply(ID, Neural(NeuralCommand::Learning(false)))?;
        let index = test.circuit().architecture().outputs[4].source.0;
        let before = cell(&test).brain.cells[index].spikes;
        cue(&mut test, k)?;
        test.advance(9)?;
        response[k - 1] = cell(&test).brain.cells[index].spikes - before;
    }
    Ok(response)
}
fn association(seed: u64, pairs: u64, novel: bool) -> Result<Vec<Value>> {
    let mut rows = vec![];
    for group in ["paired", "fixed", "no-modulation", "unpaired", "reversed"] {
        let mut c = setup(seed, Preset::Association);
        c.dt = 0.01;
        c.organism.nutrients = 0.;
        c.organism.glucose = 40.;
        c.organism.digestion = 4.;
        c.body.as_mut().unwrap().reward_rate = 6.;
        if group == "no-modulation" {
            for l in &mut c.neural.as_mut().unwrap().synapses {
                l.sensitivity = 0.;
            }
        }
        let mut s = start(c)?;
        if group == "fixed" {
            s.apply(ID, Neural(NeuralCommand::Learning(false)))?;
        }
        let initial = probe(&s, false)?;
        let mut timeline = vec![];
        for i in 0..pairs {
            let positive = i % 2 == 0;
            cue(
                &mut s,
                if positive != (group == "reversed") {
                    1
                } else {
                    2
                },
            )?;
            let wait = if group == "unpaired" { 150 } else { 0 };
            s.advance(wait)?;
            let mut food = Composition::RICH;
            food.compounds = if positive {
                [1., 0., 0., 0.]
            } else {
                [0., 0., 0., 0.45]
            };
            s.edit(Edit::AddFood(START + P::new(1., 0.), 0.4, food))?;
            let id = s.food()[0].id;
            drive(&mut s, 4, 100)?;
            s.advance(30)?;
            if !s.food().is_empty() {
                s.edit(Edit::RemoveFood(id))?;
            }
            timeline.push(json!({"tick":s.tick(),"meal":cell(&s).stats.eaten,"reward":cell(&s).chemicals.get(REWARD)?,"damage":cell(&s).chemicals.get(DAMAGE)?}));
            s.advance(469 - wait)?;
        }
        let weights = cell(&s).brain.links[6..]
            .iter()
            .map(|l| l.weight)
            .collect::<Vec<_>>();
        let trained = probe(&s, false)?;
        let test = probe(&s, novel)?;
        rows.push(report(&s,Preset::Association,json!({"group":group,"pairs":pairs,"initial":initial,"trained":trained,"probe":test,"novel":novel,"weights":weights,"timeline":timeline})));
    }
    Ok(rows)
}

fn survival(seed: u64, n: usize, ticks: u64, runs: usize) -> Result<Value> {
    ensure!(
        runs >= 2 && n > 0 && ticks > 0,
        "paired comparisons need >=2 seeds, population and ticks > 0"
    );
    let mut trials = vec![];
    let mut summary = vec![];
    let mut ages = vec![];
    for learning in [false, true] {
        let mut times = vec![];
        for i in 0..runs {
            let seed = seed.wrapping_add(i as u64);
            let mut s = Simulation::new(SimulationConfig {
                seed,
                population: n,
                initial_food: 40,
                food_per_second: 0.,
                ..Default::default()
            })?;
            if !learning {
                for j in 0..n {
                    s.apply(OrganismId(j), Neural(NeuralCommand::Learning(false)))?;
                }
            }
            s.advance(ticks)?;
            let population=s.organisms().iter().map(|o|{
 let change=o.brain.links.iter().zip(&s.circuit().architecture().synapses).map(|(l,d)|(l.weight-d.initial).abs()).sum::<f64>();
 json!({"id":o.id,"age":o.age,"alive":o.alive(),"distance":o.motion.travel,"events":o.stats,"atp_used":o.stats.sensory_atp+o.stats.motor_atp+o.brain.total_atp+o.stats.basal_atp,"integrity":o.integrity,"spikes":o.brain.spikes,"absolute_weight_change":change})
 }).collect::<Vec<_>>();
            let mean = s.organisms().iter().map(|o| o.age).sum::<f64>() / n as f64;
            times.push(mean);
            trials.push(json!({"config":s.config(),"architecture":"autonomous","learning":learning,"seed":seed,"mean_age":mean,"survivors":s.survivors(),"organisms":population}));
        }
        summary.push(stats(&times));
        ages.push(times);
    }
    let differences = ages[1]
        .iter()
        .zip(&ages[0])
        .map(|(a, b)| a - b)
        .collect::<Vec<_>>();
    Ok(
        json!({"runs_per_arm":runs,"ticks":ticks,"mean_age_off_on":summary,"paired_age_difference":stats(&differences),"trials":trials}),
    )
}
fn stats(data: &[f64]) -> Value {
    let n = data.len() as f64;
    let mean = data.iter().sum::<f64>() / n;
    let sd = (data.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.)).sqrt();
    json!({"n":data.len(),"mean":mean,"sd":sd,"se":sd/n.sqrt()})
}
pub fn run(
    e: Experiment,
    seed: u64,
    ticks: u64,
    pairs: u64,
    n: usize,
    runs: usize,
) -> Result<Value> {
    use Experiment::*;
    ensure!((1..=50).contains(&pairs), "pairs must be in 1..=50");
    let data = match e {
        Vision => Value::Array(vision(seed)?),
        Diffusion => Value::Array(diffusion()?),
        Odor => Value::Array(odor(seed)?),
        Motor => Value::Array(movement(seed)?),
        Feeding | ToxicFood => Value::Array(feeding(seed, matches!(e, ToxicFood))?),
        Association | Generalization => {
            Value::Array(association(seed, pairs, matches!(e, Generalization))?)
        }
        Survival => survival(seed, n, ticks, runs)?,
        _ => unreachable!(),
    };
    Ok(json!({"experiment":format!("{e:?}"),"seed":seed,"neural_dt":0.001,"results":data}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn location_transfer_and_negative_controls() {
        let rows = association(42, 8, true).unwrap();
        for row in &rows {
            let m = &row["measurement"];
            assert_eq!(m["initial"], json!([0, 0]));
            assert_eq!(m["probe"], m["trained"]);
            assert!((row["events"]["eaten"].as_f64().unwrap() - 3.2).abs() < 1e-9);
        }
        assert_eq!(rows[0]["measurement"]["probe"], json!([1, 0]));
        for row in &rows[1..4] {
            assert_eq!(row["measurement"]["probe"], json!([0, 0]));
        }
        assert_eq!(rows[4]["measurement"]["probe"], json!([0, 1]));
    }
    #[test]
    fn orientation_and_feeding_controls() {
        let rows = odor(42).unwrap();
        assert!(
            rows[1]["measurement"]["final"].as_f64().unwrap()
                < rows[0]["measurement"]["final"].as_f64().unwrap()
        );
        let rows = feeding(42, false).unwrap();
        assert_eq!(rows[0]["events"]["eaten"], 0.);
        assert!(rows[1]["events"]["reward_total"].as_f64().unwrap() > 0.);
    }
}
