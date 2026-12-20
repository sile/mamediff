use std::cmp::Ordering;

use crate::{
    canvas::{Canvas, Token},
    diff::{ChunkDiff, ContentDiff, Diff, FileDiff, LineDiff},
    error::{Error, Result},
    git,
};

/// The tree of unstaged and staged changes, and the cursor within it.
#[derive(Debug, Clone)]
pub struct DiffTreeWidget {
    unstaged_diff: PhasedDiff,
    staged_diff: PhasedDiff,
    root_node: DiffTreeNode,
    cursor: Cursor,
}

impl DiffTreeWidget {
    /// Loads the diffs of the repository and opens as many nodes as fit in a
    /// terminal of size `terminal_size` rows.
    pub fn new(terminal_size: tuinix::Size) -> Result<Self> {
        let mut this = Self {
            unstaged_diff: PhasedDiff {
                phase: DiffPhase::Unstaged,
                diff: Diff::default(),
            },
            staged_diff: PhasedDiff {
                phase: DiffPhase::Staged,
                diff: Diff::default(),
            },
            root_node: DiffTreeNode::new_root_node(),
            cursor: Cursor::root(),
        };
        this.reload()?;
        this.expand_if_possible(terminal_size)?;
        Ok(this)
    }

    /// Draws the tree onto `canvas`, stopping at the first row that does not
    /// fit.
    pub fn render(&self, canvas: &mut Canvas) {
        for (node, diff) in self.children_and_diffs() {
            if !node.render_if_need(canvas, &self.cursor, diff) {
                break;
            }
        }
    }

    /// Whether [`Self::cursor_up`] would move the cursor.
    pub fn can_cursor_up(&self) -> bool {
        self.root_node.cursor_up(&self.cursor).is_some()
    }

    /// Whether [`Self::cursor_down`] would move the cursor.
    pub fn can_cursor_down(&self) -> bool {
        self.root_node.cursor_down(&self.cursor).is_some()
    }

    /// Whether [`Self::cursor_right`] would move the cursor.
    pub fn can_cursor_right(&self) -> bool {
        self.root_node.cursor_right(&self.cursor).is_some()
    }

    /// Whether [`Self::cursor_left`] would move the cursor.
    pub fn can_cursor_left(&self) -> bool {
        self.cursor.parent().is_some()
    }

    /// Whether the node at the cursor has children to open or close.
    pub fn can_toggle(&self) -> bool {
        self.root_node
            .get_node(&self.cursor)
            .ok()
            .is_some_and(|n| !n.children.is_empty())
    }

    /// Whether [`Self::stage`] or [`Self::discard`] would do anything at the
    /// cursor.
    pub fn can_stage_or_discard(&self) -> bool {
        self.root_node.children[0]
            .can_alter(&self.cursor, &self.unstaged_diff)
            .ok()
            .is_some_and(|b| b)
    }

    /// Whether [`Self::unstage`] would do anything at the cursor.
    pub fn can_unstage(&self) -> bool {
        self.root_node.children[1]
            .can_alter(&self.cursor, &self.staged_diff)
            .ok()
            .is_some_and(|b| b)
    }

