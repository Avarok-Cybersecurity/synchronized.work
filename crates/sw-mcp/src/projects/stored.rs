//! [`super::Said`] in `projects.json`.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sw_model::membership::{Decisions, Stand, Statement};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct One {
    seq: u64,
    people: BTreeMap<String, Of>,
}

/// A `Stand`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Of {
    read: Option<BTreeMap<String, u64>>,
    out_at: u64,
}

pub fn serialize<S: Serializer>(d: &super::Said, to: S) -> Result<S::Ok, S::Error> {
    let of = |s: &Stand<String>| Of {
        read: s.read.clone(),
        out_at: s.out_at,
    };
    let one = |s: &Statement<String, String>| One {
        seq: s.seq,
        people: s.people.iter().map(|(p, s)| (p.clone(), of(s))).collect(),
    };
    let all: BTreeMap<&String, One> = d.by.iter().map(|(k, s)| (k, one(s))).collect();
    all.serialize(to)
}

pub fn deserialize<'d, D: Deserializer<'d>>(from: D) -> Result<super::Said, D::Error> {
    let all = BTreeMap::<String, One>::deserialize(from)?;
    let stand = |o: Of| Stand {
        read: o.read,
        out_at: o.out_at,
    };
    let one = |o: One| Statement {
        seq: o.seq,
        people: o.people.into_iter().map(|(p, o)| (p, stand(o))).collect(),
    };
    let by = all.into_iter().map(|(k, o)| (k, one(o))).collect();
    Ok(Decisions { by })
}
