//! The synchronized.work domain (design rev 3 §2): one Project is a tree
//! `Project → Task (→ Task) → Person → Agent → Progress`, and every decision about it —
//! which tier a Task is in, which lane or join request is admitted next, what a viewer may
//! see — is a pure function here. Adapters (the ProjectDO, `sw-mcp`, the site) only store
//! and transmit what these functions decide.

pub mod embedding;
pub mod handoff;
mod ids;
pub mod membership;
pub mod readiness;
pub mod search;
pub mod secrets;
pub mod space;
pub mod tier;
mod tree;
pub mod visibility;
pub mod work;

pub use ids::{Cid, Id128, IdError, IdFp};
pub use tree::{
    Agent, Approval, Endpoint, EndpointKind, Lane, Person, PersonPolicy, PersonRecord, Policy,
    Progress, Project, Role, Status, Task, Visibility,
};
