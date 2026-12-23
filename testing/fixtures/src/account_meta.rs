//! Assertions on the [`AccountMeta`]s an instruction builder emits.

use solana_instruction::AccountMeta;
use solana_pubkey::Pubkey;

#[track_caller]
pub fn assert_writable_signer(account: &AccountMeta, pubkey: Pubkey) {
    assert_eq!(account.pubkey, pubkey, "unexpected account pubkey");
    assert!(account.is_writable, "{} should be writable", account.pubkey);
    assert!(account.is_signer, "{} should be a signer", account.pubkey);
}

#[track_caller]
pub fn assert_writable_nonsigner(account: &AccountMeta, pubkey: Pubkey) {
    assert_eq!(account.pubkey, pubkey, "unexpected account pubkey");
    assert!(account.is_writable, "{} should be writable", account.pubkey);
    assert!(
        !account.is_signer,
        "{} should not be a signer",
        account.pubkey
    );
}

#[track_caller]
pub fn assert_readonly_signer(account: &AccountMeta, pubkey: Pubkey) {
    assert_eq!(account.pubkey, pubkey, "unexpected account pubkey");
    assert!(
        !account.is_writable,
        "{} should be read-only",
        account.pubkey
    );
    assert!(account.is_signer, "{} should be a signer", account.pubkey);
}

#[track_caller]
pub fn assert_readonly_nonsigner(account: &AccountMeta, pubkey: Pubkey) {
    assert_eq!(account.pubkey, pubkey, "unexpected account pubkey");
    assert!(
        !account.is_writable,
        "{} should be read-only",
        account.pubkey
    );
    assert!(
        !account.is_signer,
        "{} should not be a signer",
        account.pubkey
    );
}
