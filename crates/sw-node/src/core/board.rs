//! Work boards (type 25) at the node: the last board each Device sent to each project, until
//! it expires. The node checks who may write to whom and how often; the text is sealed to the
//! Devices named in `keys`, so what anyone works on is never readable here.

use std::collections::BTreeMap;

use sw_model::{Cid, EndpointKind};
use sw_protocol::body::Body;
use sw_protocol::gate::Verified;
use sw_protocol::payload::{Payload, WorkBoard};
use sw_protocol::signed::SwMessage;

use super::pad::ledger::{hex, project_of};
use super::{Effect, NodeCore, NodeRefusal, PadRefusal};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Board {
    exp: u64,
    /// The Devices it is sealed to.
    to: Vec<Cid>,
    bytes: Vec<u8>,
}

/// Project → the Device that wrote it → its board.
#[derive(Debug, Default)]
pub struct Boards(BTreeMap<String, BTreeMap<Cid, Board>>);

fn board_key(project: &str, from: Cid) -> String {
    format!("work/{}/{from:020}", hex(project.as_bytes()))
}

impl NodeCore {
    pub(super) fn work_board(
        &mut self,
        v: &Verified,
        b: &WorkBoard,
        bytes: &[u8],
        now_ms: u64,
    ) -> Result<Vec<Effect>, NodeRefusal> {
        let members = self
            .pad_members(&b.project)
            .ok_or(PadRefusal::NoSuchProject)?;
        if !members.contains(&v.body.iss) {
            return Err(PadRefusal::NotAMember.into());
        }
        self.pad_proof(v, &b.proof.0)?;
        let to: Vec<Cid> = b.body.keys.iter().map(|k| k.cid).collect();
        let readers = to.iter().all(|cid| {
            *cid != v.body.from
                && matches!(self.directory.endpoint(*cid),
                    Some((p, EndpointKind::Device)) if members.contains(p))
        });
        if !readers {
            return Err(PadRefusal::BadRecipients.into());
        }
        self.pad_room(&v.body.iss, bytes.len(), now_ms)?;
        let rate = self.rules.limits.work_rate_per_min;
        if !self.work_rate.take(&v.body.iss, now_ms, rate) {
            return Err(PadRefusal::RateLimited.into());
        }
        let mut effects = self.prune_boards(now_ms);
        effects.push(Effect::Put {
            key: board_key(&b.project, v.body.from),
            value: bytes.to_vec(),
        });
        effects.extend(self.send_to_online(&to, bytes));
        self.boards.0.entry(b.project.clone()).or_default().insert(
            v.body.from,
            Board {
                exp: v.body.exp,
                to,
                bytes: bytes.to_vec(),
            },
        );
        effects.push(Self::pad_receipt(v.body.from, &b.project, v, None)?);
        Ok(effects)
    }

    /// Every live board sealed to a Device whose session just opened, while both its writer and
    /// this reader are in the project.
    pub(super) fn boards_for(&mut self, cid: Cid, now_ms: u64) -> Vec<Effect> {
        let mut effects = self.prune_boards(now_ms);
        for (project, boards) in &self.boards.0 {
            let members = self.pad_members(project).unwrap_or_default();
            for (from, board) in boards {
                let member = |cid: Cid| {
                    self.directory
                        .endpoint(cid)
                        .is_some_and(|(p, _)| members.contains(p))
                };
                if board.to.contains(&cid) && member(cid) && member(*from) {
                    effects.push(Effect::Send {
                        to: cid,
                        bytes: board.bytes.clone(),
                    });
                }
            }
        }
        effects
    }

    pub(super) fn board_bytes(&self, of: &[Cid]) -> usize {
        let boards = self.boards.0.values().flatten();
        boards
            .filter(|(from, _)| of.contains(from))
            .map(|(_, b)| b.bytes.len())
            .sum()
    }

    fn prune_boards(&mut self, now_ms: u64) -> Vec<Effect> {
        self.delete_boards(|_, b| b.exp <= now_ms)
    }

    /// Forgets every board a signed-out Device wrote.
    pub(super) fn drop_boards_of(&mut self, cid: Cid) -> Vec<Effect> {
        self.delete_boards(|from, _| from == cid)
    }

    fn delete_boards(&mut self, gone: impl Fn(Cid, &Board) -> bool) -> Vec<Effect> {
        let mut effects = Vec::new();
        self.boards.0.retain(|project, boards| {
            boards.retain(|from, b| {
                let drop = gone(*from, b);
                if drop {
                    effects.push(Effect::Delete {
                        key: board_key(project, *from),
                    });
                }
                !drop
            });
            !boards.is_empty()
        });
        effects
    }

    /// Loads one board; `Ok(false)` if `key` is not one.
    pub(crate) fn board_load(&mut self, key: &str, value: &[u8]) -> Result<bool, String> {
        let Some(rest) = key.strip_prefix("work/") else {
            return Ok(false);
        };
        let (project, from) = rest.split_once('/').ok_or("bad work key")?;
        let project = project_of(project)?;
        let from: Cid = from.parse().map_err(|_| "bad work cid")?;
        let bad = |e: sw_protocol::WireError| format!("{e:?}");
        let SwMessage::Signed { typ: 25, signed } = SwMessage::from_bytes(value).map_err(bad)?
        else {
            return Err("a stored board is a signed 25".into());
        };
        let body = Body::from_bytes(&signed.body.0).map_err(bad)?;
        let Payload::WorkBoard(b) = body.payload else {
            return Err("a stored board is a WORK_BOARD".into());
        };
        let board = Board {
            exp: body.exp,
            to: b.body.keys.iter().map(|k| k.cid).collect(),
            bytes: value.to_vec(),
        };
        self.boards
            .0
            .entry(project)
            .or_default()
            .insert(from, board);
        Ok(true)
    }
}
