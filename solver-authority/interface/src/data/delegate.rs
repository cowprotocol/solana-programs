//! Data stored in a delegate PDA.
//!
//! ```text
//!                     can_remove ────┐
//!  ┌──── discriminator  can_add ────┐│
//!  ┌┬───────────────────────────────┬┬┐
//!  ││           delegate            │││
//!  └┴───────────────────────────────┴┴┘
//! 0 1                               33
//!                                     35
//! ```
//!
//! The delegate's address is stored so that a handler can tell which delegate
//! an account belongs to by reading it, instead of deriving the PDA address
//! again on-chain.
//!
//! The permissions take one byte each: the first lets the delegate add
//! solvers, the second lets it remove them. Each byte is either 0 (denied) or 1
//! (granted), and at least one must be granted.

use core::mem::size_of;
use core::ops::{Deref, DerefMut};

use arrayref::{array_refs, mut_array_refs};
use solana_program_error::ProgramError;
use solana_pubkey::Pubkey;

use crate::SolverAuthorityAccount;

/// Single-byte account discriminator at the front of a delegate account.
pub const DISCRIMINATOR: u8 = SolverAuthorityAccount::Delegate.discriminator();

/// Byte width of the discriminator.
const WIDTH_DISCRIMINATOR: usize = size_of::<u8>();

/// Byte width of an account address (a [`Pubkey`]).
const WIDTH_PUBKEY: usize = size_of::<Pubkey>();

/// Byte width of the encoded [`Permissions`]: one byte per permission.
pub const WIDTH_PERMISSIONS: usize = 2 * size_of::<u8>();

/// Length of a delegate account: the discriminator byte, the delegate and the
/// permissions.
pub const WIDTH_DELEGATE: usize = WIDTH_DISCRIMINATOR + WIDTH_PUBKEY + WIDTH_PERMISSIONS;

/// What a delegate may do.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Permissions {
    /// The delegate may add solvers.
    pub can_add: bool,
    /// The delegate may remove solvers.
    pub can_remove: bool,
}

impl Permissions {
    /// One byte per permission, `can_add` then `can_remove`: 1 if granted, 0
    /// if not.
    pub const fn encode(&self) -> [u8; WIDTH_PERMISSIONS] {
        [self.can_add as u8, self.can_remove as u8]
    }

    /// Decode the permissions, or `None` if a byte is neither 0 nor 1 or
    /// nothing is granted.
    pub const fn decode(bytes: &[u8; WIDTH_PERMISSIONS]) -> Option<Self> {
        if !Self::is_valid_encoding(bytes) {
            return None;
        }
        let [can_add, can_remove] = *bytes;
        Some(Self {
            can_add: can_add == 1,
            can_remove: can_remove == 1,
        })
    }

    /// Whether `bytes` is accepted by [`Self::decode`].
    const fn is_valid_encoding(bytes: &[u8; WIDTH_PERMISSIONS]) -> bool {
        matches!(bytes, [0, 1] | [1, 0] | [1, 1])
    }
}

/// The parameters used to initialize a delegate account.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Delegation {
    /// The delegate the account belongs to.
    pub delegate: Pubkey,
    /// What the delegate may do.
    pub permissions: Permissions,
}

/// A borrowed view over the bytes of a delegate account, split into its named
/// slots.
struct DelegateSlots<'a> {
    discriminator: &'a [u8; WIDTH_DISCRIMINATOR],
    delegate: &'a [u8; WIDTH_PUBKEY],
    permissions: &'a [u8; WIDTH_PERMISSIONS],
}

/// The mutable counterpart of [`DelegateSlots`], for in-place writes.
struct DelegateSlotsMut<'a> {
    discriminator: &'a mut [u8; WIDTH_DISCRIMINATOR],
    delegate: &'a mut [u8; WIDTH_PUBKEY],
    permissions: &'a mut [u8; WIDTH_PERMISSIONS],
}

