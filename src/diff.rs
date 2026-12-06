use std::{
    iter::Peekable,
    path::{Path, PathBuf},
    str::{FromStr, Lines},
};

use crate::{
    error::{Error, Result},
    git,
};

/// A parsed `git diff` output.
#[derive(Debug, Default, Clone)]
pub struct Diff {
    /// The files the diff touches, in the order `git` printed them.
    pub files: Vec<FileDiff>,
}

impl Diff {
    /// Renders the diff back into the patch text `git apply` accepts.
    ///
    /// Binary files are re-read from the working tree through [`crate::git`],
    /// because `git diff` prints only a placeholder for them.
    pub fn to_patch(&self) -> Result<String> {
        let mut patch = String::new();
        for file in &self.files {
            patch.push_str(&file.to_patch()?);
        }
        Ok(patch)
    }
}

impl FromStr for Diff {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let mut lines = s.lines().peekable();
        let mut file_diffs = Vec::new();
        while let Some(file_diff) = FileDiff::parse(&mut lines)? {
            file_diffs.push(file_diff);
        }
        Ok(Self { files: file_diffs })
    }
}

/// One line of a hunk, tagged with the side it belongs to.
#[derive(Debug, Clone)]
pub enum LineDiff {
    /// A line only the old file has.
    Old(String),
    /// A line only the new file has.
    New(String),
    /// A line both files share.
    Both(String),
    /// The `\ No newline at end of file` marker.
    NoNewlineAtEndOfFile,
}

impl FromStr for LineDiff {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.chars().next() {
            Some('-') => Ok(Self::Old(s[1..].to_owned())),
            Some('+') => Ok(Self::New(s[1..].to_owned())),
            Some(' ') => Ok(Self::Both(s[1..].to_owned())),
            _ if s == "\\ No newline at end of file" => Ok(Self::NoNewlineAtEndOfFile),
            _ => Err(Error::new(format!("Unexpected diff line: {s}"))),
        }
    }
}

impl std::fmt::Display for LineDiff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LineDiff::Old(s) => write!(f, "-{s}"),
            LineDiff::New(s) => write!(f, "+{s}"),
            LineDiff::Both(s) => write!(f, " {s}"),
            LineDiff::NoNewlineAtEndOfFile => write!(f, "\\ No newline at end of file"),
        }
    }
}

/// One `@@ … @@` hunk of a text diff.
#[derive(Debug, Clone)]
pub struct ChunkDiff {
    /// The first line of the hunk in the old file.
    pub old_start_line_number: usize,
    /// The first line of the hunk in the new file.
    pub new_start_line_number: usize,
    /// The text after the second `@@`, which `git` uses for the enclosing
    /// function or section.
    pub start_line: Option<String>,
    /// The lines of the hunk, in file order.
    pub lines: Vec<LineDiff>,
}

impl ChunkDiff {
    fn added_lines(&self) -> usize {
        self.lines
            .iter()
            .filter(|d| matches!(d, LineDiff::New(_)))
            .count()
    }

    fn removed_lines(&self) -> usize {
        self.lines
            .iter()
            .filter(|d| matches!(d, LineDiff::Old(_)))
            .count()
    }

    /// Builds the diff that stages or discards just the line at `index`.
    ///
    /// Every other line is turned into a context line: an old line becomes
    /// shared when staging (`reverse` is false) and a new line becomes shared
    /// when discarding (`reverse` is true), so that applying the returned
    /// diff leaves the lines other than `index` alone.
    pub fn get_line_chunk(&self, index: usize, reverse: bool) -> Option<Self> {
        if index >= self.lines.len() {
            return None;
        }

        let mut lines = Vec::new();
        for (i, line) in self.lines.iter().enumerate() {
            if i == index {
                lines.push(line.clone());
                continue;
            }

            match line {
                LineDiff::Old(s) if !reverse => {
                    lines.push(LineDiff::Both(s.clone()));
                }
                LineDiff::New(s) if reverse => {
                    lines.push(LineDiff::Both(s.clone()));
                }
                LineDiff::Both(_) => {
                    lines.push(line.clone());
                }
                _ => {}
            }
        }

        let start = if !reverse {
            self.old_start_line_number
        } else {
            self.new_start_line_number
        };
        Some(Self {
            old_start_line_number: start,
            new_start_line_number: start,
            start_line: self.start_line.clone(),
            lines,
        })
    }

    /// Wraps this hunk in a synthetic [`Diff`] for `path`, filled in with
    /// placeholder hashes and mode so that it can be handed to `git apply`.
    pub fn to_diff(&self, path: &Path) -> Diff {
        let file_diff = FileDiff::Update {
            path: path.to_path_buf(),
            old_hash: "0000000".to_owned(), // dummy
            new_hash: "0000000".to_owned(), // dummy
            old_mode: None,
            new_mode: Mode(0), // dummy
            content: ContentDiff::Text {
                chunks: vec![self.clone()],
            },
        };
        Diff {
            files: vec![file_diff],
        }
    }