    /// Moves the cursor one row up, opening what has to be open for the row it
    /// lands on to be drawn. Returns whether the cursor moved.
    pub fn cursor_up(&mut self) -> Result<bool> {
        if let Some(new_cursor) = self.root_node.cursor_up(&self.cursor) {
            self.cursor = new_cursor;
            self.expand_to_draw_cursor()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Moves the cursor one row down, opening what has to be open for the row
    /// it lands on to be drawn. Returns whether the cursor moved.
    pub fn cursor_down(&mut self) -> Result<bool> {
        if let Some(new_cursor) = self.root_node.cursor_down(&self.cursor) {
            self.cursor = new_cursor;
            self.expand_to_draw_cursor()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Moves the cursor into the first child of the node at the cursor.
    /// Returns whether the cursor moved.
    pub fn cursor_right(&mut self) -> Result<bool> {
        if let Some(new_cursor) = self.root_node.cursor_right(&self.cursor) {
            self.cursor = new_cursor;
            self.expand_parent()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Moves the cursor to the parent of the node at the cursor. Returns
    /// whether the cursor moved.
    pub fn cursor_left(&mut self) -> bool {
        if let Some(parent) = self.cursor.parent() {
            self.cursor = parent;
            true
        } else {
            false
        }
    }

    /// The screen row of the cursor, counted from the first row of the tree.
    pub fn cursor_row(&self) -> usize {
        let root_node_offset = 1;
        self.root_node
            .cursor_row(&self.cursor)
            .saturating_sub(root_node_offset)
    }

    /// Opens the node at the cursor if it is closed, and closes it otherwise.
    pub fn toggle(&mut self) -> Result<()> {
        self.root_node.toggle(&self.cursor)
    }

    /// Stages what the cursor points at, and reloads the tree. Returns
    /// whether anything was staged.
    pub fn stage(&mut self) -> Result<bool> {
        if !self.can_stage_or_discard() {
            return Ok(false);
        }
        self.root_node.children[0].stage(&self.cursor, &self.unstaged_diff.diff)?;
        self.reload()?;
        Ok(true)
    }

    /// Discards what the cursor points at, and reloads the tree. Returns
    /// whether anything was discarded.
    pub fn discard(&mut self) -> Result<bool> {
        if !self.can_stage_or_discard() {
            return Ok(false);
        }
        self.root_node.children[0].discard(&self.cursor, &self.unstaged_diff.diff)?;
        self.reload()?;
        Ok(true)
    }

    /// Unstages what the cursor points at, and reloads the tree. Returns
    /// whether anything was unstaged.
    pub fn unstage(&mut self) -> Result<bool> {
        if !self.can_unstage() {
            return Ok(false);
        }
        self.root_node.children[1].unstage(&self.cursor, &self.staged_diff.diff)?;
        self.reload()?;
        Ok(true)
    }

    fn expand_if_possible(&mut self, terminal_size: tuinix::Size) -> Result<()> {
        if !self.cursor_right()? {
            return Ok(());
        }

        loop {
            self.root_node.toggle(&self.cursor)?;
            if self.rows() > terminal_size.rows {
                self.root_node.toggle(&self.cursor)?;
                break;
            }
            // A plain move down, not [`Self::cursor_down`]: that one opens the
            // node it lands on so the cursor's row is drawn, and opening nodes
            // is the loop's own decision, made by the toggle above.
            if let Some(new_cursor) = self.root_node.cursor_down(&self.cursor) {
                self.cursor = new_cursor;
            } else {
                break;
            }
        }

        self.cursor = Cursor::root();
        Ok(())
    }

    fn expand_parent(&mut self) -> Result<()> {
        if let Some(parent) = self.cursor.parent() {
            self.root_node.get_node_mut(&parent)?.expanded = true;
        }
        Ok(())
    }

    /// Opens the node at the cursor along with every node above it, which is
    /// what it takes for the cursor's own row to be drawn.
    ///
    /// `expand_parent` opens the ancestor that draws the cursor's row, which
    /// is all a move into a child needs. A vertical move lands on the next
    /// node below the one it left, and that node draws its children only when
    /// it is open itself: a closed node draws its own row and nothing under
    /// it, so a cursor that lands on it is a cursor whose next move is onto a
    /// row that is not drawn. Opening the node the cursor lands on is what
    /// keeps the row it is on and the row it moves to in the tree the screen
    /// draws.
    fn expand_to_draw_cursor(&mut self) -> Result<()> {
        let mut path = self.cursor.path.clone();
        loop {
            let node = self
                .root_node
                .get_node_mut(&Cursor { path: path.clone() })?;
            node.expanded = true;
            // The root's two children are the phases, and the root itself
            // draws nothing: the walk stops when only the root is above.
            if path.len() <= 2 {
                break;
            }
            path.0.pop();
        }
        Ok(())
    }

    /// The number of rows the tree draws.
    pub fn rows(&self) -> usize {
        let root_node_offset = 1;
        self.root_node.rows() - root_node_offset
    }

    /// Moves the cursor to the row that starts `row`'s level.
    ///
    /// `row` is a tree row, as [`DiffTreeWidget::cursor_row`] reports them. The
    /// cursor lands on the innermost node that starts at or before `row`, so a
    /// row in the middle of a chunk answers with the chunk's first row; it is
    /// the scroll that puts a cursor the frame cut off back on a level start.
    /// A row the tree does not draw leaves the cursor where it was.
    pub fn cursor_to_level_start(&mut self, row: usize) {
        if row >= self.rows() {
            return;
        }
        // `cursor_row` counts the same root row away that `rows` does, so a row
        // looked up here is a row `cursor_row` can report back.
        let root_node_offset = 1;
        let cursor = self.root_node.level_start_at_row(row + root_node_offset);
        if self.is_valid_cursor(&cursor) {
            self.cursor = cursor;
        }
    }

    fn is_valid_cursor(&self, cursor: &Cursor) -> bool {
        self.root_node.is_valid_cursor(cursor)
    }

    /// Re-reads both diffs from `git` and rebuilds the tree, keeping the
    /// cursor on the same node if it still exists.
    pub fn reload(&mut self) -> Result<()> {
        let old = self.clone();
        let (unstaged_diff, staged_diff) = git::unstaged_and_staged_diffs()?;

        self.unstaged_diff.diff = unstaged_diff;
        self.staged_diff.diff = staged_diff;
        for (node, diff) in self.children_and_diffs_mut() {
            node.children.clear();
            for (i, file) in diff.diff.files.iter().enumerate() {
                let path = node.path.join(i);
                let child = DiffTreeNode::new_file_diff_node(path, file);
                node.children.push(child);
            }

            node.restore_expanded_state(
                &diff.diff,
                &old.children_and_diffs()
                    .map(|x| (x.0, &x.1.diff))
                    .collect::<Vec<_>>(),
            );
        }

        while !self.root_node.is_valid_cursor(&self.cursor) {
            if let Some(sibling_cursor) = self.cursor.prev_sibling() {
                self.cursor = sibling_cursor;
            } else if let Some(parent_cursor) = self.cursor.parent() {
                self.cursor = parent_cursor;
            } else {
                self.cursor = Cursor::root();
                break;
            }
        }

        self.expand_parent()?;

        Ok(())
    }

    fn children_and_diffs(&self) -> impl '_ + Iterator<Item = (&DiffTreeNode, &PhasedDiff)> {
        self.root_node
            .children
            .iter()
            .zip([&self.unstaged_diff, &self.staged_diff])
    }

    fn children_and_diffs_mut(
        &mut self,
    ) -> impl '_ + Iterator<Item = (&mut DiffTreeNode, &mut PhasedDiff)> {
        self.root_node
            .children
            .iter_mut()
            .zip([&mut self.unstaged_diff, &mut self.staged_diff])
    }
}

#[derive(Debug, Clone)]
struct DiffTreeNode {
    path: NodePath,
    expanded: bool,
    children: Vec<Self>,
}

impl DiffTreeNode {
    fn new_root_node() -> Self {
        let root_path = NodePath::root();
        Self {
            path: root_path.clone(),
            expanded: true,
            children: vec![
                Self::new_diff_node(root_path.join(0)),
                Self::new_diff_node(root_path.join(1)),
            ],
        }
    }

    fn new_diff_node(path: NodePath) -> Self {
        Self {
            path,
            expanded: true,
            children: Vec::new(),
        }
    }

    fn new_file_diff_node(path: NodePath, diff: &FileDiff) -> Self {
        let children = diff
            .chunks()
            .iter()
            .enumerate()
            .map(|(i, c)| DiffTreeNode::new_chunk_diff_node(path.join(i), c))
            .collect();
        Self {
            path,
            expanded: false,
            children,
        }
    }

    fn new_chunk_diff_node(path: NodePath, diff: &ChunkDiff) -> Self {
        let children = (0..diff.lines.len())
            .map(|i| DiffTreeNode::new_line_diff_node(path.join(i)))
            .collect();
        Self {
            path,
            expanded: true,
            children,
        }
    }

    fn new_line_diff_node(path: NodePath) -> Self {
        Self {
            path,
            expanded: false,
            children: Vec::new(),
        }
    }

    fn restore_expanded_state(&mut self, diff: &Diff, old: &[(&Self, &Diff)]) {
        if old.is_empty() {
            return;
        }

        self.expanded = old.iter().any(|x| x.0.expanded);

        for (c, d) in self.children.iter_mut().zip(diff.files.iter()) {
            let expanded = old
                .iter()
                .flat_map(|x| x.0.children.iter().zip(x.1.files.iter()))
                .filter(|x| x.1.path() == d.path())
                .any(|x| x.0.expanded);
            c.expanded = expanded;
        }
    }

    fn render<T>(&self, canvas: &mut Canvas, cursor: &Cursor, content: &T)
    where
        T: DiffTreeNodeContent,
    {
        cursor.render(canvas, &self.path);
        for token in content.head_line_tokens() {
            canvas.draw(token);
        }
        if !self.expanded && !self.children.is_empty() {
            canvas.draw(Token::new("…"));
        }
        canvas.newline();

        if self.expanded {
            for child in self.children.iter().zip(content.children().iter()) {
                if !child.0.render_if_need(canvas, cursor, child.1) {
                    break;
                }
            }
        }
    }

    fn render_if_need<T>(&self, canvas: &mut Canvas, cursor: &Cursor, content: &T) -> bool
    where
        T: DiffTreeNodeContent,
    {
        if canvas.is_frame_exceeded() {
            return false;
        }

        let mut canvas_cursor = canvas.cursor();
        let drawn_rows = self.rows();
        if canvas
            .frame_row_range()
            .start
            .checked_sub(canvas_cursor.row)
            .is_some_and(|n| n >= drawn_rows)
        {
            canvas_cursor.row += drawn_rows;
            canvas.set_cursor(canvas_cursor);
        } else {
            self.render(canvas, cursor, content);
        }
        true
    }

    fn rows(&self) -> usize {
        if self.expanded {
            1 + self.children.iter().map(|c| c.rows()).sum::<usize>()
        } else {
            1
        }
    }

    fn cursor_row(&self, cursor: &Cursor) -> usize {
        match cursor.path.0[..self.path.len()].cmp(&self.path.0) {
            Ordering::Less => 0,
            Ordering::Equal if cursor.path.len() == self.path.len() => 0,
            Ordering::Equal => {
                1 + self
                    .children
                    .iter()
                    .map(|c| c.cursor_row(cursor))
                    .sum::<usize>()
            }
            Ordering::Greater => self.rows(),
        }
    }

    fn check_cursor(&self, cursor: &Cursor) -> Result<()> {
        if !cursor.path.starts_with(&self.path) {
            return Err(Error::new(format!(
                "invalid cursor: path={:?}, cursor={:?}",
                self.path, cursor.path
            )));
        }
        Ok(())
    }

    fn can_alter<T>(&self, cursor: &Cursor, content: &T) -> Result<bool>
    where
        T: DiffTreeNodeContent,
    {
        self.check_cursor(cursor)?;

        fn invalid(path: &NodePath, cursor: &NodePath) -> Error {
            Error::new(format!("invalid cursor: path={path:?}, cursor={cursor:?}"))
        }
        if let Some(i) = cursor.path.get(self.path.len()) {
            let child_node = self
                .children
                .get(i)
                .ok_or_else(|| invalid(&self.path, &cursor.path))?;
            let child_content = content
                .children()
                .get(i)
                .ok_or_else(|| invalid(&self.path, &cursor.path))?;
            child_node.can_alter(cursor, child_content)
        } else {
            Ok(content.can_alter())
        }
    }

    fn is_valid_cursor(&self, cursor: &Cursor) -> bool {
        self.get_node(cursor).is_ok()
    }

    fn node_at(&self, cursor: &Cursor) -> Option<&Self> {
        self.get_node(cursor).ok()
    }

    /// The cursor of the first node that starts at row `row` counted from this
    /// node's first row.
    ///
    /// It descends into the child whose span contains `row`, so a row in the
    /// middle of a chunk answers with the chunk and a row in the middle of a
    /// line answers with the line: the answer is always the innermost node that
    /// starts at or before `row`. A row no child draws answers with this node;
    /// a closed node draws no child rows at all, so every row answers with it.
    fn level_start_at_row(&self, row: usize) -> Cursor {
        let mut cursor = Cursor {
            path: self.path.clone(),
        };
        // The node itself draws on row 0, so its children start one row down,
        // the same offset [`DiffTreeNode::cursor_row`] adds above them.
        let mut start = 1;
        // A closed node draws nothing below its own row, so no child row
        // exists to start; an open one draws every child, closed or not.
        let children: &[_] = if self.expanded { &self.children } else { &[] };
        for child in children {
            let child_rows = child.rows();
            if start <= row && row < start + child_rows {
                cursor = child.level_start_at_row(row - start);
                break;
            }
            start += child_rows;
        }
        cursor
    }

    fn toggle(&mut self, cursor: &Cursor) -> Result<()> {
        let node = self.get_node_mut(cursor)?;
        node.expanded = !node.expanded;
        Ok(())
    }

    fn get_node(&self, cursor: &Cursor) -> Result<&Self> {
        if let Some((_, child)) = self.get_maybe_child(cursor)? {
            child.get_node(cursor)
        } else {
            Ok(self)
        }
    }

    fn get_node_mut(&mut self, cursor: &Cursor) -> Result<&mut Self> {
        self.check_cursor(cursor)?;

        if let Some(i) = cursor.path.get(self.path.len()) {
            let child = self.children.get_mut(i).ok_or_else(|| {
                Error::new(format!(
                    "invalid cursor: path={:?}, cursor={:?}",
                    self.path, cursor.path
                ))
            })?;
            child.get_node_mut(cursor)
        } else {
            Ok(self)
        }
    }

    fn get_maybe_child(&self, cursor: &Cursor) -> Result<Option<(usize, &Self)>> {
        self.check_cursor(cursor)?;

        if let Some(i) = cursor.path.get(self.path.len()) {
            let child = self.children.get(i).ok_or_else(|| {
                Error::new(format!(
                    "invalid cursor: path={:?}, cursor={:?}",
                    self.path, cursor.path
                ))
            })?;
            Ok(Some((i, child)))
        } else {
            Ok(None)
        }
    }

    fn stage(&self, cursor: &Cursor, diff: &Diff) -> Result<()> {
        let diff = self.get_diff(cursor, diff, false)?;
        git::stage(&diff)?;
        Ok(())
    }

    fn discard(&self, cursor: &Cursor, diff: &Diff) -> Result<()> {
        let diff = self.get_diff(cursor, diff, true)?;
        git::discard(&diff)?;
        Ok(())
    }

    fn unstage(&self, cursor: &Cursor, diff: &Diff) -> Result<()> {
        let diff = self.get_diff(cursor, diff, true)?;
        git::unstage(&diff)?;
        Ok(())
    }

    fn get_diff(&self, cursor: &Cursor, diff: &Diff, reverse: bool) -> Result<Diff> {
        let Some((i, node)) = self.get_maybe_child(cursor)? else {
            return Ok(diff.clone());
        };
        let file = diff.files.get(i).ok_or_else(|| {
            Error::new(format!(
                "invalid cursor: file index={i}, cursor={:?}",
                cursor.path
            ))
        })?;
        let path = file.path();

        let Some((i, node)) = node.get_maybe_child(cursor)? else {
            return Ok(file.to_diff());
        };
        let chunk = file.chunks().get(i).ok_or_else(|| {
            Error::new(format!(
                "invalid cursor: chunk index={i}, path={}",
                path.display()
            ))
        })?;

        let Some((i, _node)) = node.get_maybe_child(cursor)? else {
            return Ok(chunk.to_diff(path));
        };

        let line_chunk = chunk.get_line_chunk(i, reverse).ok_or_else(|| {
            Error::new(format!(
                "invalid cursor: line index={i}, path={}",
                path.display()
            ))
        })?;
        Ok(line_chunk.to_diff(path))
    }

    fn cursor_right(&self, cursor: &Cursor) -> Option<Cursor> {
        let mut cursor = cursor.clone();

        while cursor.path.len() >= self.path.len() {
            let child_cursor = cursor.first_child();
            if self.is_valid_cursor(&child_cursor) {
                return Some(child_cursor);
            }

            let sibling_cursor = cursor.next_sibling();
            if self.is_valid_cursor(&sibling_cursor) {
                cursor = sibling_cursor;
            } else {
                break;
            }
        }

        None
    }

    fn cursor_down(&self, cursor: &Cursor) -> Option<Cursor> {
        let sibling_cursor = cursor.next_sibling();
        if self.is_valid_cursor(&sibling_cursor) {
            return Some(sibling_cursor);
        }

        let mut base_cursor = cursor.clone();
        loop {
            base_cursor = base_cursor.parent()?;

            let sibling = base_cursor.next_sibling();
            if self.node_at(&sibling).is_none() {
                continue;
            }

            let mut next_cursor = sibling;
            while next_cursor.path.len() < cursor.path.len() {
                let child = next_cursor.first_child();
                if self.node_at(&child).is_none() {
                    break;
                }
                next_cursor = child;
            }

            if self.is_valid_cursor(&next_cursor) {
                return Some(next_cursor);
            }
        }
    }

    fn cursor_up(&self, cursor: &Cursor) -> Option<Cursor> {
        if let Some(sibling_cursor) = cursor.prev_sibling() {
            return Some(sibling_cursor);
        }

        let mut base_cursor = cursor.clone();
        loop {
            base_cursor = base_cursor.parent()?;

            let Some(mut next_cursor) = base_cursor.prev_sibling() else {
                continue;
            };
            while next_cursor.path.len() < cursor.path.len() {
                let index = self
                    .get_node(&next_cursor)
                    .ok()
                    .map(|n| n.children.len().saturating_sub(1))
                    .unwrap_or_default();
                next_cursor = next_cursor.join(index);
            }
            if self.is_valid_cursor(&next_cursor) {
                return Some(next_cursor);
            }
        }
    }
}

/// A node of the diff tree, which renders and moves through its children.
///
/// The same type stands for the root, for a phased diff, for a file, for a
/// chunk, and for a line; what differs is the [`DiffTreeNodeContent`] it
/// holds.
pub trait DiffTreeNodeContent {
    /// The type of the children this node has.
    type Child: DiffTreeNodeContent;

    /// The tokens of the row that heads this node.
    fn head_line_tokens(&self) -> impl Iterator<Item = Token>;

    /// Whether staging, discarding, or unstaging this node is possible.
    fn can_alter(&self) -> bool;

    /// The children this node renders below its own row.
    fn children(&self) -> &[Self::Child];
}

impl DiffTreeNodeContent for PhasedDiff {
    type Child = FileDiff;

    fn head_line_tokens(&self) -> impl Iterator<Item = Token> {
        std::iter::once(Token::with_style(
            format!("{:?} changes ({} files)", self.phase, self.diff.files.len()),
            tuinix::Style::new().bold(),
        ))
    }

    fn can_alter(&self) -> bool {
        !self.diff.files.is_empty()
    }

    fn children(&self) -> &[Self::Child] {
        &self.diff.files
    }
}

impl DiffTreeNodeContent for FileDiff {
    type Child = ChunkDiff;

    fn head_line_tokens(&self) -> impl Iterator<Item = Token> {
        let path = Token::with_style(
            self.path().display().to_string(),
            tuinix::Style::new().underline(),
        );
        let tokens = match self {
            FileDiff::Update {
                old_mode, new_mode, ..
            } => {
                let mode = if let Some(old_mode) = old_mode {
                    format!(", {old_mode} -> {new_mode} mode")
                } else {
                    "".to_string()
                };
                vec![
                    Token::new("modified "),
                    path,
                    Token::new(format!(
                        " ({} chunks, -{} +{} lines{})",
                        self.children().len(),
                        self.removed_lines(),
                        self.added_lines(),
                        mode
                    )),
                ]
            }
            FileDiff::New { content, .. } => {
                vec![
                    Token::new("added "),
                    path,
                    if matches!(content, ContentDiff::Binary) {
                        Token::new(" (binary)")
                    } else {
                        Token::new(format!(" (+{} lines)", self.added_lines()))
                    },
                ]
            }
            FileDiff::Rename {
                old_path, content, ..
            } => {
                let old_path = Token::with_style(
                    old_path.display().to_string(),
                    tuinix::Style::new().underline(),
                );

                let summary = if content.is_some() {
                    Token::new(format!(
                        " ({} chunks, -{} +{} lines)",
                        self.children().len(),
                        self.removed_lines(),
                        self.added_lines(),
                    ))
                } else {
                    Token::new("")
                };

                vec![
                    Token::new("renamed "),
                    old_path,
                    Token::new(" -> "),
                    path,
                    summary,
                ]
            }
            FileDiff::Delete { content, .. } => {
                vec![
                    Token::new("deleted "),
                    path,
                    if matches!(content, ContentDiff::Binary) {
                        Token::new(" (binary)")
                    } else {
                        Token::new(format!(" (-{} lines)", self.removed_lines()))
                    },
                ]
            }
            FileDiff::Chmod {
                old_mode, new_mode, ..
            } => {
                vec![
                    Token::new("mode changed "),
                    path,
                    Token::new(format!(" {} -> {}", old_mode, new_mode)),
                ]
            }
            FileDiff::Unreadable { reason, header, .. } => vec![
                Token::with_style("unreadable ".to_owned(), tuinix::Style::new().bold()),
                path,
                Token::new(format!(" ({reason}, `{header}`)")),
            ],
        };
        tokens.into_iter()
    }

    fn can_alter(&self) -> bool {
        FileDiff::can_alter(self)
    }

    fn children(&self) -> &[Self::Child] {
        self.chunks()
    }
}

impl DiffTreeNodeContent for ChunkDiff {
    type Child = LineDiff;

    fn head_line_tokens(&self) -> impl Iterator<Item = Token> {
        std::iter::once(Token::new(self.head_line()))
    }

    fn can_alter(&self) -> bool {
        true
    }

    fn children(&self) -> &[Self::Child] {
        &self.lines
    }
}

impl DiffTreeNodeContent for LineDiff {
    type Child = Self;

    fn head_line_tokens(&self) -> impl Iterator<Item = Token> {
        let style = tuinix::Style::new();
        let style = match self {
            LineDiff::Old(_) => style.dim(),
            LineDiff::New(_) => style.bold(),
            LineDiff::Both(_) => style,
            LineDiff::NoNewlineAtEndOfFile => style,
        };
        std::iter::once(Token::with_style(self.to_string(), style))
    }

    fn can_alter(&self) -> bool {
        !matches!(self, Self::Both(_))
    }

    fn children(&self) -> &[Self::Child] {
        &[]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NodePath(Vec<usize>);

impl NodePath {
    fn root() -> Self {
        Self(vec![0])
    }

    fn join(&self, index: usize) -> Self {
        let mut child = self.clone();
        child.0.push(index);
        child
    }

    fn starts_with(&self, other: &Self) -> bool {
        self.0.starts_with(&other.0)
    }

    fn len(&self) -> usize {
        self.0.len()
    }

    fn get(&self, i: usize) -> Option<usize> {
        self.0.get(i).copied()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Cursor {
    path: NodePath,
}

impl Cursor {
    fn root() -> Self {
        Self {
            path: NodePath::root().join(0),
        }
    }

    fn join(&self, index: usize) -> Self {
        Self {
            path: self.path.join(index),
        }
    }

    fn parent(&self) -> Option<Self> {
        (self.path.len() > 2).then(|| {
            let mut path = self.path.clone();
            path.0.pop();
            Self { path }
        })
    }

    fn first_child(&self) -> Self {
        let path = self.path.join(0);
        Self { path }
    }

    fn next_sibling(&self) -> Self {
        let mut path = self.path.clone();
        *path.0.last_mut().expect("infallible") += 1;
        Self { path }
    }

    fn prev_sibling(&self) -> Option<Self> {
        let mut path = self.path.clone();
        if path.0.last().copied() == Some(0) {
            return None;
        }
        *path.0.last_mut().expect("infallible") -= 1;
        Some(Self { path })
    }

    fn render(&self, canvas: &mut Canvas, path: &NodePath) {
        let mut text = String::with_capacity(path.len() * 2);
        let selected = *path == self.path;

        if selected {
            text.push('-');
        } else {
            text.push(' ');
        }

        for i in 2..path.len() {
            if i == self.path.len() && path.starts_with(&self.path) {
                text.push_str(" :")
            } else if selected {
                text.push_str("--")
            } else {
                text.push_str("  ")
            }
        }

        if selected {
            text.push_str(">| ");
        } else if path.len() == self.path.len() {
            text.push_str(" | ");
        } else {
            text.push_str("   ");
        }

        canvas.draw(Token::new(text));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiffPhase {
    Unstaged,
    Staged,
}

#[derive(Debug, Clone)]
struct PhasedDiff {
    phase: DiffPhase,
    diff: Diff,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a tree the shape of a real one without reading `git`.
    ///
    /// The root has the two phases; the unstaged phase has two files, and the
    /// first has one chunk of three lines, opened as a chunk is.
    ///
    /// A phase and a file start closed, as `new_diff_node` and
    /// `new_file_diff_node` make them.
    fn tree() -> DiffTreeWidget {
        let root_path = NodePath::root();
        let unstaged_path = root_path.join(0);
        let f1 = unstaged_path.join(0);
        let f1_chunk = f1.join(0);
        let mut chunk = DiffTreeNode::new_diff_node(f1_chunk.clone());
        chunk.expanded = true;
        chunk.children = (0..3)
            .map(|i| DiffTreeNode::new_line_diff_node(f1_chunk.join(i)))
            .collect();
        let mut file = DiffTreeNode::new_diff_node(f1.clone());
        // A chunk is open, as `new_chunk_diff_node` makes it.
        file.children = vec![chunk];
        let mut unstaged = DiffTreeNode::new_diff_node(unstaged_path.clone());
        unstaged.children = vec![file, DiffTreeNode::new_diff_node(unstaged_path.join(1))];
        let staged_path = root_path.join(1);
        let mut staged = DiffTreeNode::new_diff_node(staged_path.clone());
        staged.expanded = true;
        staged.children = vec![DiffTreeNode::new_diff_node(staged_path.join(0))];
        let mut root_node = DiffTreeNode::new_root_node();
        root_node.children = vec![unstaged, staged];
        DiffTreeWidget {
            unstaged_diff: PhasedDiff {
                phase: DiffPhase::Unstaged,
                diff: Diff::default(),
            },
            staged_diff: PhasedDiff {
                phase: DiffPhase::Staged,
                diff: Diff::default(),
            },
            root_node,
            cursor: Cursor::root().join(0),
        }
    }

    /// Opens the unstaged side and its first file.
    ///
    /// The chunk inside the file is open, as [`DiffTreeNode::new_chunk_diff_node`]
    /// leaves it, so rows are 0 the unstaged header, 1 the file, 2 the chunk,
    /// 3..5 its three lines, 6 `f2`, 7 the staged header, 8 the staged file.
    fn opened() -> DiffTreeWidget {
        let mut tree = tree();
        tree.root_node.children[0].expanded = true;
        tree.root_node.children[0].children[0].expanded = true;
        tree
    }

    fn path(tree: &DiffTreeWidget) -> Vec<usize> {
        tree.cursor.path.0.clone()
    }

    #[test]
    fn rows_cover_every_drawn_row() {
        // The root draws nothing: the unstaged header, `f1`, its chunk, its
        // three lines, `f2`, the staged header, the staged file.
        assert_eq!(opened().rows(), 9);
    }

    #[test]
    fn row_zero_is_the_header_and_the_first_file() {
        // The root draws nothing, so the header is row 0; counting from 1 at
        // the phase is how the file below it lands on row 1 rather than 0.
        let mut tree = opened();
        tree.cursor_to_level_start(0);
        assert_eq!(path(&tree), [0, 0]);
        tree.cursor_to_level_start(1);
        assert_eq!(path(&tree), [0, 0, 0]);
    }

    #[test]
    fn a_row_of_a_closed_file_belongs_to_that_file() {
        let mut tree = opened();
        tree.root_node.children[0].children[0].expanded = false;
        // A closed file draws one row: `f1` is row 1 and `f2`, below it, row 2.
        tree.cursor_to_level_start(2);
        assert_eq!(path(&tree), [0, 0, 1]);
        // And a row it would draw when open is still its own, because the
        // closed file draws no child to start it.
        tree.cursor_to_level_start(1);
        assert_eq!(path(&tree), [0, 0, 0]);
    }

    #[test]
    fn the_staged_side_is_reached_by_its_own_rows() {
        let mut tree = opened();
        // The first closed file draws one row, so with the first open it is the
        // staged header that is row 3.
        tree.root_node.children[0].children[0].expanded = false;
        tree.cursor_to_level_start(3);
        assert_eq!(path(&tree), [0, 1]);
        tree.cursor_to_level_start(4);
        assert_eq!(path(&tree), [0, 1, 0]);
    }

    #[test]
    fn a_row_in_the_middle_of_a_chunk_lands_on_the_chunk() {
        let mut tree = opened();
        for (row, expected) in [
            (1, &[0, 0, 0][..]),
            (2, &[0, 0, 0, 0][..]),
            // The first line starts at row 3 and draws one row, so row 4 is the
            // second line: a line is a level start too, and the innermost one.
            (4, &[0, 0, 0, 0, 1][..]),
            (6, &[0, 0, 1][..]),
        ] {
            tree.cursor_to_level_start(row);
            assert_eq!(path(&tree), expected, "row {row}");
        }
    }

    #[test]
    fn a_row_past_the_tree_leaves_the_cursor_where_it_was() {
        // A row the tree does not draw has no level to start, so there is
        // nothing to move the cursor to.
        let mut tree = opened();
        tree.cursor_to_level_start(6);
        tree.cursor_to_level_start(tree.rows() + 10);
        assert_eq!(path(&tree), [0, 0, 1], "the cursor should not have moved");
    }

    #[test]
    fn cursor_down_opens_the_file_it_lands_on() {
        // `f2` stands closed as `new_file_diff_node` makes it. The last line of
        // `f1` has no sibling, so the walk climbs to its file and takes `f2`,
        // the next file: the cursor lands on `f2`, which is opened for it.
        let mut tree = opened();
        tree.root_node.children[0].children[1].expanded = false;
        tree.cursor_to_level_start(5);
        assert_eq!(path(&tree), [0, 0, 0, 0, 2]);
        assert!(tree.cursor_down().expect("cursor_down should move"));
        assert_eq!(path(&tree), [0, 0, 1]);
        assert!(tree.root_node.children[0].children[1].expanded);
    }

    #[test]
    fn the_move_after_landing_on_a_closed_file_is_on_a_row_the_tree_draws() {
        // The bug: the cursor landed on the closed file and the next move took
        // its first child, which a closed file does not draw. With the file
        // opened for the cursor, the second move lands on the chunk row, and
        // that row is inside the tree's own count.
        let mut tree = opened();
        tree.root_node.children[0].children[1].expanded = false;
        tree.cursor_to_level_start(5);
        assert!(tree.cursor_down().expect("the first move down"));
        assert_eq!(path(&tree), [0, 0, 1]);
        assert!(tree.cursor_down().expect("the second move down"));
        assert_eq!(path(&tree), [0, 1, 0]);
        assert!(tree.cursor_row() < tree.rows());
    }

    #[test]
    fn cursor_up_opens_the_closed_file_it_lands_on() {
        // The other side of the same walk: from the staged file, `cursor_up`
        // goes back to the file above it -- the closed `f2` -- and there is no
        // sibling to step back to at that depth.
        let mut tree = opened();
        tree.root_node.children[0].children[1].expanded = false;
        tree.cursor_to_level_start(8);
        assert!(tree.cursor_up().expect("cursor_up should move"));
        // `cursor_up` has no sibling to step to from the staged file, so it
        // climbs to the phase and takes the previous sibling's last child:
        // `f2`, which is the file above it in the tree. The walk lands on a
        // closed file all the same, and the move opens it for the cursor the
        // way the move down does.
        assert_eq!(path(&tree), [0, 0, 1]);
        assert!(tree.root_node.children[0].children[1].expanded);
        assert!(tree.cursor_row() < tree.rows());
    }

    #[test]
    fn cursor_up_opens_the_closed_file_it_descends_into() {
        // From the staged file, `cursor_up` has no sibling to step back to and
        // climbs to the phase above it: the previous sibling's last child is
        // `f2`, which stands closed. The walk descends into the previous
        // sibling whether or not it is open, so the file it comes down into is
        // opened for the cursor.
        let mut tree = opened();
        // The staged file is opened here so that the cursor can start on it:
        // the fixture leaves it closed, and a closed file draws one row.
        tree.root_node.children[1].children[0].expanded = true;
        tree.root_node.children[0].children[1].expanded = false;
        tree.cursor_to_level_start(8);
        assert_eq!(path(&tree), [0, 1, 0]);
        assert!(tree.cursor_up().expect("cursor_up should move"));
        assert_eq!(path(&tree), [0, 0, 1]);
        assert!(tree.root_node.children[0].children[1].expanded);
    }
}
