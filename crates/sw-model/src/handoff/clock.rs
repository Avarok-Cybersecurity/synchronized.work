//! When a hand-off needs somebody's attention because nothing came. All times are milliseconds
//! since the Unix epoch; the caller brings the time and the limits, nothing here reads a clock.

use super::{Asked, Standing, State};

/// What the brief and this machine's configuration say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The brief's "answer by".
    pub answer_by: u64,
    /// How long the brief lets whoever took it be quiet.
    pub quiet_ms: u64,
    /// How long a machine has to say that an offer, or the question whether it is there, came.
    pub no_answer_ms: u64,
    /// How often a person is reminded of a question only they can answer.
    pub remind_ms: u64,
}

/// Something the offering machine has to do or to tell. Each stays due while it is so; whoever
/// acts on it remembers which ones it told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Due {
    /// The offer has not arrived.
    NotArrived,
    /// Nobody took it by the time the brief names.
    NotTaken,
    /// Ask the other machine whether it is there.
    Ping,
    /// It has not answered since it was asked at `since`.
    Lost { since: u64 },
    /// The question of turn `turn` waits for a person, for the `times`th time.
    Remind { turn: u32, times: u64 },
}

/// What is due at `now` on the offering machine, connected since `connected`: one that is not
/// connected cannot tell who is silent. A machine that stays silent is asked after ever longer
/// times, so that questions to one that is off do not pile up.
pub fn due(s: &Standing, l: Limits, connected: Option<u64>, now: u64) -> Vec<Due> {
    let past = |at: u64, wait: u64| now >= at.saturating_add(wait);
    let mut out = Vec::new();
    if s.state == State::Offered && now >= l.answer_by {
        out.push(Due::NotTaken);
    }
    if s.state == State::Asked(Asked::Owner) {
        let times = now.saturating_sub(s.since) / l.remind_ms.max(1);
        out.extend((times > 0).then_some(Due::Remind {
            turn: s.turn,
            times,
        }));
    }
    let runs = matches!(s.state, State::Offered | State::Working);
    let Some(connected) = connected.filter(|_| runs && !s.is_on_one_machine()) else {
        return out;
    };
    // One that never said it has the offer may not know the question either.
    if s.state == State::Offered && s.arrived.is_none() {
        let due = past(s.since.max(connected), l.no_answer_ms);
        out.extend(due.then_some(Due::NotArrived));
        return out;
    }
    let ask_at = match (s.unanswered, s.pinged) {
        (Some((first, last)), _) => {
            if past(first.max(connected), l.no_answer_ms) {
                out.push(Due::Lost { since: first });
            }
            let wait = l
                .quiet_ms
                .max(l.no_answer_ms)
                .max(last.saturating_sub(first));
            last.saturating_add(wait)
        }
        (None, Some(last)) => last.saturating_add(l.quiet_ms),
        (None, None) => l.answer_by,
    };
    out.extend((now >= ask_at).then_some(Due::Ping));
    out
}

/// Since when whoever took it has been quiet, if that is for longer than the brief allows.
/// `acted` is its last own call. What a program renews by itself is none.
pub fn quiet_since(s: &Standing, acted: Option<u64>, quiet_ms: u64, now: u64) -> Option<u64> {
    let since = s.since.max(acted.unwrap_or_default());
    let quiet = s.state == State::Working && now >= since.saturating_add(quiet_ms);
    quiet.then_some(since)
}

/// Whether a machine that has `held` of its `most` places taken has room for another hand-off.
pub fn has_room(held: usize, most: usize) -> bool {
    held < most
}