/// Split a delegate account into its named slots.
#[inline]
fn delegate_slots(bytes: &[u8; WIDTH_DELEGATE]) -> DelegateSlots<'_> {
    let (discriminator, delegate, permissions) =
        array_refs![bytes, WIDTH_DISCRIMINATOR, WIDTH_PUBKEY, WIDTH_PERMISSIONS];
    DelegateSlots {
        discriminator,
        delegate,
        permissions,
    }
}

/// [`delegate_slots`] over a mutable delegate account, for in-place writes.
#[inline]
fn delegate_slots_mut(bytes: &mut [u8; WIDTH_DELEGATE]) -> DelegateSlotsMut<'_> {
    let (discriminator, delegate, permissions) =
        mut_array_refs![bytes, WIDTH_DISCRIMINATOR, WIDTH_PUBKEY, WIDTH_PERMISSIONS];
    DelegateSlotsMut {
        discriminator,
        delegate,
        permissions,
    }
}

/// A zero-copy accessor over a delegate account's canonical byte
/// representation: the discriminator byte, the delegate and the permissions.
///
/// `T` is the borrow backing it, anything that dereferences to the account's
/// bytes: `&[u8]` grants read access; `&mut [u8]` grants write access.
pub struct DelegateAccount<T>(T);

impl<T: Deref<Target = [u8]>> DelegateAccount<T> {
    /// Wrap an account's bytes, checking they are exactly a delegate account
    /// long, begin with the delegate discriminator and hold valid permissions.
    /// Every accessor relies on that guarantee not to panic.
    pub fn attach(bytes: T) -> Result<Self, ProgramError> {
        let account: &[u8; WIDTH_DELEGATE] = bytes
            .deref()
            .try_into()
            .map_err(|_| ProgramError::InvalidAccountData)?;
        let slots = delegate_slots(account);
        if slots.discriminator != &[DISCRIMINATOR] {
            return Err(ProgramError::InvalidAccountData);
        }
        if !Permissions::is_valid_encoding(slots.permissions) {
            return Err(ProgramError::InvalidAccountData);
        }
        Ok(Self(bytes))
    }

    fn bytes(&self) -> &[u8; WIDTH_DELEGATE] {
        self.0
            .deref()
            .try_into()
            .expect("delegate length is guaranteed by any constructor of `DelegateAccount`")
    }

    /// The delegate the account belongs to.
    pub fn delegate(&self) -> Pubkey {
        Pubkey::new_from_array(*delegate_slots(self.bytes()).delegate)
    }

    /// What the delegate may do.
    pub fn permissions(&self) -> Permissions {
        Permissions::decode(delegate_slots(self.bytes()).permissions)
            .expect("permissions are validated by any constructor of `DelegateAccount`")
    }
}

impl<T: DerefMut<Target = [u8]>> DelegateAccount<T> {
    /// Stamp a fresh delegate account into a zeroed account and return the
    /// accessor over it. Fails with `InvalidArgument` if the permissions grant
    /// nothing.
    pub fn initialize(mut bytes: T, args: &Delegation) -> Result<Self, ProgramError> {
        // `attach` rejects an empty permission set, so writing one would leave
        // an account no handler can read, which could never be closed.
        let Permissions {
            can_add,
            can_remove,
        } = args.permissions;
        if !(can_add || can_remove) {
            return Err(ProgramError::InvalidArgument);
        }
        {
            let account: &mut [u8; WIDTH_DELEGATE] = bytes
                .deref_mut()
                .try_into()
                .map_err(|_| ProgramError::InvalidAccountData)?;
            let slots = delegate_slots_mut(account);
            *slots.discriminator = [DISCRIMINATOR];
            *slots.delegate = args.delegate.to_bytes();
            *slots.permissions = args.permissions.encode();
        }
        Ok(Self(bytes))
    }
}

