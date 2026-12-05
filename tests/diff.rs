//! Tests for parsing `git diff` output through the public API.

use std::str::FromStr;

#[test]
fn chunks() -> mamediff::error::Result<()> {
    let text = r#"diff --git a/src/git.rs b/src/git.rs
index e3bdb24..dd04db5 100644
--- a/src/git.rs
+++ b/src/git.rs
@@ -91,7 +91,7 @@ impl FromStr for LineDiff {
     fn from_str(s: &str) -> mamediff::error::Result<Self, Self::Err> {
         match s.chars().next() {
             Some('-') => Ok(Self::Old(s[1..].to_owned())),
-            Some('+') => Ok(Self::New(s[1..].to_owned())),
+            Some('++') => Ok(Self::New(s[1..].to_owned())),
             Some(' ') => Ok(Self::Both(s[1..].to_owned())),
             _ => Err(Error::new(format!("Unexpected diff line: {s}"))),
         }"#;

    let diff = mamediff::diff::Diff::from_str(text)?;
    assert_eq!(diff.files.len(), 1);
    assert!(matches!(
        diff.files[0],
        mamediff::diff::FileDiff::Update { .. }
    ));

    let text = r#"diff --git a/Cargo.toml b/C.toml
similarity index 100%
rename from Cargo.toml
rename to C.toml
diff --git a/Cargo.lock b/Cargo.lock
old mode 100644
new mode 100755
diff --git a/README.md b/README.md
deleted file mode 100644
index 977a212..0000000
--- a/README.md
+++ /dev/null
@@ -1,2 +0,0 @@
-mamediff
-========
diff --git a/foo b/foo
new file mode 100644
index 0000000..e69de29
diff --git a/lib.rs b/lib.rs
new file mode 100644
index 0000000..c2bf1c3
--- /dev/null
+++ b/lib.rs
@@ -0,0 +1 @@
+pub mod git;"#;

    let diff = mamediff::diff::Diff::from_str(text)?;
    assert_eq!(diff.files.len(), 5);
    assert!(matches!(
        diff.files[0],
        mamediff::diff::FileDiff::Rename { .. }
    ));
    assert!(matches!(
        diff.files[1],
        mamediff::diff::FileDiff::Chmod { .. }
    ));
    assert!(matches!(
        diff.files[2],
        mamediff::diff::FileDiff::Delete { .. }
    ));
    assert!(matches!(
        diff.files[3],
        mamediff::diff::FileDiff::New { .. }
    ));
    assert!(matches!(
        diff.files[4],
        mamediff::diff::FileDiff::New { .. }
    ));

    let text = r#"diff --git a/Cargo.lock b/Cargo.lock
old mode 100755
new mode 100644
index 1961029..12ecda3
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -8,7 +8,6 @@ version = "0.6.18"
 source = "registry+https://github.com/rust-lang/crates.io-index"
 checksum = "8acc5369981196006228e28809f761875c0327210a891e941f4c683b3a99529b"
 dependencies = [
- "anstyle",
  "anstyle-parse",
  "anstyle-query",
  "anstyle-wincon","#;

    let diff = mamediff::diff::Diff::from_str(text)?;
    assert_eq!(diff.files.len(), 1);
    assert!(matches!(
        diff.files[0],
        mamediff::diff::FileDiff::Update { .. }
    ));

    let text = r#"diff --git a/ls b/ls
new file mode 100755
index 0000000..baec60b
Binary files /dev/null and b/ls differ"#;

    let diff = mamediff::diff::Diff::from_str(text)?;
    assert_eq!(diff.files.len(), 1);
    assert!(matches!(
        diff.files[0],
        mamediff::diff::FileDiff::New { .. }
    ));

    let text = r#"diff --git a/ls b/ls
index baec60b..a53cdf4 100755
Binary files a/ls and b/ls differ"#;

    let diff = mamediff::diff::Diff::from_str(text)?;
    assert_eq!(diff.files.len(), 1);
    assert!(matches!(
        diff.files[0],
        mamediff::diff::FileDiff::Update { .. }
    ));

    let text = r#"diff --git a/src/.#diff.rs b/src/.#diff.rs
new file mode 120000
index 0000000..684e22a
--- /dev/null
+++ b/src/.#diff.rs
@@ -0,0 +1 @@
+u0_a327@localhost.11073
\ No newline at end of file"#;

    let diff = mamediff::diff::Diff::from_str(text)?;
    assert_eq!(diff.files.len(), 1);
    assert!(matches!(
        diff.files[0],
        mamediff::diff::FileDiff::New { .. }
    ));

    let text = r#"diff --git a/src/foo_file.rs b/src/foo.rs
similarity index 96%
rename from src/foo_file.rs
rename to src/foo.rs
index d33f81c..fce276a 100644
--- a/src/foo_file.rs
+++ b/src/foo.rs
@@ -9,6 +9,6 @@ use serde::Deserialize;
 use crate;
 #[derive(Debug, Clone, Deserialize)]
-pub struct Foo {
+pub struct FooMetadata {
     #[serde(default)]
     pub bar: bool,
     pub baz: bool,"#;
    let diff = mamediff::diff::Diff::from_str(text)?;
    assert_eq!(diff.files.len(), 1);
    assert!(matches!(
        diff.files[0],
        mamediff::diff::FileDiff::Rename { .. }
    ));

    let text = r#"diff --git a/ci.yml b/ci.yml
index 315f0d6..04f0902 100644
--- a/ci.yml
+++ b/ci.yml
@@ -10,9 +10,9 @@ jobs:
   check:
     strategy:
       matrix:
-        toolchain: [stable, beta, nightly]
+        toolchain: stable
     runs-on: ubuntu
     steps:
       - uses: actions/checkout@v4
       - run: rustup install ${{ matrix.toolchain }}
-      - run: cargo check --all
\ No newline at end of file
+      - run: cargo check --all"#;
    let diff = mamediff::diff::Diff::from_str(text)?;
    assert_eq!(diff.files.len(), 1);
    assert!(matches!(
        diff.files[0],
        mamediff::diff::FileDiff::Update { .. }
    ));

    Ok(())
}
