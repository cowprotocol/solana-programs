//! Program-derived addresses that a program must reject.

use solana_pubkey::Pubkey;

/// Find a non-canonical PDA for `seeds` under `program_id`: a bump strictly
/// below the canonical one that still derives an off-curve address. Such a PDA
/// is a legitimate derivation for the seed scheme, just not the canonical
/// address the program signs for. Returns the bump and its address.
pub fn find_noncanonical<const N: usize>(program_id: &Pubkey, seeds: [&[u8]; N]) -> (u8, Pubkey) {
    let (_canonical_pda, canonical_bump) = Pubkey::find_program_address(&seeds, program_id);
    (0..canonical_bump)
        .rev()
        .find_map(|bump| {
            let bump_seed = [bump];
            let mut signer_seeds = seeds.to_vec();
            signer_seeds.push(&bump_seed);
            Pubkey::create_program_address(&signer_seeds, program_id)
                .ok()
                .map(|address| (bump, address))
        })
        .expect("seeds must have a non-canonical off-curve bump")
}
