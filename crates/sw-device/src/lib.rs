//! What every Device of a Person does alike, whether it is a machine (`sw-mcp`) or the Citadel
//! App: it finishes a sign-in and checks the assertion ([`sign_in`]), pins the issuer's key
//! ([`pin`]), signs its messages ([`outbound`]) and names Devices ([`naming`]). Time and
//! randomness are arguments; storage and the network are the adapter's.

mod code;
mod identity;
pub mod naming;
pub mod outbound;
pub mod pin;
pub mod sign_in;

pub use code::{CODE_ALPHABET, CodeError, normalize_code};
pub use identity::CitadelIdentity;