    /// The `@@ … @@` line that heads this hunk.
    pub fn head_line(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!(
            "@@ -{},{} +{},{} @@",
            self.old_start_line_number,
            self.old_rows(),
            self.new_start_line_number,
            self.new_rows()
        ));
        if let Some(line) = &self.start_line {
            s.push(' ');
            s.push_str(line);
        }
        s
    }

    fn old_rows(&self) -> usize {
        self.lines
            .iter()
            .filter(|line| matches!(line, LineDiff::Both(_) | LineDiff::Old(_)))
            .count()
    }

    fn new_rows(&self) -> usize {
        self.lines
            .iter()
            .filter(|line| matches!(line, LineDiff::Both(_) | LineDiff::New(_)))
            .count()
    }

    fn parse(lines: &mut Peekable<Lines>) -> Result<Option<Self>> {
        let Some(line) = lines.peek() else {
            return Ok(None);
        };
        if line.starts_with("diff ") {
            return Ok(None);
        }
        let line = lines.next().expect("infallible");

        if !line.starts_with("@@ -") {
            return Err(Error::new(format!("unexpected diff line: {line}")));
        }

        let (range_end, start_line) = if line.ends_with(" @@") {
            (line.len() - 3, None)
        } else {
            let range_end = line
                .find(" @@ ")
                .ok_or_else(|| Error::new(format!("unexpected diff chunk head line: {line:?}")))?;
            let start_line = line[range_end + " @@ ".len()..].to_owned();
            (range_end, Some(start_line))
        };

        let range = &line["@@ -".len()..range_end];
        let (old_range, new_range) = range
            .split_once(" +")
            .ok_or_else(|| Error::new(format!("unexpected diff chunk head line: {line:?}")))?;
        let old_range = LineRange::from_str(old_range)?;
        let new_range = LineRange::from_str(new_range)?;

        let mut line_diffs = Vec::new();
        while lines
            .peek()
            .and_then(|line| line.chars().next())
            .is_some_and(|c| matches!(c, ' ' | '-' | '+' | '\\'))
        {
            let line = lines.next().expect("infallible");
            let diff = LineDiff::from_str(line)?;
            line_diffs.push(diff);
        }

        Ok(Some(Self {
            old_start_line_number: old_range.start,
            new_start_line_number: new_range.start,
            start_line,
            lines: line_diffs,
        }))
    }
}

impl std::fmt::Display for ChunkDiff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "@@ -{},{} +{},{} @@",
            self.old_start_line_number,
            self.old_rows(),
            self.new_start_line_number,
            self.new_rows()
        )?;
        if let Some(start) = &self.start_line {
            write!(f, " {start}")?;
        }
        writeln!(f)?;

        for line in &self.lines {
            writeln!(f, "{line}")?;
        }

        Ok(())
    }
}

/// The body of a file diff.
#[derive(Debug, Clone)]
pub enum ContentDiff {
    /// A text diff made of hunks.
    Text {
        /// The hunks of the file, in file order.
        chunks: Vec<ChunkDiff>,
    },
    /// A binary file, which `git` shows only as a placeholder.
    Binary,
    /// A text file the diff carries no hunk for, such as an empty new file.
    Empty,
}

impl ContentDiff {
    fn chunks(&self) -> &[ChunkDiff] {
        match self {
            ContentDiff::Text { chunks } => chunks,
            ContentDiff::Binary | ContentDiff::Empty => &[],
        }
    }

    fn parse(lines: &mut Peekable<Lines>) -> Result<Self> {
        if lines.peek().is_none_or(|line| line.starts_with("diff ")) {
            return Ok(Self::Empty);
        }

        let line = lines.next().expect("infallible");
        if line.starts_with("Binary files ") {
            return Ok(Self::Binary);
        }

        if !line.starts_with("--- ") {
            return Err(Error::new(format!("unexpected diff line: {line}")));
        }

        let Some(line) = lines.next() else {
            return Err(Error::new("unexpected end of diff (expected `+++` line)"));
        };
        if !line.starts_with("+++ ") {
            return Err(Error::new(format!("unexpected diff line: {line}")));
        }

        let mut chunks = Vec::new();
        while let Some(chunk) = ChunkDiff::parse(lines)? {
            chunks.push(chunk);
        }

        Ok(Self::Text { chunks })
    }
}

impl std::fmt::Display for ContentDiff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ContentDiff::Text { chunks } => {
                for chunk in chunks {
                    write!(f, "{chunk}")?;
                }
            }
            ContentDiff::Binary | ContentDiff::Empty => {}
        }
        Ok(())
    }
}