/// Test scaffolding for building delegate-account bytes, shared by this
/// crate's tests and other crates' via the `test-fixtures` feature.
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures {
    use proptest::prelude::*;
    use solana_pubkey::Pubkey;

    use super::{DelegateAccount, Delegation, Permissions, WIDTH_DELEGATE};

    /// The bytes of a delegate account initialized with `args`.
    pub fn delegate_account_bytes(args: &Delegation) -> [u8; WIDTH_DELEGATE] {
        let mut bytes = [0u8; WIDTH_DELEGATE];
        DelegateAccount::initialize(&mut bytes[..], args).expect("delegate fits");
        bytes
    }

    /// Delegate permissions granting only `can_add`.
    pub const ADD_ONLY: Permissions = Permissions {
        can_add: true,
        can_remove: false,
    };

    /// Delegate permissions granting only `can_remove`.
    pub const REMOVE_ONLY: Permissions = Permissions {
        can_add: false,
        can_remove: true,
    };

    /// Any valid [`Permissions`]: at least one is granted.
    pub fn arb_permissions() -> impl Strategy<Value = Permissions> {
        (any::<bool>(), any::<bool>())
            .prop_filter(
                "must grant at least one permission",
                |(can_add, can_remove)| *can_add || *can_remove,
            )
            .prop_map(|(can_add, can_remove)| Permissions {
                can_add,
                can_remove,
            })
    }

    /// Any valid [`Delegation`].
    pub fn arb_delegation() -> impl Strategy<Value = Delegation> {
        (any::<[u8; 32]>(), arb_permissions()).prop_map(|(delegate, permissions)| Delegation {
            delegate: Pubkey::new_from_array(delegate),
            permissions,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::ADD_ONLY;
    use super::*;
    use test_fixtures::key::pubkey_from_seed;

    /// A valid delegate account, for tests where its content doesn't matter.
    fn sample_delegate_bytes() -> [u8; WIDTH_DELEGATE] {
        fixtures::delegate_account_bytes(&Delegation {
            delegate: pubkey_from_seed("sample_delegate_bytes's arbitrary delegate"),
            permissions: ADD_ONLY,
        })
    }

    #[test]
    fn delegate_has_the_canonical_wire_layout() {
        assert_eq!(WIDTH_DELEGATE, 35);

        let bytes = fixtures::delegate_account_bytes(&Delegation {
            delegate: Pubkey::new_from_array([0x11; 32]),
            permissions: Permissions {
                can_add: false,
                can_remove: true,
            },
        });

        #[rustfmt::skip]
        let expected: [u8; WIDTH_DELEGATE] = [
            // discriminator (Delegate = 129)
            0x81,
            // delegate
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            // permissions (not can_add, can_remove)
            0x00, 0x01,
        ];
        assert_eq!(bytes, expected);
    }

    #[test]
    fn permissions_encode_one_byte_per_permission() {
        let cases = [
            (
                Permissions {
                    can_add: false,
                    can_remove: false,
                },
                [0x00, 0x00],
            ),
            (
                Permissions {
                    can_add: true,
                    can_remove: false,
                },
                [0x01, 0x00],
            ),
            (
                Permissions {
                    can_add: false,
                    can_remove: true,
                },
                [0x00, 0x01],
            ),
            (
                Permissions {
                    can_add: true,
                    can_remove: true,
                },
                [0x01, 0x01],
            ),
        ];
        for (permissions, bytes) in cases {
            assert_eq!(permissions.encode(), bytes, "{permissions:?}");
        }
    }

    #[test]
    fn permissions_decode_every_valid_encoding() {
        let cases = [
            (
                [0x01, 0x00],
                Permissions {
                    can_add: true,
                    can_remove: false,
                },
            ),
            (
                [0x00, 0x01],
                Permissions {
                    can_add: false,
                    can_remove: true,
                },
            ),
            (
                [0x01, 0x01],
                Permissions {
                    can_add: true,
                    can_remove: true,
                },
            ),
        ];
        for (bytes, permissions) in cases {
            assert_eq!(
                Permissions::decode(&bytes),
                Some(permissions),
                "{bytes:02x?}"
            );
        }
    }

    #[test]
    fn permissions_reject_an_empty_set() {
        assert_eq!(Permissions::decode(&[0x00, 0x00]), None);
    }

    #[test]
    fn permissions_reject_bytes_other_than_zero_or_one() {
        for any in 0..=u8::MAX {
            for invalid in 2..=u8::MAX {
                for bytes in [[any, invalid], [invalid, any]] {
                    assert_eq!(Permissions::decode(&bytes), None, "{bytes:02x?}");
                }
            }
        }
    }

    #[test]
    fn reads_the_delegate_and_permissions() {
        let delegate = pubkey_from_seed("delegate");
        let bytes = [
            &[DISCRIMINATOR][..],
            &delegate.to_bytes()[..],
            // permissions (can_add, not can_remove)
            &[0x01, 0x00][..],
        ]
        .concat();

        let account = DelegateAccount::attach(&bytes[..]).expect("valid delegate");
        assert_eq!(account.delegate(), delegate);
        assert_eq!(account.permissions(), ADD_ONLY);
    }

    #[test]
    fn attach_rejects_wrong_discriminator() {
        let mut bytes = sample_delegate_bytes();
        bytes[0] = SolverAuthorityAccount::State.discriminator();
        assert_eq!(
            DelegateAccount::attach(&bytes[..]).err(),
            Some(ProgramError::InvalidAccountData),
        );
    }

    #[test]
    fn attach_rejects_invalid_permissions() {
        let bytes = [
            &[DISCRIMINATOR][..],
            &pubkey_from_seed("delegate").to_bytes()[..],
            // permissions (nothing granted)
            &[0x00, 0x00][..],
        ]
        .concat();
        assert_eq!(
            DelegateAccount::attach(&bytes[..]).err(),
            Some(ProgramError::InvalidAccountData),
        );
    }

    #[test]
    fn initialize_rejects_empty_permissions() {
        let mut bytes = [0u8; WIDTH_DELEGATE];
        let args = Delegation {
            delegate: pubkey_from_seed("delegate"),
            permissions: Permissions {
                can_add: false,
                can_remove: false,
            },
        };
        assert_eq!(
            DelegateAccount::initialize(&mut bytes[..], &args).err(),
            Some(ProgramError::InvalidArgument),
        );
        assert_eq!(bytes, [0u8; WIDTH_DELEGATE], "nothing is written");
    }

    #[test]
    fn attach_rejects_too_short_buffer() {
        let bytes = sample_delegate_bytes();
        assert_eq!(
            DelegateAccount::attach(&bytes[..WIDTH_DELEGATE - 1]).err(),
            Some(ProgramError::InvalidAccountData),
        );
    }

    #[test]
    fn attach_rejects_too_long_buffer() {
        let mut bytes = sample_delegate_bytes().to_vec();
        bytes.push(0x01);
        assert_eq!(
            DelegateAccount::attach(&bytes[..]).err(),
            Some(ProgramError::InvalidAccountData),
        );
    }

    #[test]
    fn initialize_rejects_too_small_buffer() {
        let args = Delegation {
            delegate: pubkey_from_seed("delegate"),
            permissions: ADD_ONLY,
        };
        let mut bytes = [0u8; WIDTH_DELEGATE - 1];
        assert_eq!(
            DelegateAccount::initialize(&mut bytes[..], &args).err(),
            Some(ProgramError::InvalidAccountData),
        );
    }

    #[test]
    fn initialize_rejects_too_large_buffer() {
        let args = Delegation {
            delegate: pubkey_from_seed("delegate"),
            permissions: ADD_ONLY,
        };
        let mut bytes = [0u8; WIDTH_DELEGATE + 1];
        assert_eq!(
            DelegateAccount::initialize(&mut bytes[..], &args).err(),
            Some(ProgramError::InvalidAccountData),
        );
    }
}
