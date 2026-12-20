pub mod biochemistry;
pub mod config;
pub mod creature;
pub mod ecosystem;
pub mod environment;
pub mod evolution;
pub mod genetics;
pub mod morphology;
pub mod neural;
pub mod physics;
pub mod physiology;
pub mod simulation;
pub mod world;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid {0}")]
    Invalid(&'static str),
    #[error("insufficient concentration")]
    Insufficient,
    #[error("numerical overflow or unstable integration")]
    Numerical,
}
pub type Result<T> = std::result::Result<T, Error>;

fn nonnegative(value: f64, name: &'static str) -> Result<()> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err(Error::Invalid(name))
    }
}

fn positive(value: f64, name: &'static str) -> Result<()> {
    if value > 0.0 && value.is_finite() {
        Ok(())
    } else {
        Err(Error::Invalid(name))
    }
}
pub mod body;
pub mod controllers;
pub mod motor;
pub mod sensory;
