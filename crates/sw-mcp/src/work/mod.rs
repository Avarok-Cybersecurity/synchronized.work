//! What this Device's agents are working on, what every other Device says it is, and which of
//! those collide. [`state`] is pure; [`checkout`] reads the git checkout an agent stands in.

pub mod checkout;
mod mine;
pub mod state;
