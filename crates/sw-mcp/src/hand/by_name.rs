//! `sw_model`'s states and steps, kept and sent by their names.

use serde::{Deserialize as _, Deserializer, Serializer, de::Error as _};
use sw_model::handoff::{State, Step};

pub trait ByName: Sized {
    fn name(&self) -> &'static str;
    fn parse(name: &str) -> Option<Self>;
}

impl ByName for State {
    fn name(&self) -> &'static str {
        State::name(*self)
    }
    fn parse(name: &str) -> Option<Self> {
        State::parse(name)
    }
}

impl ByName for Step {
    fn name(&self) -> &'static str {
        Step::name(*self)
    }
    fn parse(name: &str) -> Option<Self> {
        Step::parse(name)
    }
}

pub fn serialize<T: ByName, S: Serializer>(value: &T, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(value.name())
}

pub fn deserialize<'de, T: ByName, D: Deserializer<'de>>(from: D) -> Result<T, D::Error> {
    let name = String::deserialize(from)?;
    T::parse(&name).ok_or_else(|| D::Error::custom(format!("unknown name {name:?}")))
}