/// One file touched by the diff, in the shape `git diff` describes it.
#[derive(Debug, Clone)]
pub enum FileDiff {
    /// A file that did not exist before.
    New {
        /// The path of the added file.
        path: PathBuf,
        /// The blob hash of the added content.
        hash: String,
        /// The mode of the added file.
        mode: Mode,
        /// The content the diff carries for the file.
        content: ContentDiff,
    },
    /// A file that no longer exists.
    Delete {
        /// The path of the deleted file.
        path: PathBuf,
        /// The blob hash the file had.
        hash: String,
        /// The mode the file had.
        mode: Mode,
        /// The content the diff carries for the file.
        content: ContentDiff,
    },
    /// A file whose content changed.
    Update {
        /// The path of the file.
        path: PathBuf,
        /// The blob hash before the change.
        old_hash: String,
        /// The blob hash after the change.
        new_hash: String,
        /// The mode before the change, if the diff names one.
        old_mode: Option<Mode>,
        /// The mode after the change.
        new_mode: Mode,
        /// The content the diff carries for the file.
        content: ContentDiff,
    },
    /// A file that moved, possibly with content changes too.
    Rename {
        /// The path the file came from.
        old_path: PathBuf,
        /// The path the file moved to.
        new_path: PathBuf,
        /// How much of the old content the new file keeps.
        similarity_index: SimilarityIndexHeaderLine,
        /// The content the diff carries for the file, if any.
        content: Option<ContentDiff>,
    },
    /// A file whose executable bit or other mode bits changed.
    Chmod {
        /// The path of the file.
        path: PathBuf,
        /// The mode before the change.
        old_mode: Mode,
        /// The mode after the change.
        new_mode: Mode,
    },
    /// A file whose changes the diff carries in a form mamediff cannot read,
    /// such as the `diff --cc` of a file with unresolved conflicts.
    ///
    /// It draws one row saying so and nothing below it: the diff the file has
    /// is not one mamediff can show, stage, or discard, and an input it cannot
    /// read is not one it should refuse to open.
    Unreadable {
        /// The path of the file.
        path: PathBuf,
        /// Why the diff cannot be read, shown to the user.
        reason: String,
        /// The header line that introduced the block, such as `diff --cc`.
        header: String,
    },
}

impl FileDiff {
    /// The number of lines the change removes.
    pub fn removed_lines(&self) -> usize {
        self.chunks().iter().map(|c| c.removed_lines()).sum()
    }

    /// The number of lines the change adds.
    pub fn added_lines(&self) -> usize {
        self.chunks().iter().map(|c| c.added_lines()).sum()
    }

    /// Wraps this file in a synthetic [`Diff`] holding only this file.
    pub fn to_diff(&self) -> Diff {
        Diff {
            files: vec![self.clone()],
        }
    }

    /// The path the file is known by after the change.
    pub fn path(&self) -> &PathBuf {
        match self {
            FileDiff::New { path, .. }
            | FileDiff::Delete { path, .. }
            | FileDiff::Update { path, .. }
            | FileDiff::Rename { new_path: path, .. }
            | FileDiff::Chmod { path, .. }
            | FileDiff::Unreadable { path, .. } => path,
        }
    }

    /// The hunks the diff carries for this file, which is empty for a mode
    /// change, a rename that moved no content, and a file whose diff is
    /// unreadable.
    pub fn chunks(&self) -> &[ChunkDiff] {
        match self {
            FileDiff::Update { content, .. }
            | FileDiff::New { content, .. }
            | FileDiff::Delete { content, .. }
            | FileDiff::Rename {
                content: Some(content),
                ..
            } => content.chunks(),
            FileDiff::Rename { .. } | FileDiff::Chmod { .. } | FileDiff::Unreadable { .. } => &[],
        }
    }

    /// Whether the file's changes can be staged, discarded, or unstaged.
    ///
    /// A file whose diff is unreadable is answered with `false`, because the
    /// patch that staging builds comes from hunks this file does not have.
    pub fn can_alter(&self) -> bool {
        !matches!(self, Self::Unreadable { .. })
    }

