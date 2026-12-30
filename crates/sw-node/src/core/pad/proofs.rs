//! Each Device's ENROL by assertion, by CID, and which of those Devices are the app: what a
//! Device may do depends on what it signed in for. That is read from the stored proof, so
//! nothing else is stored.

use std::collections::{BTreeMap, BTreeSet};

use sw_model::Cid;
use sw_protocol::gate::SignedInFor;

#[derive(Debug, Default)]
pub struct Proofs {
    bytes: BTreeMap<Cid, Vec<u8>>,
    apps: BTreeSet<Cid>,
}

impl Proofs {
    /// Keeps a proof the gate accepted; `None` if it is not one.
    #[must_use]
    pub fn put(&mut self, cid: Cid, proof: Vec<u8>) -> Option<()> {
        match SignedInFor::of_accepted_enrol(&proof)? {
            SignedInFor::App => self.apps.insert(cid),
            SignedInFor::Machine => self.apps.remove(&cid),
        };
        self.bytes.insert(cid, proof);
        Some(())
    }

    pub fn drop_of(&mut self, cid: Cid) {
        self.bytes.remove(&cid);
        self.apps.remove(&cid);
    }

    pub fn of(&self, cid: Cid) -> Option<&Vec<u8>> {
        self.bytes.get(&cid)
    }

    /// Whether `cid` signed in for the app. An Endpoint without a proof did not.
    pub fn is_app(&self, cid: Cid) -> bool {
        self.apps.contains(&cid)
    }
}
