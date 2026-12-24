use std::io::IsTerminal as _;

use solana_hash::{Hash, MAX_BASE58_LEN};
use solana_pubkey::Pubkey;

pub fn print_summary(results: &[(&str, &dyn ToString)]) {
    let max_key_len = results
        .iter()
        .map(|(k, _)| k.len())
        .max()
        .unwrap_or_else(|| panic!("no summary data provided"));

    for (k, v) in results {
        println!("{:>max_key_len$} = {}", k, v.to_string())
    }
}

/// `address` as base58 for a list printed one per line.
///
/// Base58 addresses are up to [`MAX_BASE58_LEN`] chars, but the occasional
/// shorter one would be confusing for a human reader since it isn't sorted. We
/// right-pad if the output is a terminal, but not otherwise to be able to feed
/// the output to another CLI tool.
pub fn list_address(address: &Pubkey) -> String {
    if std::io::stdout().is_terminal() {
        format!("{:>MAX_BASE58_LEN$}", address.to_string())
    } else {
        address.to_string()
    }
}

/// Lists each offending input with why it was rejected.
pub fn print_failures(failures: &[(&str, &str)]) {
    print_summary(
        &failures
            .iter()
            .map(|(input, reason)| (*input, reason as &dyn ToString))
            .collect::<Vec<_>>(),
    );
}

/// An order UID as lowercase hex, the form
/// [`OrderArg`](super::parsing::OrderArg) parses. `Hash`'s own `Display` is
/// base58, which is not how order UIDs are spelled.
pub fn uid_hex(uid: &Hash) -> String {
    uid.as_bytes().iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uid_hex_spells_each_byte_as_two_lowercase_digits_in_order() {
        // 0x00, 0x08, ..., 0xf8: covers zero-padding, letters, and byte order.
        let uid = Hash::new_from_array(std::array::from_fn(|i| (i * 8) as u8));
        assert_eq!(
            uid_hex(&uid),
            "0008101820283038404850586068707880889098a0a8b0b8c0c8d0d8e0e8f0f8",
        );
    }
}