    fn parse(lines: &mut Peekable<Lines>) -> Result<Option<Self>> {
        let Some(line) = lines.next() else {
            return Ok(None);
        };

        if let Some(header) = COMBINED_DIFF_HEADERS.iter().find(|h| line.starts_with(*h)) {
            return Self::parse_unreadable(lines, line, header);
        }

        // A conflicted file with no change of its own on either side gets no
        // diff of any shape: the staged side lists it as one unmerged line and
        // the combined shapes above do not appear at all, so this is the row
        // the reader needs when the conflict is that they have not opened the
        // file yet.
        if let Some(path) = line.strip_prefix("* Unmerged path ") {
            let path = PathBuf::from(path);
            while lines.peek().is_some_and(|line| !is_file_header(line)) {
                lines.next();
            }
            return Ok(Some(Self::Unreadable {
                path,
                reason: "an unmerged path, which `git diff` does not describe".to_owned(),
                header: "* Unmerged path".to_owned(),
            }));
        }

        let path = if let Some(line) = line.strip_prefix("diff --git a/") {
            let path = line
                .split(' ')
                .next()
                .expect("split always yields at least one item");
            PathBuf::from(path)
        } else if let Some(line) = line.strip_prefix("diff --git \"a/") {
            let path = line
                .split("\" ")
                .next()
                .expect("split always yields at least one item");
            git::parse_escaped_path(path)?
        } else {
            return Err(Error::new(format!("unexpected git diff line: {line}")));
        };

        let Some(line) = lines.next() else {
            return Err(Error::new(format!(
                "unexpected end of diff for {}",
                path.display()
            )));
        };
        let this = if line.starts_with(IndexHeaderLine::PREFIX) {
            let index = IndexHeaderLine::from_str(line)?;
            Self::parse_with_index(lines, path, index, None)?
        } else if line.starts_with(NewFileModeHeaderLine::PREFIX) {
            let new_file_mode = NewFileModeHeaderLine::from_str(line)?;
            Self::parse_with_new_file_mode(lines, path, new_file_mode)?
        } else if line.starts_with(DeletedFileModeHeaderLine::PREFIX) {
            let deleted_file_mode = DeletedFileModeHeaderLine::from_str(line)?;
            Self::parse_with_deleted_file_mode(lines, path, deleted_file_mode)?
        } else if line.starts_with(OldModeHeaderLine::PREFIX) {
            let old_mode = OldModeHeaderLine::from_str(line)?;
            Self::parse_with_old_mode(lines, path, old_mode)?
        } else if line.starts_with(SimilarityIndexHeaderLine::PREFIX) {
            let similarity_index = SimilarityIndexHeaderLine::from_str(line)?;
            Self::parse_with_similarity_index(lines, path, similarity_index)?
        } else {
            return Err(Error::new(format!("Unexpected diff header line: {line:?}")));
        };
        Ok(Some(this))
    }

    /// Reads a block mamediff cannot parse as one unreadable file.
    ///
    /// The rest of the block is skipped up to the next file header, so the
    /// files around it are still read: one input this parser does not know is
    /// not a reason to stop reading the rest.
    fn parse_unreadable(
        lines: &mut Peekable<Lines>,
        header_line: &str,
        header: &str,
    ) -> Result<Option<Self>> {
        // Unlike `diff --git`, a combined diff carries one path, and `git`
        // writes it without the `a/` prefix unless `--default-prefix` or a
        // configured prefix asks for one; either is read as the file it names.
        //
        // The path is quoted when it holds a byte `git` will not print, and
        // the closing quote is not part of the name -- a path cannot hold one,
        // so the first one ends it -- and the escapes inside are a byte that
        // [`git::parse_escaped_path`] decodes.
        let rest = header_line.strip_prefix(header).unwrap_or_default().trim();
        let quoted = rest.starts_with('"');
        let rest = rest
            .trim_start_matches('"')
            .split('"')
            .next()
            .unwrap_or(rest);
        let rest = rest.split(' ').next().unwrap_or(rest);
        let rest = rest.strip_prefix("a/").unwrap_or(rest);
        let path = if quoted {
            git::parse_escaped_path(rest)?
        } else {
            PathBuf::from(rest)
        };

        while lines.peek().is_some_and(|line| !is_file_header(line)) {
            lines.next();
        }

        let reason = if header == COMBINED_DIFF_HEADERS[0] {
            "unresolved conflicts, which `git diff --cc` describes".to_owned()
        } else {
            "a combined diff of a merge".to_owned()
        };
        Ok(Some(Self::Unreadable {
            path,
            reason,
            header: header.trim_end().to_owned(),
        }))
    }

    fn parse_with_similarity_index(
        lines: &mut Peekable<Lines>,
        path: PathBuf,
        similarity_index: SimilarityIndexHeaderLine,
    ) -> Result<Self> {
        let rename_from = RenameFromHeaderLine::from_str(take_line(lines)?)?;

        let rename_to = RenameToHeaderLine::from_str(take_line(lines)?)?;

        let content = if lines
            .peek()
            .is_some_and(|l| l.starts_with(IndexHeaderLine::PREFIX))
        {
            let index = IndexHeaderLine::from_str(take_line(lines)?)?;
            let Self::Update { content, .. } = Self::parse_with_index(lines, path, index, None)?
            else {
                return Err(Error::new("unexpected diff line"));
            };
            Some(content)
        } else {
            None
        };

        Ok(Self::Rename {
            old_path: rename_from.path,
            new_path: rename_to.path,
            similarity_index,
            content,
        })
    }

