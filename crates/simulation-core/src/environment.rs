use crate::world::Position;
use serde::{Deserialize, Serialize};
pub type Color = [u8; 3];
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rock {
    pub id: u64,
    pub at: Position,
    pub radius: f64,
    pub color: Color,
    pub hazard: f64,
}
use crate::{Error, Result};
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Composition {
    pub compounds: [f64; 4],
    pub color: Color,
    pub odor: [f64; 2],
}
impl Composition {
    pub const RICH: Self = Self {
        compounds: [1., 0.3, 0., 0.],
        color: [249, 195, 93],
        odor: [1., 0.],
    };
    pub const LEAN: Self = Self {
        compounds: [0.2, 0., 0.4, 0.],
        color: [121, 208, 94],
        odor: [0.5, 0.],
    };
    pub const TOXIC: Self = Self {
        compounds: [0.4, 0., 0.3, 0.8],
        color: [244, 115, 128],
        odor: [0.5, 1.],
    };
    pub fn valid(&self) -> bool {
        self.compounds
            .iter()
            .chain(&self.odor)
            .all(|x| (0.0..=100.).contains(x))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub at: Position,
    pub rates: [f64; 2],
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FieldConfig {
    pub cols: usize,
    pub rows: usize,
    pub diffusion: [f64; 2],
    pub decay: [f64; 2],
}
impl Default for FieldConfig {
    fn default() -> Self {
        Self {
            cols: 80,
            rows: 60,
            diffusion: [4., 2.],
            decay: [0.16, 0.28],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Field {
    cfg: FieldConfig,
    spacing: Position,
    values: Vec<[f64; 2]>,
    #[serde(skip)]
    scratch: Vec<[f64; 2]>,
}
impl Field {
    pub fn new(cfg: FieldConfig, size: Position) -> Result<Self> {
        if !(2..=1024).contains(&cfg.cols)
            || !(2..=1024).contains(&cfg.rows)
            || !cfg
                .diffusion
                .iter()
                .chain(&cfg.decay)
                .all(|x| (0.0..=1000.).contains(x))
            || ![size.x, size.y].iter().all(|x| (0.01..=1e6).contains(x))
        {
            return Err(Error::Invalid("field dimensions or coefficients"));
        }
        let spacing = Position::new(size.x / cfg.cols as f64, size.y / cfg.rows as f64);
        Ok(Self {
            cfg,
            spacing,
            values: vec![[0.; 2]; cfg.cols * cfg.rows],
            scratch: Vec::new(),
        })
    }
    pub fn cells(&self) -> &[[f64; 2]] {
        &self.values
    }
    pub fn total(&self, k: usize) -> f64 {
        self.values.iter().map(|v| v[k]).sum::<f64>() * self.spacing.x * self.spacing.y
    }
    fn stencil(&self, p: Position) -> [(usize, f64); 4] {
        let w = self.cfg.cols;
        let h = self.cfg.rows;
        let x = (p.x / self.spacing.x - 0.5).clamp(0., (w - 1) as f64);
        let y = (p.y / self.spacing.y - 0.5).clamp(0., (h - 1) as f64);
        let i = (x as usize).min(w - 2);
        let j = (y as usize).min(h - 2);
        let k = i + j * w;
        let u = x - i as f64;
        let v = y - j as f64;
        [
            (k, (1. - u) * (1. - v)),
            (k + 1, u * (1. - v)),
            (k + w, (1. - u) * v),
            (k + w + 1, u * v),
        ]
    }
    pub fn sample(&self, p: Position, k: usize) -> f64 {
        self.stencil(p)
            .into_iter()
            .map(|(i, t)| self.values[i][k] * t)
            .sum()
    }
    pub fn deposit(&mut self, p: Position, k: usize, amount: f64) -> Result<()> {
        if k >= 2 || !p.x.is_finite() || !p.y.is_finite() || !(0.0..=1e9).contains(&amount) {
            return Err(Error::Invalid("environmental injection"));
        }
        let dose = amount / (self.spacing.x * self.spacing.y);
        for (i, t) in self.stencil(p) {
            self.values[i][k] += dose * t;
        }
        Ok(())
    }
    pub fn substeps(&self, dt: f64) -> Result<usize> {
        let sigma = (self.spacing.x.powi(-2) + self.spacing.y.powi(-2))
            * self.cfg.diffusion[0].max(self.cfg.diffusion[1])
            * dt;
        let n = (sigma / 0.49).ceil().max(1.);
        if !dt.is_finite() || dt <= 0. || n > 4096. {
            return Err(Error::Invalid("diffusion stability budget"));
        }
        Ok(n as usize)
    }
    pub fn advance(&mut self, dt: f64) -> Result<()> {
        let n = self.substeps(dt)?;
        let t = dt / n as f64;
        let w = self.cfg.cols;
        let h = self.cfg.rows;
        self.scratch.resize(self.values.len(), [0.; 2]);
        let x = self.cfg.diffusion.map(|d| d * t / self.spacing.x.powi(2));
        let y = self.cfg.diffusion.map(|d| d * t / self.spacing.y.powi(2));
        let loss = self.cfg.decay.map(|l| (-l * t).exp());
        for _ in 0..n {
            let a = &self.values;
            for row in 0..h {
                for col in 0..w {
                    let i = row * w + col;
                    let left = if col > 0 { i - 1 } else { i };
                    let right = if col + 1 < w { i + 1 } else { i };
                    let up = if row > 0 { i - w } else { i };
                    let down = if row + 1 < h { i + w } else { i };
                    for k in 0..2 {
                        let c = ((1. - 2. * (x[k] + y[k])) * a[i][k]
                            + x[k] * (a[left][k] + a[right][k])
                            + y[k] * (a[up][k] + a[down][k]))
                            * loss[k];
                        if !c.is_finite() || c < 0. {
                            return Err(Error::Numerical);
                        }
                        self.scratch[i][k] = c;
                    }
                }
            }
            std::mem::swap(&mut self.scratch, &mut self.values);
        }
        Ok(())
    }
    pub(crate) fn check(&self, cfg: FieldConfig, size: Position) -> Result<()> {
        let model = Self::new(cfg, size)?;
        if self.cfg != cfg
            || self.spacing != model.spacing
            || self.values.len() != model.values.len()
            || !self
                .values
                .iter()
                .flatten()
                .all(|c| c.is_finite() && *c >= 0.)
        {
            return Err(Error::Invalid("field checkpoint"));
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stencil_conservation_decay_and_stability() {
        let cfg = FieldConfig {
            cols: 9,
            rows: 9,
            diffusion: [8., 1.],
            decay: [0., 0.5],
        };
        let mut f = Field::new(cfg, Position::new(9., 9.)).unwrap();
        let p = Position::new(4.5, 4.5);
        f.check(cfg, Position::new(9., 9.)).unwrap();
        for k in 0..2 {
            f.deposit(p, k, 8.).unwrap();
        }
        assert_eq!(f.sample(Position::new(5., 5.), 0), 2.);
        assert!(f.substeps(1.).unwrap() > 1);
        f.advance(1.).unwrap();
        assert!((f.total(0) - 8.).abs() < 1e-11);
        assert!((f.total(1) - 8. * (-0.5f64).exp()).abs() < 1e-11);
        assert!(
            (f.sample(Position::new(3.5, 4.5), 0) - f.sample(Position::new(4.5, 5.5), 0)).abs()
                < 1e-12
        );
        assert!(f.cells().iter().flatten().all(|x| *x >= 0.));
        assert!(f.substeps(1e6).is_err());
        assert!(
            Field::new(
                FieldConfig {
                    diffusion: [-1., 0.],
                    ..cfg
                },
                p
            )
            .is_err()
        );
    }
}
