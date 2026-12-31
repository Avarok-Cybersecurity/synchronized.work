//! The parties: this branch's node, the member's workspace server and the member's agent.

pub mod agent;
pub mod node;
pub mod workspace_server;

pub type Failure = Box<dyn std::error::Error>;