    fn parse_with_old_mode(
        lines: &mut Peekable<Lines>,
        path: PathBuf,
        old_mode: OldModeHeaderLine,
    ) -> Result<Self> {
        let new_mode = NewModeHeaderLine::from_str(take_line(lines)?)?;

        if lines.peek().is_some_and(|line| line.starts_with("diff")) {
            return Ok(Self::Chmod {
                path,
                old_mode: old_mode.mode,
                new_mode: new_mode.mode,
            });
        }

        let Some(line) = lines.next() else {
            return Ok(Self::Chmod {
                path,
                old_mode: old_mode.mode,
                new_mode: new_mode.mode,
            });
        };
        let mut index = IndexHeaderLine::from_str(line)?;
        if index.mode.is_some() {
            return Err(Error::new(format!(
                "unexpected index line with a mode: {line:?}"
            )));
        }
        index.mode = Some(new_mode.mode);

        Self::parse_with_index(lines, path, index, Some(old_mode.mode))
    }

    fn parse_with_new_file_mode(
        lines: &mut Peekable<Lines>,
        path: PathBuf,
        new_file_mode: NewFileModeHeaderLine,
    ) -> Result<Self> {
        let index = IndexHeaderLine::from_str(take_line(lines)?)?;
        if index.mode.is_some() {
            return Err(Error::new(
                "unexpected mode in the index line of an added file",
            ));
        }
        if index.old_hash.parse::<u32>() != Ok(0) {
            return Err(Error::new(format!(
                "unexpected added file's old hash: {}",
                index.old_hash
            )));
        }

        let content = ContentDiff::parse(lines)?;
        Ok(Self::New {
            path,
            hash: index.new_hash,
            mode: new_file_mode.mode,
            content,
        })
    }

    fn parse_with_deleted_file_mode(
        lines: &mut Peekable<Lines>,
        path: PathBuf,
        deleted_file_mode: DeletedFileModeHeaderLine,
    ) -> Result<Self> {
        let index = IndexHeaderLine::from_str(take_line(lines)?)?;
        if index.mode.is_some() {
            return Err(Error::new(
                "unexpected mode in the index line of a deleted file",
            ));
        }
        if index.new_hash.parse::<u32>() != Ok(0) {
            return Err(Error::new(format!(
                "unexpected deleted file's new hash: {}",
                index.new_hash
            )));
        }

        let content = ContentDiff::parse(lines)?;
        Ok(Self::Delete {
            path,
            hash: index.old_hash,
            mode: deleted_file_mode.mode,
            content,
        })
    }

    fn parse_with_index(
        lines: &mut Peekable<Lines>,
        path: PathBuf,
        index: IndexHeaderLine,
        old_mode: Option<Mode>,
    ) -> Result<Self> {
        let content = ContentDiff::parse(lines)?;
        Ok(Self::Update {
            path,
            old_hash: index.old_hash,
            new_hash: index.new_hash,
            old_mode,
            new_mode: index
                .mode
                .ok_or_else(|| Error::new("missing mode in the index line"))?,
            content,
        })
    }

