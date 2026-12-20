mod behavior;
mod experiments;
use anyhow::{Context, Result};
use clap::Parser;
use serde_json::{Value, json};
use simulation_core::{config::SimulationConfig, simulation::Simulation};
use std::{fs, path::PathBuf, time::Instant};

#[derive(Parser)]
#[command(about = "Run an Evolution Lab experiment and print its JSON summary")]
struct Args {
    /// Run a controlled experiment instead of the population.
    #[arg(long, value_enum)]
    experiment: Option<experiments::Experiment>,
    /// Additional wait after the spike pair protocol, in milliseconds.
    #[arg(long, default_value_t = 500)]
    delay_ms: u64,
    /// Number of conditioning trials.
    #[arg(long, default_value_t = 8)]
    pairs: u64,
    /// Paired seeds in the survival experiment.
    #[arg(long, default_value_t = 3)]
    runs: usize,
    #[arg(long,default_value_t=SimulationConfig::default().seed)]
    seed: u64,
    #[arg(long, default_value_t = 1000)]
    ticks: u64,
    #[arg(long,default_value_t=SimulationConfig::default().population)]
    population: usize,
    /// Simulation seconds per tick.
    #[arg(long,default_value_t=SimulationConfig::default().dt)]
    dt: f64,
    /// Save the population and all pending neural events after the run.
    #[arg(long, conflicts_with = "experiment")]
    save: Option<PathBuf>,
    /// Continue a population checkpoint for an additional --ticks steps.
    #[arg(long,conflicts_with_all=["experiment","seed","population","dt"])]
    resume: Option<PathBuf>,
    /// Save a copy of the JSON summary.
    #[arg(long)]
    output: Option<PathBuf>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let summary = if let Some(experiment) = args.experiment {
        experiments::run(
            experiment,
            args.seed,
            args.ticks,
            args.delay_ms,
            args.pairs,
            args.population,
            args.runs,
        )?
    } else {
        population(&args)?
    };
    let text = serde_json::to_string_pretty(&summary)?;
    println!("{text}");
    if let Some(path) = args.output {
        fs::write(&path, text).with_context(|| format!("Cannot write {}", path.display()))?;
    }
    Ok(())
}
fn population(args: &Args) -> Result<Value> {
    let mut sim = if let Some(path) = &args.resume {
        let data = fs::read(path).with_context(|| format!("Cannot read {}", path.display()))?;
        #[derive(serde::Deserialize)]
        struct Header {
            version: Option<u32>,
        }
        let header: Header = serde_json::from_slice(&data)?;
        anyhow::ensure!(
            header.version == Some(3),
            "Unsupported snapshot version, expected 3"
        );
        Simulation::restore(serde_json::from_slice(&data)?)?
    } else {
        Simulation::new(SimulationConfig {
            seed: args.seed,
            population: args.population,
            dt: args.dt,
            ..Default::default()
        })?
    };
    sim.set_paused(false);
    let start = Instant::now();
    sim.advance(args.ticks)?;
    let duration = start.elapsed().as_secs_f64();
    if let Some(path) = &args.save {
        anyhow::ensure!(
            args.output.as_ref() != Some(path),
            "Use different paths for summary and checkpoint"
        );
        fs::write(path, serde_json::to_vec(&sim.checkpoint())?)?;
    }
    let config = sim.config();
    let survivors = sim.survivors();
    let mut averages = serde_json::Map::new();
    for (i, chemical) in sim.registry().entries().iter().enumerate() {
        let sum: f64 = sim
            .organisms()
            .iter()
            .filter(|o| o.alive())
            .map(|o| o.chemicals.values()[i])
            .sum();
        let mean = if survivors == 0 {
            Value::Null
        } else {
            json!(sum / survivors as f64)
        };
        averages.insert(chemical.name.clone(), mean);
    }
    let summary = json!({
        "seed":config.seed,"ticks":sim.tick(),"executed_ticks":args.ticks,"dt":config.dt,"simulated_seconds":sim.elapsed(),
        "initial_population":config.population,"surviving_population":survivors,
        "deaths":config.population-survivors,"food":sim.food().len(),
        "average_concentrations":averages,
        "neural_dt":sim.circuit().architecture().dt,
        "neural_atp":sim.organisms().iter().map(|o|o.brain.total_atp).sum::<f64>(),
        "spikes":sim.organisms().iter().map(|o|o.brain.spikes).sum::<u64>(),
        "execution_seconds":duration,"ticks_per_second":(duration>0.0).then(||args.ticks as f64/duration)
    });
    Ok(summary)
}
