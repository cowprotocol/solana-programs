mod common;

#[test]
fn program_is_deployed_with_code() {
    let (svm, program_id, _) = common::setup();

    let account = svm
        .get_account(&program_id)
        .expect("program account should exist after loading");
    assert!(
        account.executable,
        "program account should be marked executable"
    );
    assert!(!account.data.is_empty(), "program account should hold code");
}