    fn to_patch(&self) -> Result<String> {
        let mut patch = String::new();
        match self {
            FileDiff::New {
                path,
                mode,
                content,
                ..
            } => {
                if let ContentDiff::Binary = content {
                    let diff = git::new_file_diff(path, true)?;
                    patch.push_str(&diff);
                } else {
                    let path = path.display();
                    patch.push_str(&format!("diff --git a/{path} b/{path}\n"));
                    patch.push_str(&format!("new file mode {mode}\n"));
                    if !matches!(content, ContentDiff::Empty) {
                        patch.push_str(&format!("{content}\n"));
                    }
                }
            }
            FileDiff::Delete {
                path,
                mode,
                content,
                ..
            } => {
                if let ContentDiff::Binary = content {
                    let diff = git::binary_file_diff(path)?;
                    patch.push_str(&diff);
                } else {
                    let path = path.display();
                    patch.push_str(&format!("diff --git a/{path} b/{path}\n"));
                    patch.push_str(&format!("deleted file mode {mode}\n"));
                    patch.push_str(&format!("{content}\n"));
                }
            }
            FileDiff::Update {
                path,
                old_mode,
                new_mode,
                content,
                ..
            } => {
                if let ContentDiff::Binary = content {
                    let diff = git::binary_file_diff(path)?;
                    patch.push_str(&diff);
                } else {
                    let path = path.display();
                    patch.push_str(&format!("diff --git a/{path} b/{path}\n"));
                    if let Some(old_mode) = old_mode {
                        patch.push_str(&format!("old mode {old_mode}\n"));
                        patch.push_str(&format!("new mode {new_mode}\n"));
                    }
                    patch.push_str(&format!("--- a/{path}\n"));
                    patch.push_str(&format!("+++ b/{path}\n"));
                    patch.push_str(&format!("{content}\n"));
                }
            }
            FileDiff::Rename {
                old_path, new_path, ..
            } => {
                let old_path = old_path.display();
                let new_path = new_path.display();
                patch.push_str(&format!("diff --git a/{old_path} b/{new_path}\n"));
                patch.push_str(&format!("rename from {old_path}\n"));
                patch.push_str(&format!("rename to {new_path}\n"));
            }
            FileDiff::Chmod {
                path,
                old_mode,
                new_mode,
            } => {
                let path = path.display();
                patch.push_str(&format!("diff --git a/{path} b/{path}\n"));
                patch.push_str(&format!("old mode {old_mode}\n"));
                patch.push_str(&format!("new mode {new_mode}\n"));
            }
            FileDiff::Unreadable { path, .. } => {
                return Err(Error::new(format!(
                    "cannot build a patch for {}: its diff is unreadable",
                    path.display()
                )));
            }
        }
        Ok(patch)
    }
}

impl FromStr for FileDiff {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Self::parse(&mut s.lines().peekable())?.ok_or_else(|| Error::new("empty diff"))
    }
}

#[derive(Debug)]
struct LineRange {
    start: usize,
    count: Option<usize>,
}

impl FromStr for LineRange {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let (start, count) = s.split_once(',').unwrap_or((s, ""));
        let start = usize::from_str(start)
            .map_err(|e| Error::new(format!("invalid line range {s:?}: error={e}")))?;
        let count = if count.is_empty() {
            None
        } else {
            Some(
                usize::from_str(count)
                    .map_err(|e| Error::new(format!("invalid line range {s:?}: error={e}")))?,
            )
        };
        Ok(Self { start, count })
    }
}

impl std::fmt::Display for LineRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(count) = self.count {
            write!(f, "{},{}", self.start, count)
        } else {
            write!(f, "{}", self.start)
        }
    }
}

/// The `similarity index NN%` line of a rename.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SimilarityIndexHeaderLine {
    /// How much of the old content the new file keeps, in percent.
    pub percentage: u8,
}

impl SimilarityIndexHeaderLine {
    const PREFIX: &'static str = "similarity index ";
}

impl FromStr for SimilarityIndexHeaderLine {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let Some(body) = s.strip_prefix(Self::PREFIX) else {
            return Err(Error::new(format!("unexpected line: {s:?}")));
        };
        let Some(body) = body.strip_suffix('%') else {
            return Err(Error::new(format!("unexpected line: {s:?}")));
        };
        let percentage = parse_percentage(body)?;
        Ok(Self { percentage })
    }
}

impl std::fmt::Display for SimilarityIndexHeaderLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}%", Self::PREFIX, self.percentage)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct RenameFromHeaderLine {
    path: PathBuf,
}

impl RenameFromHeaderLine {
    const PREFIX: &'static str = "rename from ";
}

impl FromStr for RenameFromHeaderLine {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let path = strip_prefix(s, Self::PREFIX)?;
        Ok(Self {
            path: PathBuf::from(path),
        })
    }
}

impl std::fmt::Display for RenameFromHeaderLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", Self::PREFIX, self.path.display())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct RenameToHeaderLine {
    path: PathBuf,
}

impl RenameToHeaderLine {
    const PREFIX: &'static str = "rename to ";
}

impl FromStr for RenameToHeaderLine {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let path = strip_prefix(s, Self::PREFIX)?;
        Ok(Self {
            path: PathBuf::from(path),
        })
    }
}

impl std::fmt::Display for RenameToHeaderLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", Self::PREFIX, self.path.display())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct NewModeHeaderLine {
    mode: Mode,
}

impl NewModeHeaderLine {
    const PREFIX: &'static str = "new mode ";
}

impl FromStr for NewModeHeaderLine {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let mode = Mode::from_str(strip_prefix(s, Self::PREFIX)?)?;
        Ok(Self { mode })
    }
}

impl std::fmt::Display for NewModeHeaderLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", Self::PREFIX, self.mode)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct OldModeHeaderLine {
    mode: Mode,
}

impl OldModeHeaderLine {
    const PREFIX: &'static str = "old mode ";
}

impl FromStr for OldModeHeaderLine {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let mode = Mode::from_str(strip_prefix(s, Self::PREFIX)?)?;
        Ok(Self { mode })
    }
}

