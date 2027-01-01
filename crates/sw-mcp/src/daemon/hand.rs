//! The hand-offs this Device takes part in: what was said is added to the ledger, passed on
//! ([`super::hand_out`]), and told to the agents here that it concerns. Where one stands is only
//! ever read from its facts.

use std::collections::BTreeMap;

use serde_json::Value;
use sw_model::handoff::{Standing, State, Step};
use sw_protocol::agent::AgentName;
use sw_protocol::payload::pad::pad_limits;

use super::{Daemon, now_ms};
use crate::bell::waiting::Looked;
use crate::hand::ledger::{Event, Ledger};
use crate::hand::news::{News, Told, Whom, whom};
use crate::hand::text::{Content, Said};
use crate::home::{Home, read_private, write_private};
use crate::ipc::HandRequest;
use crate::pad::state::EventKind;

/// What is said about a hand-off lives as long as the longest note.
pub(super) const KEEP_MS: u64 = pad_limits::LIFETIME_MS;

#[derive(Debug, Default)]
pub(crate) struct HandDesk {
    pub(super) ledger: Ledger,
    /// When somebody last waited for events under each name.
    pub(super) listened: BTreeMap<String, u64>,
    /// Where each session works, for the hook, which knows only that.
    pub(super) cwds: BTreeMap<String, String>,
    /// Since when this Device is connected to the node.
    pub(super) connected_ms: u64,
    pub(super) saved_ms: u64,
    pub(super) unsaved: bool,
}

impl HandDesk {
    pub(crate) fn load(home: &Home) -> Result<Self, String> {
        let ledger = match read_private(&home.hands()).map_err(|e| e.to_string())? {
            Some(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| format!("hands.json: {e}"))?
            }
            None => Ledger::default(),
        };
        Ok(Self {
            ledger,
            ..Self::default()
        })
    }
}

/// Who says what: an agent here, or nobody by name for this machine or the person at it.
pub(super) struct Saying<'a> {
    pub(super) by: Option<&'a AgentName>,
    pub(super) step: Step,
    pub(super) content: Content,
}

impl Saying<'_> {
    pub(super) fn machine(step: Step, said: Said) -> Self {
        Self {
            by: None,
            step,
            content: Content::Said(said),
        }
    }
}

impl Daemon {
    pub(super) fn hand_answer(
        &mut self,
        who: Option<AgentName>,
        request: HandRequest,
    ) -> Result<Value, String> {
        match request {
            HandRequest::Offer(offer) => self.hand_offer(who, offer),
            HandRequest::Say(say) => self.hand_say(who, say),
            HandRequest::List { over } => {
                self.looked(who.as_ref(), Looked::Hands);
                Ok(self.hand_list(who.as_ref(), over))
            }
        }
    }

    pub(super) fn save_hands(&mut self) {
        let written = serde_json::to_vec(&self.hand.ledger).map_err(|e| e.to_string());
        let path = self.home.hands();
        let written = written.and_then(|b| write_private(&path, &b).map_err(|e| e.to_string()));
        match written {
            Ok(()) => (self.hand.unsaved, self.hand.saved_ms) = (false, now_ms()),
            Err(e) => log::error!("saving hands.json: {e}"),
        }
    }

    /// The name people know a machine of this Person's by.
    pub(super) fn machine_name(&self, kid: &str) -> String {
        if kid == self.own_kid() {
            return self.config.device_slug.clone();
        }
        let all = self.own_roster();
        let there = all.iter().find(|d| super::devices::kid(d) == kid);
        there.map_or_else(
            || self.known_name(kid),
            |d| super::devices::name_among(d, all),
        )
    }

    /// Says something about `hand` from here: a fact of its next turn if it is a move, of this
    /// one if not.
    pub(super) fn hand_speak(&mut self, hand: &str, say: Saying<'_>) -> Result<(), String> {
        let turn = self.hand.ledger.standing(hand).map_or(0, |s| s.turn);
        let event = Event {
            machine: self.own_kid(),
            agent: say.by.map(ToString::to_string),
            step: say.step,
            turn: turn + u32::from(say.step.is_move()),
            at: now_ms(),
            content: say.content,
        };
        if let Some(fact) = self.hand.ledger.add(hand, event)? {
            self.hand_dispatch(hand, &fact);
        }
        self.hand_settle(hand);
        Ok(())
    }

