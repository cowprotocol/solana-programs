//! The compiled solver authority program of the release this crate version
//! describes.
//!
//! Each binary is the verified (reproducible) build of the official program at
//! the time of this package's release.
//! `just solver-authority::release-binaries` writes them when cutting a release.

/// The program built for the production deployment, at [`crate::PROD_ID`].
pub const PROD: &[u8] = include_bytes!("../program-binary/cow_solver_authority-prod.so");

/// The program built for the staging ("barn") deployment, at
/// [`crate::BARN_ID`].
pub const BARN: &[u8] = include_bytes!("../program-binary/cow_solver_authority-barn.so");