impl std::fmt::Display for OldModeHeaderLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", Self::PREFIX, self.mode)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct NewFileModeHeaderLine {
    mode: Mode,
}

impl NewFileModeHeaderLine {
    const PREFIX: &'static str = "new file mode ";
}

impl FromStr for NewFileModeHeaderLine {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let mode = Mode::from_str(strip_prefix(s, Self::PREFIX)?)?;
        Ok(Self { mode })
    }
}

impl std::fmt::Display for NewFileModeHeaderLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", Self::PREFIX, self.mode)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct DeletedFileModeHeaderLine {
    mode: Mode,
}

impl DeletedFileModeHeaderLine {
    const PREFIX: &'static str = "deleted file mode ";
}

impl FromStr for DeletedFileModeHeaderLine {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let mode = Mode::from_str(strip_prefix(s, Self::PREFIX)?)?;
        Ok(Self { mode })
    }
}

impl std::fmt::Display for DeletedFileModeHeaderLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", Self::PREFIX, self.mode)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct IndexHeaderLine {
    old_hash: String,
    new_hash: String,
    mode: Option<Mode>,
}

impl IndexHeaderLine {
    const PREFIX: &'static str = "index ";
}

impl FromStr for IndexHeaderLine {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let body = strip_prefix(s, Self::PREFIX)?;

        let (hashes, mode) = match body.split_once(' ') {
            Some((hashes, mode)) => (hashes, Some(Mode::from_str(mode)?)),
            None => (body, None),
        };

        let (old_hash, new_hash) = hashes
            .split_once("..")
            .ok_or_else(|| Error::new(format!("unexpected index line: {s:?}")))?;
        Ok(Self {
            old_hash: old_hash.to_owned(),
            new_hash: new_hash.to_owned(),
            mode,
        })
    }
}

impl std::fmt::Display for IndexHeaderLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}..{}", Self::PREFIX, self.old_hash, self.new_hash)?;
        if let Some(mode) = self.mode {
            write!(f, " {mode}")?;
        }
        Ok(())
    }
}

/// A file mode, written by `git` as six octal digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Mode(
    /// The mode bits.
    pub u32,
);

impl FromStr for Mode {
    type Err = Error;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        if s.len() != 6 {
            return Err(Error::new(format!("unexpected mode: {s:?}")));
        }
        let mode = u32::from_str_radix(s, 8)
            .map_err(|e| Error::new(format!("unexpected mode: {s:?} ({e})")))?;
        Ok(Self(mode))
    }
}

impl std::fmt::Display for Mode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:06o}", self.0)
    }
}

/// The headers of the diffs that carry more than one parent's view of a file.
///
/// The hunk header of such a diff has three `@` and one `-`/`+` column per
/// parent, which [`ChunkDiff`] does not read; the blocks are kept out of the
/// parser's way rather than taught to it.
const COMBINED_DIFF_HEADERS: [&str; 2] = ["diff --cc ", "diff --combined "];

/// Whether `line` starts a file block, which is where a block being skipped
/// ends.
fn is_file_header(line: &str) -> bool {
    line.starts_with(COMBINED_DIFF_HEADERS[0])
        || line.starts_with(COMBINED_DIFF_HEADERS[1])
        || line.starts_with("diff --git ")
}

fn take_line<'a>(lines: &mut Peekable<Lines<'a>>) -> Result<&'a str> {
    // The header lines that call this are followed by more header lines in
    // every diff `git` produces, but a truncated input must not panic, so the
    // missing line is reported here rather than unwrapped by each caller.
    lines
        .next()
        .ok_or_else(|| Error::new("unexpected end of diff"))
}

fn strip_prefix<'a>(s: &'a str, prefix: &str) -> Result<&'a str> {
    s.strip_prefix(prefix)
        .ok_or_else(|| Error::new(format!("unexpected line: {s:?}")))
}

