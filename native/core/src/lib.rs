//! Everything the four apps share: what is on screen, where, what it does, how it moves, and the glass behind it.
//! A frontend forwards the pointer and keys, asks for a [`Frame`], and draws its items in order.

pub mod backdrop;
mod tokens;
mod ui;

pub use tokens::*;
pub use ui::*;
mod kit;
