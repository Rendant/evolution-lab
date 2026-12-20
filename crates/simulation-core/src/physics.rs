use crate::{
    creature::Organism,
    environment::{Color, Rock},
    world::Position as P,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
impl P {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn axis(angle: f64) -> Self {
        Self {
            x: angle.cos(),
            y: angle.sin(),
        }
    }
    pub fn dot(self, b: Self) -> f64 {
        self.x * b.x + self.y * b.y
    }
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn rotate(self, a: f64) -> Self {
        let (s, c) = a.sin_cos();
        Self::new(c * self.x - s * self.y, s * self.x + c * self.y)
    }
    pub fn inside(self, size: P, r: f64) -> bool {
        (r..=size.x - r).contains(&self.x) && (r..=size.y - r).contains(&self.y)
    }
}
impl std::ops::Add for P {
    type Output = P;
    fn add(self, b: P) -> P {
        P::new(self.x + b.x, self.y + b.y)
    }
}
impl std::ops::Sub for P {
    type Output = P;
    fn sub(self, b: P) -> P {
        P::new(self.x - b.x, self.y - b.y)
    }
}
impl std::ops::Mul<f64> for P {
    type Output = P;
    fn mul(self, k: f64) -> P {
        P::new(self.x * k, self.y * k)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub angle: f64,
    pub v: P,
    pub omega: f64,
    pub force: [f64; 2],
    pub torque: f64,
    pub travel: f64,
    pub impact: f64,
    pub exposure: f64,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Hull {
    pub radius: f64,
    pub color: Color,
    pub linear_drag: f64,
    pub angular_drag: f64,
    pub separation: f64,
    pub injury_speed: f64,
    pub mouth: P,
    pub reach: f64,
}
impl Default for Hull {
    fn default() -> Self {
        Self {
            radius: 0.8,
            color: [77, 222, 192],
            linear_drag: 1.8,
            angular_drag: 5.,
            separation: 1.,
            injury_speed: 4.,
            mouth: P::new(0.85, 0.),
            reach: 0.65,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Cell(usize),
    Solid(usize),
    Pellet(usize),
}
#[derive(Clone, Copy, Debug)]
pub struct Disc {
    pub kind: Kind,
    pub at: P,
    pub radius: f64,
    pub color: Color,
}
impl Disc {
    pub fn overlaps(&self, p: P, r: f64) -> bool {
        self.at.touches(p, r + self.radius)
    }
    /// First entry along a unit direction. Inside an object the hit distance is zero.
    pub fn ray(self, origin: P, dir: P) -> Option<f64> {
        let d = self.at - origin;
        let proj = d.dot(dir);
        let c = d.dot(d) - self.radius * self.radius;
        if c <= 0. {
            return Some(0.);
        }
        let det = proj * proj - c;
        if proj < 0. || det < 0. {
            None
        } else {
            Some(proj - det.sqrt())
        }
    }
}
/// One entry per center. Expand the query by the largest indexed radius.
#[derive(Default)]
pub struct Grid {
    bins: Vec<Vec<Disc>>,
    cols: usize,
    rows: usize,
    width: f64,
    largest: f64,
}
impl Grid {
    pub fn reset(&mut self, size: P) {
        self.width = 6f64.max(size.x.max(size.y) / 128.);
        self.cols = (size.x / self.width).ceil() as usize;
        self.rows = (size.y / self.width).ceil() as usize;
        self.bins.resize_with(self.cols * self.rows, Vec::new);
        for bin in &mut self.bins {
            bin.clear();
        }
        self.largest = 0.;
    }
    fn index(&self, p: P) -> (usize, usize) {
        (
            ((p.x / self.width) as usize).min(self.cols - 1),
            ((p.y / self.width) as usize).min(self.rows - 1),
        )
    }
    pub fn insert(&mut self, d: Disc) {
        let (x, y) = self.index(d.at);
        self.largest = self.largest.max(d.radius);
        self.bins[y * self.cols + x].push(d);
    }
    pub fn nearby(&self, p: P, r: f64) -> impl Iterator<Item = &Disc> {
        let extent = P::new(1., 1.) * (r + self.largest);
        let (x0, y0) = self.index(p - extent);
        let (x1, y1) = self.index(p + extent);
        (y0..=y1)
            .flat_map(move |y| (x0..=x1).flat_map(move |x| self.bins[y * self.cols + x].iter()))
            .filter(move |d| d.overlaps(p, r))
    }
    pub fn bodies(&mut self, size: P, h: &Hull, org: &[Organism], rocks: &[Rock]) {
        self.reset(size);
        for (i, o) in org.iter().enumerate() {
            if o.alive() {
                self.insert(Disc {
                    at: o.position,
                    radius: h.radius,
                    color: h.color,
                    kind: Kind::Cell(i),
                });
            }
        }
        for (i, o) in rocks.iter().enumerate() {
            self.insert(Disc {
                at: o.at,
                radius: o.radius,
                color: o.color,
                kind: Kind::Solid(i),
            });
        }
    }
}

fn wall(o: &mut Organism, normal: P, depth: f64) {
    if depth >= 0. {
        o.position = o.position + normal * depth;
        let speed = (-o.motion.v.dot(normal)).max(0.);
        o.motion.impact = o.motion.impact.max(speed);
        o.motion.v = o.motion.v + normal * speed;
    }
}
fn pair(a: &mut Organism, b: &mut Organism, r: f64) {
    let d = a.position - b.position;
    let dist = d.length();
    let depth = 2. * r - dist;
    if depth < 0. {
        return;
    }
    let n = if dist > 0. {
        d * (1. / dist)
    } else {
        P::new(1., 0.)
    };
    let relative = (-(a.motion.v - b.motion.v).dot(n)).max(0.);
    let f = b.mass / (a.mass + b.mass);
    a.position = a.position + n * (depth * f);
    b.position = b.position - n * (depth * (1. - f));
    a.motion.v = a.motion.v + n * (relative * f);
    b.motion.v = b.motion.v - n * (relative * (1. - f));
    a.motion.impact = a.motion.impact.max(relative * f);
    b.motion.impact = b.motion.impact.max(relative * (1. - f));
}
pub fn integrate(
    org: &mut [Organism],
    rocks: &[Rock],
    h: &Hull,
    size: P,
    dt: f64,
    grid: &mut Grid,
) {
    let r = h.radius;
    let mut bound = 0f64;
    for o in org.iter_mut().filter(|o| o.alive()) {
        let m = &mut o.motion;
        m.impact = 0.;
        m.exposure = 0.;
        m.torque = (m.force[0] - m.force[1]) * h.separation * 0.5;
        bound = bound.max(m.v.length() + dt * (m.force[0] + m.force[1]).abs() / o.mass);
    }
    let steps = ((dt / 0.01).max(dt * bound * 4. / r).ceil() as usize).max(1);
    let t = dt / steps as f64;
    for _ in 0..steps {
        for o in org.iter_mut().filter(|o| o.alive()) {
            let m = &mut o.motion;
            m.omega = (m.omega + t * m.torque / (0.5 * o.mass * r * r)) / (1. + t * h.angular_drag);
            m.angle = (m.angle + t * m.omega).rem_euclid(TAU);
            m.v = (m.v + P::axis(m.angle) * (t * (m.force[0] + m.force[1]) / o.mass))
                * (1. / (1. + t * h.linear_drag));
            o.position = o.position + m.v * t;
            m.travel += m.v.length() * t;
        }
        for pass in 0..3 {
            grid.bodies(size, h, org, rocks);
            let mut overlap = false;
            for i in 0..org.len() {
                let (before, rest) = org.split_at_mut(i);
                let o = &mut rest[0];
                if !o.alive() {
                    continue;
                }
                for d in grid.nearby(o.position, r + 1e-8) {
                    match d.kind {
                        Kind::Cell(j) if j < i => {
                            if (o.position - before[j].position).length() < 2. * r {
                                pair(o, &mut before[j], r);
                                overlap = true;
                            }
                        }
                        Kind::Solid(j) => {
                            let delta = o.position - d.at;
                            let len = delta.length();
                            if pass == 0 && len <= r + d.radius + 1e-8 {
                                o.motion.exposure += rocks[j].hazard * t;
                            }
                            if len < r + d.radius {
                                wall(
                                    o,
                                    if len > 0. {
                                        delta * (1. / len)
                                    } else {
                                        P::new(1., 0.)
                                    },
                                    r + d.radius - len,
                                );
                                overlap = true;
                            }
                        }
                        _ => {}
                    }
                }
                let p = o.position;
                wall(o, P::new(1., 0.), r - p.x);
                wall(o, P::new(-1., 0.), p.x + r - size.x);
                wall(o, P::new(0., 1.), r - p.y);
                wall(o, P::new(0., -1.), p.y + r - size.y);
                o.position.x = o.position.x.clamp(r, size.x - r);
                o.position.y = o.position.y.clamp(r, size.y - r);
            }
            if !overlap {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::SimulationConfig, simulation::Simulation};
    #[test]
    fn coordinates_and_ray() {
        assert!((P::new(2., 0.).rotate(TAU / 4.) - P::new(0., 2.)).length() < 1e-12);
        let disc = Disc {
            at: P::new(4., 0.),
            radius: 1.,
            kind: Kind::Solid(0),
            color: [0; 3],
        };
        assert_eq!(disc.ray(P::default(), P::axis(0.)), Some(3.));
        assert_eq!(disc.ray(P::default(), P::axis(TAU / 4.)), None);
    }
    #[test]
    fn motion_contacts_and_step_refinement() {
        let s = Simulation::new(SimulationConfig {
            population: 2,
            ..Default::default()
        })
        .unwrap();
        let h = Hull::default();
        let size = P::new(30., 30.);
        let run = |force, dt: f64| {
            let mut o = s.organisms()[0].clone();
            o.position = P::new(5., 5.);
            o.motion = Motion {
                force,
                ..Default::default()
            };
            let mut grid = Grid::default();
            for _ in 0..(1. / dt) as usize {
                integrate(std::slice::from_mut(&mut o), &[], &h, size, dt, &mut grid);
            }
            o
        };
        let o = run([3., 3.], 0.05);
        assert!(o.position.x > 6.);
        assert_eq!(o.position.y, 5.);
        assert!((o.position.x - run([3., 3.], 0.005).position.x).abs() < 0.02);
        assert!(run([-3., -3.], 0.05).position.x < 5.);
        let turn = run([3., -3.], 0.05);
        assert_eq!(turn.position, P::new(5., 5.));
        assert!(turn.motion.omega > 0.);
        assert!(run([3., 0.], 0.05).position.y > 5.);
        let mut v = s.organisms().to_vec();
        v[0].position = P::new(2., 5.);
        v[1].position = P::new(2.5, 5.);
        integrate(&mut v, &[], &h, size, 0.01, &mut Grid::default());
        assert!((v[1].position - v[0].position).length() >= 1.59999);
        v[0].motion.v = P::new(-30., 0.);
        integrate(&mut v, &[], &h, size, 0.1, &mut Grid::default());
        assert!(v[0].position.x >= h.radius);
        let rock = Rock {
            id: 0,
            at: P::new(5., 5.),
            radius: 1.,
            color: [0; 3],
            hazard: 0.,
        };
        v[0].motion.v = P::new(150., 0.);
        integrate(&mut v[..1], &[rock], &h, size, 0.1, &mut Grid::default());
        assert!(v[0].position.x <= 3.20001 && v[0].motion.impact > 10.);
    }
}
