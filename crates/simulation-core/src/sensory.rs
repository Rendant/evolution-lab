use crate::{
    Result,
    biochemistry::*,
    creature::Organism,
    environment::*,
    neural::ChannelId,
    physics::*,
    world::{Food, Position as P},
};
use rand::RngExt;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Sense {
    Ray { angle: f64, range: f64 },
    Odor(usize),
    Touch { angle: f64, width: f64 },
    Taste(usize),
    Forward,
    Spin,
    Activation(usize),
    Internal(ChemicalId),
    Demand,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sensor {
    pub id: usize,
    pub kind: Sense,
    pub offset: P,
    pub half: f64,
    pub every: u32,
    pub noise: f64,
    pub atp: f64,
    pub input: ChannelId,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub origin: P,
    pub end: P,
    pub hidden: Option<P>,
    pub values: [f64; 4],
    pub raw: f64,
    pub tick: u64,
    pub powered: bool,
}
impl Sensor {
    pub fn width(&self) -> usize {
        if matches!(self.kind, Sense::Ray { .. }) {
            4
        } else {
            1
        }
    }
    pub fn valid(&self) -> bool {
        let pos = |v: f64| (1e-6..=1000.).contains(&v);
        self.offset.length() <= 10.
            && self.every > 0
            && pos(self.half)
            && pos(self.atp)
            && (0.0..=1.).contains(&self.noise)
            && match self.kind {
                Sense::Ray { angle, range } => angle.is_finite() && pos(range),
                Sense::Odor(k) => k < 2,
                Sense::Taste(k) | Sense::Activation(k) => k < 4,
                Sense::Internal(k) => k.0 < 13,
                Sense::Touch { angle, width } => angle.is_finite() && pos(width) && width <= TAU,
                _ => true,
            }
    }
}
pub fn suite(rays: usize, fov: f64, h: &Hull) -> Vec<Sensor> {
    let mut list = vec![];
    let mut channel = 6;
    let mut add = |kind, offset, half, every| {
        let sensor = Sensor {
            id: list.len(),
            kind,
            offset,
            half,
            every,
            noise: 0.,
            atp: 0.00001,
            input: ChannelId(channel),
        };
        channel += sensor.width();
        list.push(sensor);
    };
    for i in 0..rays {
        let angle = if rays == 1 {
            0.
        } else {
            (i as f64 / (rays - 1) as f64 - 0.5) * fov
        };
        add(Sense::Ray { angle, range: 15. }, P::default(), 6., 2);
    }
    for k in 0..2 {
        for side in [-1., 1.] {
            add(Sense::Odor(k), P::new(0.6, side * 0.65), 0.1, 1);
        }
    }
    for i in 0..6 {
        add(
            Sense::Touch {
                angle: i as f64 * TAU / 6.,
                width: TAU / 6.,
            },
            P::default(),
            1.,
            1,
        );
    }
    for k in 0..4 {
        add(Sense::Taste(k), h.mouth, 0.2, 1);
    }
    for kind in [
        Sense::Forward,
        Sense::Spin,
        Sense::Activation(0),
        Sense::Activation(1),
        Sense::Activation(2),
        Sense::Internal(TOXIN),
        Sense::Demand,
    ] {
        add(kind, P::default(), 1., 1);
    }
    list
}
pub fn vision(origin: P, direction: P, range: f64, half: f64, objects: &[Disc]) -> Reading {
    let mut hit = range;
    let mut next = None;
    let mut color = None;
    for &d in objects {
        if let Some(t) = d.ray(origin, direction)
            && t <= range
        {
            if t <= hit {
                if color.is_some() {
                    next = Some(hit);
                }
                hit = t;
                color = Some(d.color);
            } else if next.is_none_or(|x| t < x) {
                next = Some(t);
            }
        }
    }
    let mut values = [0.; 4];
    if let Some(rgb) = color {
        let intensity = 1. / (1. + (hit / half).powi(2));
        values[0] = intensity;
        for i in 0..3 {
            values[i + 1] = intensity * f64::from(rgb[i]) / 255.;
        }
    }
    Reading {
        origin,
        end: origin + direction * hit,
        hidden: next.map(|t| origin + direction * t),
        values,
        raw: hit,
        ..Default::default()
    }
}
pub struct Scene<'a> {
    pub size: P,
    pub field: &'a Field,
    pub food: &'a [Food],
    pub grid: &'a Grid,
    pub registry: &'a Registry,
}
pub fn touch(at: P, angle: f64, width: f64, r: f64, size: P, objects: &[Disc]) -> f64 {
    let sector = |a: f64| ((a - angle + PI).rem_euclid(TAU) - PI).abs() <= width * 0.5 + 1e-9;
    let wall = [
        (at.x, PI),
        (at.y, -PI / 2.),
        (size.x - at.x, 0.),
        (size.y - at.y, PI / 2.),
    ]
    .into_iter()
    .any(|(gap, a)| gap <= r + 1e-7 && sector(a));
    f64::from(
        wall || objects.iter().any(|d| {
            let v = d.at - at;
            d.overlaps(at, r + 1e-7) && sector(v.y.atan2(v.x))
        }),
    )
}
pub fn sample(
    o: &mut Organism,
    b: &crate::body::Body,
    scene: &Scene,
    tick: u64,
    near: &mut Vec<Disc>,
) -> Result<()> {
    let pos = o.position;
    let angle = o.motion.angle;
    let reach = b
        .sensors
        .iter()
        .map(|s| {
            s.offset.length()
                + match s.kind {
                    Sense::Ray { range, .. } => range,
                    _ => b.hull.reach + b.hull.radius,
                }
        })
        .fold(0., f64::max);
    near.clear();
    near.extend(
        scene
            .grid
            .nearby(pos, reach)
            .filter(|d| d.kind != Kind::Cell(o.id.0))
            .copied(),
    );
    o.senses.cost = 0.;
    for (s, r) in b.sensors.iter().zip(&mut o.senses.readings) {
        if !tick.is_multiple_of(s.every as u64) {
            continue;
        }
        let origin = pos + s.offset.rotate(angle);
        *r = Reading {
            origin,
            end: origin,
            ..Default::default()
        };
        if o.chemicals.get(ATP)? >= s.atp {
            o.chemicals.pay_atp(scene.registry, s.atp)?;
            o.senses.cost += s.atp;
            let response = |v| {
                Receptor {
                    chemical: NUTRIENT,
                    half_saturation: s.half,
                }
                .response(v)
            };
            let signed = |v: f64| 0.5 + 0.5 * (v / s.half).tanh();
            let x = match s.kind {
                Sense::Ray { angle: a, range } => {
                    *r = vision(origin, P::axis(angle + a), range, s.half, near);
                    r.values[0]
                }
                Sense::Odor(k) => {
                    r.raw = scene.field.sample(origin, k);
                    response(r.raw)?
                }
                Sense::Taste(k) => {
                    for d in near.iter() {
                        if let Kind::Pellet(i) = d.kind
                            && d.overlaps(origin, b.hull.reach)
                        {
                            r.raw += scene.food[i].composition.compounds[k];
                        }
                    }
                    response(r.raw)?
                }
                Sense::Touch { angle: a, width } => {
                    touch(origin, angle + a, width, b.hull.radius, scene.size, near)
                }
                Sense::Forward => signed(o.motion.v.dot(P::axis(angle))),
                Sense::Spin => signed(o.motion.omega),
                Sense::Activation(k) => {
                    if k < 2 {
                        signed(o.action.actual[k])
                    } else {
                        o.action.actual[k]
                    }
                }
                Sense::Internal(id) => response(o.chemicals.get(id)?)?,
                Sense::Demand => response(o.basal_demand)?,
            };
            r.values[0] = x;
            r.powered = true;
            if s.noise > 0. {
                for v in &mut r.values[..s.width()] {
                    *v = (*v + o.senses.rng.random_range(-s.noise..=s.noise)).clamp(0., 1.);
                }
            }
        }
        r.tick = tick;
        for k in 0..s.width() {
            o.brain.channels[s.input.0 + k].signal = r.values[k];
        }
    }
    Ok(())
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Senses {
    pub readings: Vec<Reading>,
    pub cost: f64,
    pub rng: rand_chacha::ChaCha8Rng,
}
impl Senses {
    pub fn new(count: usize, seed: u64) -> Self {
        use rand::SeedableRng;
        Self {
            readings: vec![Reading::default(); count],
            cost: 0.,
            rng: rand_chacha::ChaCha8Rng::seed_from_u64(seed ^ 0xa8725461),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optics_occlusion_and_orientation() {
        let disc = |x, color| Disc {
            at: P::new(x, 0.),
            radius: 1.,
            color,
            kind: Kind::Solid(0),
        };
        let red = disc(4., [255, 0, 0]);
        let green = disc(7., [0, 255, 0]);
        let see = |angle, objects: &[Disc]| vision(P::default(), P::axis(angle), 10., 3., objects);
        let r = see(0., &[green, red]);
        assert_eq!(r.values, [0.5, 0.5, 0., 0.]);
        assert_eq!(r.hidden, Some(P::new(6., 0.)));
        assert!(see(0., &[green]).values[2] < 0.5);
        assert_eq!(see(PI / 2., &[red]).values, [0.; 4]);
        let s = suite(9, PI, &Hull::default());
        assert!(matches!(s[0].kind,Sense::Ray{angle,..}if angle== -PI/2.));
        assert!(matches!(s[8].kind,Sense::Ray{angle,..}if angle==PI/2.));
        assert_eq!(touch(P::new(1., 2.), PI, 1., 1., P::new(9., 9.), &[]), 1.);
        assert_eq!(touch(P::new(1., 2.), 0., 1., 1., P::new(9., 9.), &[]), 0.);
    }
}
