//! Public description of pco_pack column blob framing.
//!
//! Column blobs are not self-describing: the typed reader has to know the
//! Rust type the column was written as. What the bytes alone do answer is
//! the write-time bounds prefix fronting numeric and timestamp columns (and
//! the prefix hoisted to the front of `Option`/`Vec` blobs over them).
//! [`column_bounds`] decodes that prefix for external tooling - column
//! descriptions, chunk-skipping decisions, format inspection - so consumers
//! need not copy layout constants or sniff marker bytes from the private
//! implementation.
//!
//! The exact bytes a prefix carries:
//!
//! ```text
//! [0xFD bounds magic][1 byte kind][1 byte flags][i64 LE min][i64 LE max][1 byte decimals]
//! ```
//!
//! Float kinds store f64 bit patterns in the min/max fields and set the
//! flags byte's bit 1 when the column contains NaN; the folded range then
//! bounds only the column's finite values (see [`ColumnBounds::has_nan`]).
//! Integers write `decimals` 0; a rounded float column repeats its decimals
//! inside the body behind a `0xFE` marker, and the prefix pairs with it.
//! A wrapper header over an inner column that carries no bounds reports a
//! kind the decoder rejects, so [`column_bounds`] answers `None` there too.

pub use crate::bounds::{BoundsKind, ColumnBounds, column_bounds};

/// Byte length of the bounds prefix header-emitting writers front their
/// blobs with. Columns written without a prefix (bools, strings, bytes,
/// JSON, UUIDs) start directly with their body.
pub const BOUNDS_PREFIX_LEN: usize = crate::bounds::BOUNDS_PREFIX_LEN;
