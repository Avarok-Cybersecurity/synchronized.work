//! `ENROL` / `REVOKE` (sw-wire §3 row 11, design §5.2): what an accepted envelope does to the
//! Person's record. The gate already proved who signed; this decides whether the change is
//! allowed and what the new record is.

use sw_crypto::kid_of;
use sw_model::{Endpoint, EndpointKind, PersonPolicy, PersonRecord};
use sw_protocol::gate::Verified;
use sw_protocol::payload::{Enrol, EnrolOp};

use super::directory::Directory;
use super::dispatch::person_key;
use super::pad::ledger::proof_key;
use super::{Effect, NodeCore, NodeRefusal};

impl NodeCore {
    pub(super) fn enrol(
        &mut self,
        v: &Verified,
        e: &Enrol,
        bytes: &[u8],
    ) -> Result<Vec<Effect>, NodeRefusal> {
        // The key that signs, and the one it enrols, which an identity key may do for a Device.
        let enrolled = e.pubkeys.as_ref().map(|k| kid_of(&k.sign.0));
        if [Some(v.kid), enrolled]
            .iter()
            .flatten()
            .any(|kid| self.tree.signed_out.contains(kid))
        {
            return Err(NodeRefusal::SignedOut);
        }
        let added = self.directory.endpoint(v.body.from).is_none();
        if added {
            self.room_to_sign_out(&v.body.iss)?;
        }
        let policy = self.rules.new_person_policy;
        let max = self.rules.limits.max_persons;
        let record = apply(&self.directory, v, e, policy, max)?;
        let mut effects = vec![Effect::Put {
            key: person_key(&record.id_fp),
            value: sw_protocol::record::record_to_bytes(&record)?,
        }];
        self.directory.put(record);
        if v.sign_in.is_some() && e.kind == Some(EndpointKind::Device) {
            let kept = self.pad.proofs.put(v.body.from, bytes.to_vec());
            kept.ok_or(NodeRefusal::Malformed)?;
            effects.push(Effect::Put {
                key: proof_key(v.body.from),
                value: bytes.to_vec(),
            });
            if added {
                effects.extend(self.sign_outs_for(v.body.from));
                effects.extend(self.device_added(&v.body.iss)?);
            }
        }
        Ok(effects)
    }
}

/// Devices, and Controllers, one Person may have. The directory lists no more Devices of a
/// member than this, and the Person's record stays far below the store's value limit.
const ENDPOINTS_PER_KIND: usize = sw_protocol::payload::pad::pad_limits::PROOFS_PER_MEMBER;

/// The record after `enrol`, or why it is refused. A Person the node has never seen can only
/// arrive by assertion: a root-signed envelope names its key by `kid` alone, so the node has
/// no key to check it with until a record exists.
pub fn apply(
    dir: &Directory,
    verified: &Verified,
    enrol: &Enrol,
    new_person_policy: PersonPolicy,
    max_persons: usize,
) -> Result<PersonRecord, NodeRefusal> {
    let iss = &verified.body.iss;
    let mut record = match (dir.person(iss), &verified.sign_in) {
        (Some(existing), _) => existing.clone(),
        (None, Some(claims)) if enrol.op == EnrolOp::Enrol => {
            if dir.persons() >= max_persons {
                return Err(NodeRefusal::CapReached("persons"));
            }
            PersonRecord {
                id_fp: iss.clone(),
                pk: claims.identity.clone(),
                display: iss.as_str().to_owned(),
                endpoints: Vec::new(),
                epoch: enrol.epoch,
                policy: new_person_policy,
            }
        }
        (None, _) => return Err(NodeRefusal::UnknownPerson),
    };
    match enrol.op {
        EnrolOp::Enrol => add_endpoint(dir, &mut record, enrol)?,
        EnrolOp::Revoke => revoke(&mut record, enrol)?,
    }
    Ok(record)
}

fn add_endpoint(
    dir: &Directory,
    record: &mut PersonRecord,
    enrol: &Enrol,
) -> Result<(), NodeRefusal> {
    if enrol.epoch != record.epoch {
        return Err(NodeRefusal::StaleEpoch);
    }
    let (Some(cid), Some(kind), Some(keys)) = (enrol.endpoint_cid, enrol.kind, &enrol.pubkeys)
    else {
        return Err(NodeRefusal::Malformed);
    };
    if dir.cid_taken_by_other(cid, &record.id_fp)
        || dir.key_taken_by_other(&kid_of(&keys.sign.0), &record.id_fp)
    {
        return Err(NodeRefusal::TakenByAnotherPerson);
    }
    if dir.key_at_another_cid(&kid_of(&keys.sign.0), cid) {
        return Err(NodeRefusal::KeyInUse);
    }
    record.endpoints.retain(|e| e.cid != cid);
    if record.endpoints.iter().filter(|e| e.kind == kind).count() >= ENDPOINTS_PER_KIND {
        return Err(NodeRefusal::CapReached("devices"));
    }
    record.endpoints.push(Endpoint {
        cid,
        kind,
        sign_pk: keys.sign.0.clone(),
        seal_pk: keys.seal.as_ref().map(|s| s.0.clone()),
        epoch: enrol.epoch,
    });
    Ok(())
}

/// A revoke names an Endpoint key of this Person and moves the epoch forward, so an enrol
/// signed before it (at the old epoch) can no longer be replayed into the record.
fn revoke(record: &mut PersonRecord, enrol: &Enrol) -> Result<(), NodeRefusal> {
    let Some(kid) = enrol.kid else {
        return Err(NodeRefusal::Malformed);
    };
    if enrol.epoch <= record.epoch {
        return Err(NodeRefusal::StaleEpoch);
    }
    let before = record.endpoints.len();
    record.endpoints.retain(|e| kid_of(&e.sign_pk) != kid);
    if record.endpoints.len() == before {
        return Err(NodeRefusal::NoSuchEndpoint);
    }
    record.epoch = enrol.epoch;
    Ok(())
}
