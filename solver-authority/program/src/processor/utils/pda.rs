//! Canonical PDA creation shared across instruction handlers.

use pinocchio::{
    address::MAX_SEEDS,
    cpi::{Seed, Signer},
    error::ProgramError,
    AccountView, Address,
};

use pinocchio_system::instructions::CreateAccountAllowPrefund;

/// Description of a canonical PDA to create: the account at `pda`, owned by
/// `program_id` and funded by `payer`.
///
/// On creation, the address at `pda` is internally verified to be the canonical
/// address.
pub struct CanonicalPda<'a, const N: usize> {
    pub program_id: &'a Address,
    pub payer: &'a AccountView,
    pub pda: &'a AccountView,
    pub size: u64,
    ///the canonical PDA seeds *without* the bump
    pub seeds: [&'a [u8]; N],
}

impl<const N: usize> CanonicalPda<'_, N> {
    /// Create the canonical account, reverting with
    /// [`ProgramError::AccountAlreadyInitialized`] if it already exists.
    pub fn create_new(self) -> Result<(), ProgramError> {
        let (canonical, bump) = Address::find_program_address(&self.seeds, self.program_id);

        // Only this program can assign an account to itself, so an account at
        // the canonical address that it owns was already created. This holds
        // even for accounts created with zero size, unlike checking that the
        // data is empty.
        if self.pda.address() == &canonical && self.pda.owned_by(self.program_id) {
            return Err(ProgramError::AccountAlreadyInitialized);
        }

        // The signer needs the base seeds followed by the bump.
        const { assert!(N < MAX_SEEDS, "a PDA has at most MAX_SEEDS seeds") };
        let mut signer_seeds = Vec::with_capacity(const { N + 1 });
        signer_seeds.extend(self.seeds.iter().map(|seed| Seed::from(*seed)));
        let bump_ptr = [bump];
        signer_seeds.push(Seed::from(&bump_ptr));
        let signer = Signer::from(&signer_seeds[..]);

        // `CreateAccountAllowPrefund` allows creating an account even if it was
        // already prefunded with some lamports.
        CreateAccountAllowPrefund::with_minimum_balance(
            self.payer,
            self.pda,
            self.size,
            self.program_id,
            None,
        )?
        .invoke_signed(&[signer])
    }
}