fn parse_percentage(s: &str) -> Result<u8> {
    // `git` writes a percentage of at most 100, and a diff that says otherwise
    // is not one mamediff produced.

    let percentage = s
        .parse::<u8>()
        .map_err(|e| Error::new(format!("unexpected percentage: {s:?} ({e})")))?;
    if percentage > 100 {
        return Err(Error::new(format!("unexpected percentage: {s:?}")));
    }
    Ok(percentage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_header_line() -> Result<()> {
        let line = "old mode 100644";
        let v = OldModeHeaderLine::from_str(line)?;
        assert_eq!(v.mode.0, 0o100644);
        assert_eq!(v.to_string(), line);

        let line = "new mode 100755";
        let v = NewModeHeaderLine::from_str(line)?;
        assert_eq!(v.mode.0, 0o100755);
        assert_eq!(v.to_string(), line);

        let line = "deleted file mode 100644";
        let v = DeletedFileModeHeaderLine::from_str(line)?;
        assert_eq!(v.mode.0, 0o100644);
        assert_eq!(v.to_string(), line);

        let line = "new file mode 100644";
        let v = NewFileModeHeaderLine::from_str(line)?;
        assert_eq!(v.mode.0, 0o100644);
        assert_eq!(v.to_string(), line);

        let line = "rename from old_name.txt";
        let v = RenameFromHeaderLine::from_str(line)?;
        assert_eq!(v.path, PathBuf::from("old_name.txt"));
        assert_eq!(v.to_string(), line);

        let line = "rename to new_name.txt";
        let v = RenameToHeaderLine::from_str(line)?;
        assert_eq!(v.path, PathBuf::from("new_name.txt"));
        assert_eq!(v.to_string(), line);

        let line = "similarity index 85%";
        let v = SimilarityIndexHeaderLine::from_str(line)?;
        assert_eq!(v.percentage, 85);
        assert_eq!(v.to_string(), line);

        let line = "index a1b2c3d..4e5f6g7 100644";
        let v = IndexHeaderLine::from_str(line)?;
        assert_eq!(v.old_hash, "a1b2c3d");
        assert_eq!(v.new_hash, "4e5f6g7");
        assert_eq!(v.mode, Some(Mode(0o100644)));
        assert_eq!(v.to_string(), line);

        let line = "index a1b2c3d..4e5f6g7";
        let v = IndexHeaderLine::from_str(line)?;
        assert_eq!(v.old_hash, "a1b2c3d");
        assert_eq!(v.new_hash, "4e5f6g7");
        assert_eq!(v.mode, None);
        assert_eq!(v.to_string(), line);

        Ok(())
    }

    #[test]
    fn parse_unreadable_skips_the_block_and_keeps_the_rest() -> Result<()> {
        let text = "diff --cc a/a.rs\n\
index f13ffa1,2c97ca1..0000000\n\
--- a/a.rs\n\
+++ b/a.rs\n\
@@@ -1,2 -1,2 +1,6 @@@\n\
  one\n\
++<<<<<<< HEAD\n\
 +MINE\n\
++=======\n\
+ OTHER\n\
++>>>>>>> other\n\
diff --git a/b.txt b/b.txt\n\
index 0000000..1111111 100644\n\
--- a/b.txt\n\
+++ b/b.txt\n\
@@ -1 +1 @@\n\
-old\n\
+new\n";
        let diff = Diff::from_str(text)?;
        assert_eq!(diff.files.len(), 2);

        let FileDiff::Unreadable { path, reason, .. } = &diff.files[0] else {
            panic!("the combined diff is not unreadable: {:?}", diff.files[0]);
        };
        assert_eq!(path, &PathBuf::from("a.rs"));
        assert!(reason.contains("conflicts"), "reason={reason}");
        assert!(!diff.files[0].can_alter());

        let FileDiff::Update { path, .. } = &diff.files[1] else {
            panic!("the file after the combined one was not read");
        };
        assert_eq!(path, &PathBuf::from("b.txt"));
        assert!(diff.files[1].can_alter());
        Ok(())
    }

    #[test]
    fn parse_unreadable_reads_a_quoted_path() -> Result<()> {
        // The `a/` prefix and the quotes are peeled before the escapes are
        // read, so a quoted path is the one the plain forms below read too.
        let text = "diff --combined \"a/\\343\\201\\202.rs\"\nindex 1,2..3\n";
        let diff = Diff::from_str(text)?;
        assert_eq!(diff.files.len(), 1);
        let FileDiff::Unreadable { path, header, .. } = &diff.files[0] else {
            panic!("not unreadable: {:?}", diff.files[0]);
        };
        assert_eq!(path, &PathBuf::from("あ.rs"));
        assert_eq!(header, "diff --combined");

        // A combined diff is written without a prefix unless one is asked for.
        let text = "diff --cc plain.txt\nindex 1,2..3\n";
        let diff = Diff::from_str(text)?;
        assert_eq!(diff.files[0].path(), &PathBuf::from("plain.txt"));

        // An escaped name, with the escaped form the parser reads.
        let text = "diff --cc \"a/\\343\\201\\202.txt\"\nindex 1,2..3\n";
        let diff = Diff::from_str(text)?;
        assert_eq!(diff.files[0].path(), &PathBuf::from("あ.txt"));
        Ok(())
    }

    #[test]
    fn unreadable_diff_has_no_patch() -> Result<()> {
        let text = "diff --cc a/a.rs\nindex 1,2..3\n";
        let diff = Diff::from_str(text)?;
        assert!(diff.to_patch().is_err());
        Ok(())
    }
}
