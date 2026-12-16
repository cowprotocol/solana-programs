//! Corrupting otherwise-valid instructions.

use solana_sdk::{instruction::Instruction, pubkey::Pubkey};

/// In `instruction`, repoint the account currently set to `from` at `to`. Tests
/// use it to corrupt one account of an otherwise-valid instruction; it panics if
/// `instruction` doesn't reference `from`, so a stale swap fails loudly rather
/// than silently testing nothing.
#[track_caller]
pub fn replace_first_matching_account(instruction: &mut Instruction, from: &Pubkey, to: Pubkey) {
    let meta = instruction
        .accounts
        .iter_mut()
        .find(|meta| meta.pubkey == *from)
        .unwrap_or_else(|| panic!("instruction should reference {from}"));
    meta.pubkey = to;
}

/// In `instruction`, clear the signer flag on every account set to `key`. All of
/// them, since a single remaining signer meta would still have the account sign
/// once the message is compiled. Panics if none of them was a signer, so a stale
/// strip fails loudly rather than silently testing nothing.
#[track_caller]
pub fn strip_signer(instruction: &mut Instruction, key: &Pubkey) {
    let mut stripped = false;
    for meta in instruction
        .accounts
        .iter_mut()
        .filter(|meta| meta.pubkey == *key)
    {
        stripped |= meta.is_signer;
        meta.is_signer = false;
    }
    assert!(stripped, "instruction should have {key} as a signer");
}
