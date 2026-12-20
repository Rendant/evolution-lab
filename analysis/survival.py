"""Summarize paired survival runs exported by the Rust application."""
import argparse
import json
from pathlib import Path
from statistics import mean, stdev

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    trials = json.loads(args.report.read_text(encoding="utf-8"))["results"]["trials"]
    paired = {}
    for trial in trials:
        key = (trial["seed"], trial["learning"])
        if key in paired:
            raise ValueError("Duplicate seed and condition")
        paired[key] = trial["mean_age"]
    seeds = sorted({seed for seed, _ in paired})
    for enabled in (False, True):
        group = [o for t in trials if t["learning"] == enabled for o in t["organisms"]]
        print(f"learning={enabled} n={len(group)} alive={sum(o['alive'] for o in group)}")
        for name in ("age", "distance", "atp_used", "spikes", "absolute_weight_change"):
            print(f"  {name} mean={mean(o[name] for o in group):.5f}")
        for name in ("bites", "contacts", "eaten"):
            print(f"  {name} total={sum(o['events'][name] for o in group):.5f}")
    delta = [paired[s, True] - paired[s, False] for s in seeds]
    print(f"paired seeds={len(delta)} mean={mean(delta):.5f} sd={stdev(delta):.5f} se={stdev(delta)/len(delta)**0.5:.5f}")

if __name__ == "__main__":
    main()
