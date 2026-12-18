use litesvm::LiteSVM;
use test_utils::util::keys::unique_pubkey;

const PROGRAM_SO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/deploy/cow_solver_authority.so"
);

#[test]
fn program_is_deployed_with_code() {
    let mut svm = LiteSVM::new();
    let program_id = unique_pubkey();
    svm.add_program_from_file(program_id, PROGRAM_SO)
        .expect("compiled program .so not found, run `just solver-authority::build` first");

    let account = svm
        .get_account(&program_id)
        .expect("program account should exist after loading");
    assert!(
        account.executable,
        "program account should be marked executable"
    );
    assert!(!account.data.is_empty(), "program account should hold code");
}
