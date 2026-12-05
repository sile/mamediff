#![warn(missing_docs)]
#![deny(unsafe_code)]
//! `mamediff` is a TUI editor for reviewing unstaged and staged Git changes.

/// Key bindings and the actions they produce.
pub mod action;
/// The event loop that owns the terminal and the diff view.
pub mod app;
/// A minimal cell-buffer drawing surface.
pub mod canvas;
/// Parsing of `git diff` output into a tree of files, chunks, and lines.
pub mod diff;
/// The error type shared by the parsing and Git layers.
pub mod error;
/// Thin wrappers around the `git` command line.
pub mod git;
/// The widget that draws the diff tree and tracks the cursor.
pub mod widget_diff_tree;
/// The widget that draws the key legend.
pub mod widget_legend;
