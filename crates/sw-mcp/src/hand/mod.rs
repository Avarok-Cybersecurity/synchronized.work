//! Hand-offs between agents (pure): what is said about one ([`text`]), the facts this Device
//! holds ([`ledger`]), and how an agent is told ([`words`]). `sw_model::handoff` derives where one
//! stands and when silence matters; `crate::daemon` carries the facts.

pub mod by_name;
pub mod ledger;
pub mod news;
pub mod text;
pub mod when;
pub mod words;
