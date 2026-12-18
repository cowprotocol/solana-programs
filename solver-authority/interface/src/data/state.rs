//! Data stored in the state PDA.
//!
//! ```text
//!  ┌──── discriminator
//!  ┌┬───────────────────────────────┐
//!  ││           authority           │
//!  └┴───────────────────────────────┘
//! 0 1                               33
//! ```
//!
//! [`StateAccount`] is a zero-copy accessor over an account's bytes, generic
//! over the borrow (`&[u8]`, `&mut [u8]`). It reads and updates the account
//! data directly, so the program never copies the account into an owned struct.

use core::mem::size_of;
use core::ops::{Deref, DerefMut};

use arrayref::{array_refs, mut_array_refs};
use solana_program_error::ProgramError;
use solana_pubkey::Pubkey;

use crate::SolverAuthorityAccount;

/// Single-byte account discriminator at the front of the state.
pub const DISCRIMINATOR: u8 = SolverAuthorityAccount::State.discriminator();

/// Byte width of the discriminator.
const WIDTH_DISCRIMINATOR: usize = size_of::<u8>();

/// Byte width of an account address (a [`Pubkey`]).
pub const WIDTH_PUBKEY: usize = size_of::<Pubkey>();

/// Length of the state account: the discriminator byte followed by the
/// authority.
pub const WIDTH_STATE: usize = WIDTH_DISCRIMINATOR + WIDTH_PUBKEY;

/// A borrowed view over the bytes of a state account, split into its
/// discriminator and authority slots so each can be named. The slots hold raw
/// encoded bytes, not decoded [`Pubkey`]s.
struct StateSlots<'a> {
    discriminator: &'a [u8; WIDTH_DISCRIMINATOR],
    authority: &'a [u8; WIDTH_PUBKEY],
}

/// The mutable counterpart of [`StateSlots`], for in-place writes.
struct StateSlotsMut<'a> {
    discriminator: &'a mut [u8; WIDTH_DISCRIMINATOR],
    authority: &'a mut [u8; WIDTH_PUBKEY],
}

/// Split the state into its named slots.
#[inline]
fn state_slots(state: &[u8; WIDTH_STATE]) -> StateSlots<'_> {
    let (discriminator, authority) = array_refs![state, WIDTH_DISCRIMINATOR, WIDTH_PUBKEY];
    StateSlots {
        discriminator,
        authority,
    }
}

/// [`state_slots`] over a mutable state, for in-place writes.
#[inline]
fn state_slots_mut(state: &mut [u8; WIDTH_STATE]) -> StateSlotsMut<'_> {
    let (discriminator, authority) = mut_array_refs![state, WIDTH_DISCRIMINATOR, WIDTH_PUBKEY];
    StateSlotsMut {
        discriminator,
        authority,
    }
}

/// The parameters used to initialize the state account.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StateInitArgs {
    /// The account that can add and remove delegates.
    pub authority: Pubkey,
}

/// A zero-copy accessor over a state account's canonical byte representation:
/// the discriminator byte followed by the authority.
///
/// `T` is the borrow backing it, anything that dereferences to the account's
/// bytes: `&[u8]` grant read access; `&mut [u8]` grants write access.
pub struct StateAccount<T>(T);

impl<T: Deref<Target = [u8]>> StateAccount<T> {
    /// Wrap an account's bytes, checking they are exactly a state long and
    /// begin with the state discriminator. Every accessor relies on that
    /// guarantee not to panic.
    pub fn attach(bytes: T) -> Result<Self, ProgramError> {
        let state: &[u8; WIDTH_STATE] = bytes
            .deref()
            .try_into()
            .map_err(|_| ProgramError::InvalidAccountData)?;
        if state_slots(state).discriminator != &[DISCRIMINATOR] {
            return Err(ProgramError::InvalidAccountData);
        }
        Ok(Self(bytes))
    }

    fn state(&self) -> &[u8; WIDTH_STATE] {
        self.0
            .deref()
            .try_into()
            .expect("state length is guaranteed by any constructor of `StateAccount`")
    }

    /// The account that can add and remove delegates.
    pub fn authority(&self) -> Pubkey {
        Pubkey::new_from_array(*state_slots(self.state()).authority)
    }
}

impl<T: DerefMut<Target = [u8]>> StateAccount<T> {
    /// Stamp a fresh state (discriminator + authority) into a zeroed account
    /// and return the accessor over it.
    pub fn initialize(mut bytes: T, args: &StateInitArgs) -> Result<Self, ProgramError> {
        {
            let state: &mut [u8; WIDTH_STATE] = bytes
                .deref_mut()
                .try_into()
                .map_err(|_| ProgramError::InvalidAccountData)?;
            let slots = state_slots_mut(state);
            *slots.discriminator = [DISCRIMINATOR];
            *slots.authority = args.authority.to_bytes();
        }
        Ok(Self(bytes))
    }

