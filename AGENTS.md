# Evolution Lab — Development Guidelines

## Project goal

Build a biologically inspired artificial life simulation featuring emergent behavior, digital genetics, artificial biochemistry, adaptive neural networks, and natural selection.

## Architecture

- Use Rust stable and Cargo Workspace.
- Keep simulation-core independent of rendering and UI.
- Use Bevy for visualization and application infrastructure.
- Use egui for scientific inspection tools.
- Support interactive and headless simulation modes.
- Use CPU computation first and introduce GPU acceleration only after profiling.

## Simulation principles

- Use a fixed simulation timestep independent of rendering FPS.
- Support deterministic random seeds for reproducible experiments.
- Avoid hardcoded high-level creature behavior.
- Behavior should emerge from sensory input, physiology, neural activity, and learning.
- Separate inherited genetic information from acquired neural states.
- Every biological advantage should have an associated resource or energy cost.
- Prevent negative concentrations, numerical instability, NaN, and infinite values.

## Code quality

- Prefer data-oriented design and composition.
- Avoid unnecessary allocations in simulation loops.
- Avoid premature optimization.
- Document mathematical models and measurement units.
- Write unit tests for genetic inheritance, chemical reactions, neural plasticity, and energy conservation.
- Use benchmarks for performance-critical systems.
- Do not introduce dependencies without justification.

## Development workflow

After every significant change, run:

- cargo fmt --all
- cargo check --workspace
- cargo clippy --workspace --all-targets
- cargo test --workspace

Keep documentation synchronized with implementation.

Do not implement unrelated future features before completing the current development milestone.