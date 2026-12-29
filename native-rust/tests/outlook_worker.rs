use std::process::Command;

fn worker(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_BuddyRust"))
        .arg("--outlook-reader").args(args).output().unwrap()
}

#[test]
fn rejects_invalid_requests() {
    for args in [["20250229", "20250301", "1"], ["20250101", "20250102", "365"]] {
        let result = worker(&args);
        assert_eq!(result.status.code(), Some(3));
        assert!(result.stdout.is_empty());
    }
}

#[test]
#[ignore = "run only on a Windows test VM without a running Outlook profile"]
fn no_outlook_profile() {
    let result = worker(&["20260101", "20260101", "42"]);
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
    assert!(result.stderr.is_empty());
}
