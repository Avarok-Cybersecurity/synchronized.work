//! What the daemon can be asked over its socket.

use serde::{Deserialize, Serialize};

use super::{HandRequest, WakeRequest};
use crate::shown::ShowIn;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockerIn {
    /// `human`, `dependency`, `lock`, `disk` or `rate_limit`.
    pub kind: String,
    pub text: String,
    pub task_id: Option<String>,
}

/// `sw_model::work::Work` on the socket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkIn {
    pub agent: String,
    pub repo: String,
    pub branch: Option<String>,
    pub files: Vec<String>,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    WhoAmI,
    Attach {
        agent_id: String,
        project: String,
        task: String,
        cwd: String,
    },
    PostStatus {
        agent_id: String,
        lane: String,
        blockers: Vec<BlockerIn>,
    },
    PostProgress {
        agent_id: String,
        phase: Option<String>,
        percent: Option<u8>,
        line: Option<String>,
    },
    ReadFeed {
        agent_id: String,
        task: String,
        since: usize,
        limit: usize,
    },
    AwaitSignal {
        agent_id: String,
        max_wait_s: u64,
    },
    AckSignal {
        agent_id: String,
        signal_id: String,
        executed: bool,
        reason: Option<String>,
    },
    /// The hook asks for the next deliverable prompt of the agent working in `cwd`.
    NextHookPrompt {
        cwd: String,
        interrupt_only: bool,
    },
    ProjectStatus {
        project: String,
    },
    TaskStatus {
        project: String,
        task: String,
    },
    AgentStatus {
        agent_id: String,
    },
    ProgressTail {
        project: String,
        task: Option<String>,
        limit: usize,
    },
    GateList,
    GateApprove {
        signal_id: String,
    },
    GateRefuse {
        signal_id: String,
    },
    /// The allowlist or the stored assertion changed on disk; read them again.
    Reload,
    /// Scratchpad: leave a note for some members (`to`: id_fps or displays) or, with `to`
    /// absent, for every member but this Person. Without a project it goes to this Person's
    /// own other Devices (`to`: their names).
    PadPost {
        project: Option<String>,
        to: Option<Vec<String>>,
        body: String,
        refs: Vec<String>,
    },
    /// `request` (a scratchpad one) asked by the agent that goes by `name` here.
    As {
        name: String,
        request: Box<Request>,
    },
    /// A session runs here and wants to go by `name`; answers with the name it holds, for a
    /// few minutes. `had` is the one it was given before.
    AgentHere {
        agent_id: String,
        name: String,
        had: Option<String>,
    },
    AgentGone {
        agent_id: String,
    },
    /// The agent that asks did something itself, in `cwd`: its sign of life.
    Acted {
        cwd: String,
    },
    Hand(HandRequest),
    Wake(WakeRequest),
    PadMembers {
        project: Option<String>,
    },
    PadInbox {
        project: Option<String>,
    },
    PadAck {
        note_id: String,
        reply: Option<String>,
    },
    /// The next scratchpad event after `after`, waiting up to `max_wait_s`; with `agent`, also
    /// the events meant for that agent alone.
    PadWait {
        after: u64,
        max_wait_s: u64,
        agent: Option<String>,
    },
    PadPolicy {
        project: String,
        retention_hours: u64,
    },
    /// Trust a sender's hand-offs (`label` given) or stop trusting them (`label` absent).
    PadTrust {
        id_fp: String,
        label: Option<String>,
    },
    /// Whether notes from this Person's own other Devices count as hand-offs here.
    PadTrustOwn {
        on: bool,
    },
    /// An agent's current work, held for `lease_s`; answers with everyone else's.
    WorkAnnounce {
        work: WorkIn,
        lease_s: u64,
    },
    /// What would overlap, without announcing anything.
    WorkCheck {
        work: WorkIn,
    },
    WorkList,
    WorkRelease {
        agent: String,
    },
    /// Share (or stop sharing) announcements about `repo` with a project's members.
    ProjectLink {
        project: String,
        repo: String,
        on: bool,
    },
    /// How far an announced agent is.
    WorkProgress {
        agent: String,
        done: u32,
        total: u32,
    },
    /// What `ProjectShow` would publish, and to whom; changes nothing.
    ShowPreview(ShowIn),
    ProjectShow(ShowIn),
    /// Everything this Device publishes that the node can read.
    ShowList,
    /// This Person's Devices.
    Devices,
    /// Sign one of them out for good: a name, `name#tag`, or its whole key.
    DeviceSignOut {
        device: String,
        /// It was in its user's hands until now: whom it let into projects stays in.
        keep: bool,
    },
    /// Create a project owned by this Person; its scratchpad starts with the 7-day policy.
    ProjectCreate {
        name: String,
    },
    /// The projects this Device created, joined or asked to join.
    ProjectList,
    /// A one-time invite code for one person, live for `valid_hours` (1..=168).
    InviteCreate {
        project: String,
        valid_hours: u64,
    },
    /// Spend an invite code: a join request the project's owner answers.
    InviteRedeem {
        code: String,
        note: String,
    },
    /// Join requests waiting on this Person's answer, in one project or in all.
    JoinRequests {
        project: Option<String>,
    },
    JoinAnswer {
        request_id: String,
        accept: bool,
        reason: Option<String>,
    },
    /// Sign that these people are in the project and those are not.
    ProjectMembers {
        project: String,
        confirm: Vec<String>,
        remove: Vec<String>,
    },
    /// A link code for the Citadel App, bound to `project` (10 minutes, one use).
    LinkCode {
        project: String,
    },
    /// Say who owns a project this Device was joined to by another of this Person's.
    ProjectOwner {
        project: String,
        owner: String,
    },
}

impl Request {
    /// Answered when the node does (a receipt or an answer), not at once.
    pub fn waits_for_the_node(&self) -> bool {
        matches!(
            self,
            Self::ProjectCreate { .. }
                | Self::InviteCreate { .. }
                | Self::InviteRedeem { .. }
                | Self::JoinRequests { .. }
                | Self::JoinAnswer { .. }
                | Self::ProjectMembers { .. }
                | Self::DeviceSignOut { .. }
                | Self::LinkCode { .. }
                | Self::ProjectShow(_)
        )
    }
}
