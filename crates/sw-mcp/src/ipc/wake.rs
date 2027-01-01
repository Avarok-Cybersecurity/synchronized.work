//! What the daemon can be asked about waking agents that do not listen ([`crate::bell`]).

use serde::{Deserialize, Serialize};

use crate::bell::secret::Secret;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "wake_op", rename_all = "snake_case", deny_unknown_fields)]
pub enum WakeRequest {
    /// An agent that has a bell already keeps it unless `replace` says otherwise.
    Set {
        agent: String,
        url: Secret,
        key: Secret,
        replace: bool,
    },
    List,
    /// Rings now; answered once the agent's server has.
    Test {
        agent: String,
    },
    Remove {
        agent: String,
    },
}
