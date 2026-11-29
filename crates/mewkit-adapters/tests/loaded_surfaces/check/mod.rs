//! The three rules a loaded passage is held to, over test data kept beside
//! this module:
//!
//! - `purpose-manifest.tsv`: every always-loaded section and listing line has
//!   a reviewed purpose, keyed by its content hash, so a new or edited passage
//!   fails until someone tags it; loaded-on-use files are tagged by path.
//! - `protected-identifiers.tsv`: what an agent needs to act (paths, commands,
//!   variables, the block marker, the skill namespace) stays where it is.
//! - `name-reasons.tsv`: the product name, in any spelling or case, appears on
//!   a loaded surface only inside a protected identifier or with a reason.
//!
//! `parse` reads the three files, `keys` names a passage and matches paths,
//! `purposes` holds the purpose rule, `identifiers` the identifier and name rules.
mod identifiers;
mod keys;
mod parse;
mod purposes;

pub use identifiers::{check_names, check_protected, name_hits};
pub use keys::{hash, manifest_key};
pub use parse::{parse_manifest, parse_protected, parse_reasons};
pub use purposes::{check_purposes, stale_rows};