    fn state_mut(&mut self) -> &mut [u8; WIDTH_STATE] {
        self.0
            .deref_mut()
            .try_into()
            .expect("state length is guaranteed by any constructor of `StateAccount`")
    }

    /// Set the authority to `new` in place.
    pub fn set_authority(&mut self, new: &Pubkey) {
        *state_slots_mut(self.state_mut()).authority = new.to_bytes();
    }
}

/// Test scaffolding for building state-account bytes, shared by this crate's
/// tests and other crates' via the `test-fixtures` feature.
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures {
    use super::{StateAccount, StateInitArgs, WIDTH_STATE};

    /// The bytes of a state account initialized with `args`.
    pub fn state_account_bytes(args: &StateInitArgs) -> [u8; WIDTH_STATE] {
        let mut bytes = [0u8; WIDTH_STATE];
        StateAccount::initialize(&mut bytes[..], args).expect("state fits");
        bytes
    }
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use super::*;
    use test_fixtures::key::pubkey_from_seed;

    static SAMPLE_INIT_ARGS: LazyLock<StateInitArgs> = LazyLock::new(|| StateInitArgs {
        authority: pubkey_from_seed("SAMPLE_INIT_ARGS's sample authority"),
    });

    /// State account bytes stamped with [`SAMPLE_INIT_ARGS`].
    fn state_bytes() -> [u8; WIDTH_STATE] {
        super::fixtures::state_account_bytes(&SAMPLE_INIT_ARGS)
    }

    #[test]
    fn state_has_the_canonical_wire_layout() {
        assert_eq!(WIDTH_STATE, 33);

        let mut bytes = [0u8; WIDTH_STATE];
        StateAccount::initialize(
            &mut bytes[..],
            &StateInitArgs {
                authority: Pubkey::new_from_array([0x11; 32]),
            },
        )
        .expect("state fits");

        #[rustfmt::skip]
        let expected: [u8; WIDTH_STATE] = [
            // discriminator (State = 128)
            0x80,
            // authority
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
        ];
        assert_eq!(bytes, expected);
    }

    #[test]
    fn reads_the_authority() {
        let mut bytes = [0x11; WIDTH_STATE];
        bytes[0] = 0x80;
        let state = StateAccount::attach(&bytes[..]).expect("valid state");
        assert_eq!(state.authority(), Pubkey::new_from_array([0x11; 32]));
    }

    #[test]
    fn attach_rejects_wrong_discriminator() {
        let mut bytes = state_bytes();
        bytes[0] = 0xff;
        assert_eq!(
            StateAccount::attach(&bytes[..]).err(),
            Some(ProgramError::InvalidAccountData),
        );
    }

    #[test]
    fn attach_rejects_too_short_buffer() {
        let bytes = state_bytes();
        assert_eq!(
            StateAccount::attach(&bytes[..WIDTH_STATE - 1]).err(),
            Some(ProgramError::InvalidAccountData),
        );
    }

    #[test]
    fn attach_rejects_too_long_buffer() {
        let mut bytes = state_bytes().to_vec();
        bytes.push(0x42);
        assert_eq!(
            StateAccount::attach(&bytes[..]).err(),
            Some(ProgramError::InvalidAccountData),
        );
    }

    #[test]
    fn set_authority_updates_only_the_authority() {
        let mut bytes = state_bytes();
        let new_authority = pubkey_from_seed("new authority");
        let mut state = StateAccount::attach(&mut bytes[..]).expect("valid state");
        state.set_authority(&new_authority);

        assert_eq!(
            bytes,
            super::fixtures::state_account_bytes(&StateInitArgs {
                authority: new_authority
            }),
        );
    }

    #[test]
    fn initialize_rejects_too_small_buffer() {
        let mut bytes = [0u8; WIDTH_STATE - 1];
        assert_eq!(
            StateAccount::initialize(&mut bytes[..], &SAMPLE_INIT_ARGS).err(),
            Some(ProgramError::InvalidAccountData),
        );
    }

    #[test]
    fn initialize_rejects_too_large_buffer() {
        let mut bytes: [u8; 34] = [0u8; WIDTH_STATE + 1];
        assert_eq!(
            StateAccount::initialize(&mut bytes[..], &SAMPLE_INIT_ARGS).err(),
            Some(ProgramError::InvalidAccountData),
        );
    }
}
