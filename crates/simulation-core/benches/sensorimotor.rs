use simulation_core::{
    config::SimulationConfig, environment::*, neural::examples, physics::*, sensory::vision,
    simulation::Simulation, world::Position as P,
};
use std::{hint::black_box, time::Instant};

fn time(count: usize, mut f: impl FnMut()) -> f64 {
    f();
    let mut samples = [0.; 5];
    for item in &mut samples {
        let start = Instant::now();
        for _ in 0..count {
            f();
        }
        *item = start.elapsed().as_secs_f64() / count as f64;
    }
    samples.sort_by(f64::total_cmp);
    samples[2]
}
fn main() {
    let mut field = Field::new(FieldConfig::default(), P::new(100., 75.)).unwrap();
    field.deposit(P::new(10., 10.), 0, 10.).unwrap();
    let dt = time(300, || field.advance(0.05).unwrap());
    let odor = time(200000, || {
        black_box(field.sample(black_box(P::new(12., 10.)), 0));
    });
    println!("field_us {:.3} odor_ns {:.3}", dt * 1e6, odor * 1e9);
    println!("N nearby_us 9rays_us physics_ms isolated_neural_ms world_ms sim_s/s");
    for n in [50, 100, 500, 1000] {
        let cfg = SimulationConfig {
            population: n,
            ..Default::default()
        };
        let mut world = Simulation::new(cfg.clone()).unwrap();
        let mut body = world.organisms().to_vec();
        let mut grid = Grid::default();
        let hull = world.config().body.as_ref().unwrap().hull;
        grid.bodies(cfg.size(), &hull, &body, &[]);
        let p = P::new(50., 37.);
        let query = time(5000, || {
            black_box(grid.nearby(p, 15.).count());
        });
        let near = grid.nearby(p, 15.).copied().collect::<Vec<_>>();
        let rays = time(2000, || {
            for j in 0..9 {
                black_box(vision(p, P::axis(j as f64 * 0.3), 15., 6., &near));
            }
        });
        for o in &mut body {
            o.motion.force = [0.5, 0.7];
        }
        let physics = time(10, || {
            integrate(&mut body, &[], &hull, cfg.size(), 0.05, &mut grid)
        });
        let mut isolated = Simulation::new(SimulationConfig {
            neural: Some(examples::sparse(42, 96)),
            ..cfg
        })
        .unwrap();
        let count = if n > 100 { 2 } else { 8 };
        let neural = time(count, || isolated.step().unwrap());
        let total = time(count, || world.step().unwrap());
        println!(
            "{n} {:.3} {:.3} {:.3} {:.3} {:.3} {:.3}",
            query * 1e6,
            rays * 1e6,
            physics * 1e3,
            neural * 1e3,
            total * 1e3,
            0.05 / total
        );
    }
}
