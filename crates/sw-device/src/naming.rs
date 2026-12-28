//! What a Device is called among its Person's others.

use data_encoding::{BASE64URL_NOPAD, HEXLOWER};
use sw_crypto::kid_of;
use sw_protocol::gate::BoundDevice;

/// A Device's key tag, as `keys::DeviceKeys::tag` gives this one's.
pub fn tag(d: &BoundDevice) -> String {
    HEXLOWER.encode(&kid_of(&d.sign_pk)[..4])
}

pub fn kid(d: &BoundDevice) -> String {
    HEXLOWER.encode(&kid_of(&d.sign_pk))
}

/// `d`'s name, with its key tag where another Device of the same Person has that name too.
pub fn name_among(d: &BoundDevice, all: &[BoundDevice]) -> String {
    let same = |o: &&BoundDevice| o.id_fp == d.id_fp && o.name == d.name;
    if all.iter().filter(same).count() > 1 {
        format!("{}#{}", d.name, tag(d))
    } else {
        d.name.clone()
    }
}

/// `<slug>#<base64url(SHA3-256(signing pk))>`: the `device` a sign-in assertion binds.
pub fn device_label(slug: &str, sign_pk: &[u8]) -> String {
    format!("{slug}#{}", BASE64URL_NOPAD.encode(&kid_of(sign_pk)))
}
