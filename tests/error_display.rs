use std::process::Command;

use mamediff::error::Error;

#[test]
fn failed_command_names_the_command_and_its_stderr() {
    let output = Command::new("git")
        .args(["nonsense-subcommand"])
        .output()
        .expect("`git` is needed to run this test");
    assert!(!output.status.success());

    let error = Error::execute("git", &["nonsense-subcommand"], None, &output);
    let message = error.to_string();
    assert!(
        message.starts_with("Failed to execute `$ git nonsense-subcommand`:\n"),
        "unexpected message: {message:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.ends_with(&format!("{stderr}\n")),
        "the stderr should be the last thing shown: {message:?}"
    );
}

#[test]
fn input_is_named_as_a_cat_pipe_and_dumped_on_request() {
    let output = Command::new("git")
        .args(["nonsense-subcommand"])
        .output()
        .expect("`git` is needed to run this test");
    let error = Error::execute("git", &["apply", "--cached"], Some("patch"), &output);

    let message = error.to_string();
    assert!(
        message
            .starts_with("Failed to execute `$ cat .mamediff.error.input | git apply --cached`:"),
        "unexpected message: {message:?}"
    );

    // `dump_input` writes the rejected input into the directory it is given,
    // so that the failure can be reproduced by hand. The input outlives the
    // message: it is only written when asked for, not on every failure.
    let dir = tempfile::tempdir().expect("failed to create a temporary directory");
    Error::dump_input(dir.path(), "patch");
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".mamediff.error.input"))
            .expect("the input should have been dumped"),
        "patch"
    );
}

#[test]
fn a_plain_message_is_shown_as_it_is() {
    assert_eq!(
        Error::new("unexpected diff line: x").to_string(),
        "unexpected diff line: x"
    );
}
