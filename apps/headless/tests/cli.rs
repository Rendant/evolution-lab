use serde_json::Value;
use std::{fs, process::Command};

#[test]
fn exports_experiment_and_rejects_invalid_timestep() {
    let exe = env!("CARGO_BIN_EXE_headless");
    let path = std::path::Path::new(exe)
        .with_file_name(format!("test-summary-{}.json", std::process::id()));
    let output = Command::new(exe)
        .args([
            "--seed",
            "7",
            "--ticks",
            "20",
            "--dt",
            "0.125",
            "--population",
            "3",
            "--output",
        ])
        .arg(&path)
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    let summary: Value = serde_json::from_slice(&output.stdout).unwrap();
    let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(summary, saved);
    assert_eq!(summary["seed"], 7);
    assert_eq!(summary["ticks"], 20);
    assert_eq!(summary["simulated_seconds"], 2.5);
    assert_eq!(summary["surviving_population"], 3);
    assert!(summary["average_concentrations"]["ATP"].as_f64().unwrap() > 0.0);
    assert!(
        !Command::new(exe)
            .args(["--dt", "NaN"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn continuation_matches_continuous_run() {
    let exe = env!("CARGO_BIN_EXE_headless");
    let file =
        std::path::Path::new(exe).with_file_name(format!("checkpoint-{}.json", std::process::id()));
    let run = |args: &[&str]| {
        let result = Command::new(exe).args(args).output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice::<Value>(&result.stdout).unwrap()
    };
    run(&[
        "--ticks",
        "5",
        "--population",
        "2",
        "--seed",
        "9",
        "--save",
        file.to_str().unwrap(),
    ]);
    let resumed = run(&["--ticks", "5", "--resume", file.to_str().unwrap()]);
    fs::remove_file(file).unwrap();
    let reference = run(&["--ticks", "10", "--population", "2", "--seed", "9"]);
    for key in [
        "seed",
        "ticks",
        "spikes",
        "average_concentrations",
        "neural_atp",
        "deaths",
    ] {
        assert_eq!(resumed[key], reference[key]);
    }
}
