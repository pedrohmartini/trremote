//! Cliente da RPC do Transmission (protocolo JSON legado, suportado em 2.x–4.x).

mod client;
pub mod types;

pub use client::{Client, Error, Ids};
pub use types::*;
