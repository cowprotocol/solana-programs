//! Off-chain decoded snapshot of a delegate account.

/// An owned, decoded snapshot of a delegate account. The interface's
/// [`DelegateAccount`](cow_solver_authority_interface::data::delegate::DelegateAccount)
/// already owns its data, so it's used as is.
pub use cow_solver_authority_interface::data::delegate::DelegateAccount as DecodedDelegateAccount;