    /// Does what the facts of `hand` ask of this machine, and tells the agents here what is new.
    pub(super) fn hand_settle(&mut self, hand: &str) {
        if let Some(now) = self.hand.ledger.standing(hand) {
            // Its own answer settles it again, with that answer among the facts.
            if self.hand_reply(hand, &now) {
                return;
            }
            self.hand_tell(hand, &now);
            if now.state != State::Offered {
                self.pad.offer_over(hand);
            }
        }
        self.save_hands();
        self.hold_files();
        self.hand_flush();
        self.save_pad();
        self.wake_pad();
    }

    fn hand_tell(&mut self, hand: &str, now: &Standing) {
        let Some(h) = self.hand.ledger.hands.get(hand) else {
            return;
        };
        let reports = now.arrived.iter().chain(&now.quiet);
        let new = now.moves.iter().chain(reports);
        let new: Vec<(String, Event)> = new
            .filter(|id| !h.told.contains(*id))
            .filter_map(|id| Some((id.clone(), h.facts.get(id)?.clone())))
            .collect();
        for (id, event) in new {
            let by = now.actor(&event.machine, event.agent.as_deref(), event.step);
            let mut to = by.map_or_else(Whom::default, |by| whom(by, event.step, event.said()));
            // An offer that was answered already is no news.
            to.taker &= event.step != Step::Offered || now.state == State::Offered;
            // On one machine the answer to the offer said this.
            let machine = event.agent.is_none() && event.turn <= 1;
            let told_at_once = matches!(event.step, Step::Arrived | Step::Declined);
            to.offerer &= !(now.is_on_one_machine() && machine && told_at_once);
            self.hand_notify(hand, now, to, News::Step(event.step), Some(&event));
            self.hand_told(hand, id);
        }
    }

    /// Remembers that `key` was told; `false` if it was before.
    pub(super) fn hand_told(&mut self, hand: &str, key: String) -> bool {
        let h = self.hand.ledger.hands.get_mut(hand);
        h.is_some_and(|h| h.told.insert(key))
    }

    /// Leaves an event for each of the two agents of `hand` that is `to` be told and is here.
    pub(super) fn hand_notify(
        &mut self,
        hand: &str,
        now: &Standing,
        to: Whom,
        news: News,
        event: Option<&Event>,
    ) {
        let own = self.own_kid();
        let h = self.hand.ledger.hands.get(hand);
        let Some(brief) = h.and_then(|h| h.brief(now)).cloned() else {
            return;
        };
        let both = [
            (to.offerer, &now.offered_by, &now.offered_to),
            (to.taker, &now.offered_to, &now.offered_by),
        ];
        for (_, me, other) in both.iter().filter(|(to, me, _)| *to && me.machine == own) {
            let from = event.map_or(&own, |e| &e.machine);
            let offer = news == News::Step(Step::Offered);
            let told = Told {
                hand: hand.to_owned(),
                news,
                goal: brief.goal.clone(),
                device: self.machine_name(from),
                here: *from == own,
                agent: event.and_then(|e| e.agent.clone()),
                other: format!("{}/{}", self.machine_name(&other.machine), other.agent),
                brief: offer.then(|| brief.clone()),
                said: event.and_then(Event::said).cloned().unwrap_or_default(),
            };
            let kind = if offer {
                EventKind::Offer
            } else {
                EventKind::Handoff
            };
            match serde_json::to_string(&told) {
                Ok(text) => {
                    let exp = now_ms() + KEEP_MS;
                    self.pad.hand_in(kind, (hand, &me.agent), text, exp);
                }
                Err(e) => log::error!("telling of a hand-off: {e}"),
            }
        }
    }
}
