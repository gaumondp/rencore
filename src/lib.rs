//! REncore: the Encore converter to MusicXML, PDF and MuseScore written in Rust.
//!
//! This crate reads Encore (`.enc`) files into a [`model::EncFile`] and
//! converts them to MusicXML.

pub mod batch;
pub mod cli;
pub mod connector;
pub mod convert;
mod duration;
#[cfg(feature = "gui")]
pub mod gui;
pub mod i18n;
pub mod info;
pub mod model;
pub mod mxml;
pub mod parse;
pub mod reader;
mod tuplet;
pub mod xml;

pub use convert::{Conversion, Issue, Options, to_musicxml};
pub use parse::parse;
