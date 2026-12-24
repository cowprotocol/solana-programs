//! The settlement program this build manages solvers in.

use pinocchio::Address;

/// The settlement program address this build targets, chosen at compile time
/// so that callers can't point the program at a different settlement program.
///
/// Defaults to the production deployment.
/// `--features barn` uses the staging ("barn") deployment.
/// Either way, setting `SETTLEMENT_PROGRAM_ID=<address>` at build time
/// overrides it for an ad-hoc deployment, as for the settlement program's own
/// build.
pub const SETTLEMENT_PROGRAM_ID: Address = match option_env!("SETTLEMENT_PROGRAM_ID") {
    Some(address) => Address::from_str_const(address),
    #[cfg(not(feature = "barn"))]
    None => cow_settlement_interface::PROD_ID,
    #[cfg(feature = "barn")]
    None => cow_settlement_interface::BARN_ID,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(feature = "barn"))]
    #[test]
    fn default_build_targets_prod() {
        if option_env!("SETTLEMENT_PROGRAM_ID").is_none() {
            assert_eq!(SETTLEMENT_PROGRAM_ID, cow_settlement_interface::PROD_ID);
        }
    }

    #[cfg(feature = "barn")]
    #[test]
    fn barn_build_targets_barn() {
        if option_env!("SETTLEMENT_PROGRAM_ID").is_none() {
            assert_eq!(SETTLEMENT_PROGRAM_ID, cow_settlement_interface::BARN_ID);
        }
    }

    #[test]
    fn env_override_applies() {
        let Some(address) = option_env!("SETTLEMENT_PROGRAM_ID") else {
            return;
        };
        assert_eq!(SETTLEMENT_PROGRAM_ID, Address::from_str_const(address));
    }
}
