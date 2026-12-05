use std::{path::PathBuf, process::Command};

/// A fresh directory made by `mktemp -d`.
///
/// mamediff is Unix-only, so shelling out to `mktemp` is enough to get a
/// directory nobody else uses.
fn scratch_dir() -> PathBuf {
    let output = Command::new("mktemp")
        .arg("-d")
        .output()
        .expect("`mktemp` is needed to run this test");
    assert!(output.status.success(), "`mktemp -d` failed");
    PathBuf::from(
        String::from_utf8(output.stdout)
            .expect("a UTF-8 path")
            .trim(),
    )
}

#[test]
fn failed_command_names_the_command_and_its_stderr() {
    let output = Command::new("git")
        .args(["nonsense-subcommand"])
        .output()
        .expect("`git` is needed to run this test");
    assert!(!output.status.success());

    let error = mamediff::error::Error::execute("git", &["nonsense-subcommand"], None, &output);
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
    let error =
        mamediff::error::Error::execute("git", &["apply", "--cached"], Some("patch"), &output);

    let message = error.to_string();
    assert!(
        message
            .starts_with("Failed to execute `$ cat .mamediff.error.input | git apply --cached`:"),
        "unexpected message: {message:?}"
    );

    // `dump_input` writes the rejected input into the directory it is given,
    // so that the failure can be reproduced by hand. The input outlives the
    // message: it is only written when asked for, not on every failure.
    let dir = scratch_dir();
    mamediff::error::Error::dump_input(&dir, "patch");
    assert_eq!(
        std::fs::read_to_string(dir.join(".mamediff.error.input"))
            .expect("the input should have been dumped"),
        "patch"
    );
    std::fs::remove_dir_all(&dir).expect("remove the scratch directory");
}

#[test]
fn a_plain_message_is_shown_as_it_is() {
    assert_eq!(
        mamediff::error::Error::new("unexpected diff line: x").to_string(),
        "unexpected diff line: x"
    );
}
