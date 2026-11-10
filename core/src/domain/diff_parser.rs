//! Unified diff text into files, hunks and numbered lines. Never fails: unknown lines are skipped.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedDiff {
    pub files: Vec<FileDiff>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    /// New path; for a deleted file, the old one.
    pub path: String,
    pub old_path: Option<String>,
    pub change: ChangeKind,
    pub binary: bool,
    pub additions: u32,
    pub deletions: u32,
    pub hunks: Vec<Hunk>,
    /// The file's section of the diff, verbatim.
    pub patch: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    pub old_start: u32,
    pub new_start: u32,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Added,
    Removed,
}

impl Hunk {
    /// Line numbers of the new version covered by this hunk (added and context lines).
    pub fn new_line_numbers(&self) -> impl Iterator<Item = u32> + '_ {
        self.lines.iter().filter_map(|line| line.new_no)
    }
}

impl FileDiff {
    pub fn has_new_lines(&self) -> bool {
        self.hunks
            .iter()
            .any(|hunk| hunk.new_line_numbers().next().is_some())
    }
}

pub fn parse(text: &str) -> ParsedDiff {
    let mut files = Vec::new();
    let mut current: Option<FileBuilder> = None;

    for raw in text.split_inclusive('\n') {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        if let Some(header) = line.strip_prefix("diff --git ") {
            if let Some(done) = current.take() {
                files.push(done.finish());
            }
            current = Some(FileBuilder::new(header));
        }
        if let Some(file) = current.as_mut() {
            file.patch.push_str(raw);
            if !line.starts_with("diff --git ") {
                file.feed(line);
            }
        }
    }
    if let Some(done) = current {
        files.push(done.finish());
    }
    ParsedDiff { files }
}

struct FileBuilder {
    header_path: Option<String>,
    old_path: Option<String>,
    new_path: Option<String>,
    rename_from: Option<String>,
    rename_to: Option<String>,
    added: bool,
    deleted: bool,
    binary: bool,
    hunks: Vec<Hunk>,
    patch: String,
    // Lines still owed to the open hunk; content is only read while these are non-zero.
    old_left: u32,
    new_left: u32,
    old_no: u32,
    new_no: u32,
}

impl FileBuilder {
    fn new(header: &str) -> Self {
        Self {
            header_path: path_from_header(header),
            old_path: None,
            new_path: None,
            rename_from: None,
            rename_to: None,
            added: false,
            deleted: false,
            binary: false,
            hunks: Vec::new(),
            patch: String::new(),
            old_left: 0,
            new_left: 0,
            old_no: 0,
            new_no: 0,
        }
    }

    fn feed(&mut self, line: &str) {
        if self.old_left > 0 || self.new_left > 0 {
            self.feed_hunk_line(line);
        } else if let Some(header) = line.strip_prefix("@@ ") {
            self.open_hunk(header);
        } else if let Some(path) = line.strip_prefix("--- ") {
            self.old_path = side_path(path, "a/");
        } else if let Some(path) = line.strip_prefix("+++ ") {
            self.new_path = side_path(path, "b/");
        } else if let Some(path) = line.strip_prefix("rename from ") {
            self.rename_from = Some(unquote(path));
        } else if let Some(path) = line.strip_prefix("rename to ") {
            self.rename_to = Some(unquote(path));
        } else if line.starts_with("new file mode") {
            self.added = true;
        } else if line.starts_with("deleted file mode") {
            self.deleted = true;
        } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            self.binary = true;
        }
    }

    fn open_hunk(&mut self, header: &str) {
        let Some((old, new)) = parse_hunk_header(header) else {
            return;
        };
        self.old_no = old.0;
        self.new_no = new.0;
        self.old_left = old.1;
        self.new_left = new.1;
        self.hunks.push(Hunk {
            old_start: old.0,
            new_start: new.0,
            lines: Vec::new(),
        });
    }

    fn feed_hunk_line(&mut self, line: &str) {
        let Some(hunk) = self.hunks.last_mut() else {
            return;
        };
        let (kind, text) = match line.as_bytes().first() {
            Some(b'+') => (LineKind::Added, &line[1..]),
            Some(b'-') => (LineKind::Removed, &line[1..]),
            Some(b' ') => (LineKind::Context, &line[1..]),
            // Some tools strip the single space of an empty context line.
            None => (LineKind::Context, ""),
            // "\ No newline at end of file" and anything unexpected.
            Some(_) => return,
        };
        let mut entry = DiffLine {
            kind,
            old_no: None,
            new_no: None,
            text: text.to_owned(),
        };
        if kind != LineKind::Added {
            entry.old_no = Some(self.old_no);
            self.old_no += 1;
            self.old_left = self.old_left.saturating_sub(1);
        }
        if kind != LineKind::Removed {
            entry.new_no = Some(self.new_no);
            self.new_no += 1;
            self.new_left = self.new_left.saturating_sub(1);
        }
        hunk.lines.push(entry);
    }

    fn finish(self) -> FileDiff {
        let renamed = self.rename_to.is_some();
        let new_path = self.rename_to.or(self.new_path);
        let old_path = self.rename_from.or(self.old_path);
        let deleted =
            self.deleted || (new_path.is_none() && old_path.is_some() && !self.hunks.is_empty());
        let added =
            self.added || (old_path.is_none() && new_path.is_some() && !self.hunks.is_empty());
        let change = if deleted {
            ChangeKind::Deleted
        } else if added {
            ChangeKind::Added
        } else if renamed {
            ChangeKind::Renamed
        } else {
            ChangeKind::Modified
        };
        let path = match change {
            ChangeKind::Deleted => old_path.clone().or(new_path.clone()),
            _ => new_path.clone().or(old_path.clone()),
        }
        .or(self.header_path)
        .unwrap_or_default();
        let count = |kind: LineKind| {
            self.hunks
                .iter()
                .flat_map(|hunk| &hunk.lines)
                .filter(|line| line.kind == kind)
                .count() as u32
        };
        FileDiff {
            old_path: old_path.filter(|old| *old != path),
            additions: count(LineKind::Added),
            deletions: count(LineKind::Removed),
            path,
            change,
            binary: self.binary,
            hunks: self.hunks,
            patch: self.patch,
        }
    }
}

/// "-12,3 +14,5 @@ fn name" into ((12, 3), (14, 5)); a missing count means one line.
fn parse_hunk_header(header: &str) -> Option<((u32, u32), (u32, u32))> {
    let mut parts = header.split(' ');
    let old = parse_range(parts.next()?.strip_prefix('-')?)?;
    let new = parse_range(parts.next()?.strip_prefix('+')?)?;
    Some((old, new))
}

fn parse_range(range: &str) -> Option<(u32, u32)> {
    match range.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((range.parse().ok()?, 1)),
    }
}

/// Path of a "---" / "+++" line; the null device means the side does not exist.
fn side_path(raw: &str, prefix: &str) -> Option<String> {
    // Git appends a tab after a path that contains spaces.
    let path = unquote(raw.trim_end_matches('\t'));
    if path == "/dev/null" {
        return None;
    }
    Some(path.strip_prefix(prefix).unwrap_or(&path).to_owned())
}

/// Fallback when there are no "---" / "+++" lines (binary files, mode-only changes).
fn path_from_header(header: &str) -> Option<String> {
    let rest = header.strip_prefix("a/")?;
    // Unchanged name: "a/<path> b/<path>" splits exactly in the middle.
    if rest.len() % 2 == 1 {
        let (left, right) = rest.split_at(rest.len() / 2);
        if let Some(right) = right.strip_prefix(" b/") {
            if left == right {
                return Some(left.to_owned());
            }
        }
    }
    rest.rsplit_once(" b/").map(|(_, new)| new.to_owned())
}

/// Git quotes paths with special characters as a C string.
fn unquote(raw: &str) -> String {
    let Some(inner) = raw
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return raw.to_owned();
    };
    let mut bytes = Vec::with_capacity(inner.len());
    let mut chars = inner.bytes().peekable();
    while let Some(byte) = chars.next() {
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        match chars.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(digit @ b'0'..=b'7') => {
                let mut value = u32::from(digit - b'0');
                for _ in 0..2 {
                    match chars.peek() {
                        Some(next @ b'0'..=b'7') => {
                            value = value * 8 + u32::from(next - b'0');
                            chars.next();
                        }
                        _ => break,
                    }
                }
                bytes.push(value as u8);
            }
            Some(other) => bytes.push(other),
            None => {}
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODIFIED: &str = "\
diff --git a/src/app.ts b/src/app.ts
index 1111111..2222222 100644
--- a/src/app.ts
+++ b/src/app.ts
@@ -1,4 +1,5 @@
 import a from 'a';
-const x = 1;
+const x = 2;
+const y = 3;
 
 export { x };
@@ -10,2 +11,2 @@ function tail() {
-  return 1;
+  return 2;
 }
";

    #[test]
    fn numbers_lines_of_a_modified_file() {
        let diff = parse(MODIFIED);
        assert_eq!(diff.files.len(), 1);
        let file = &diff.files[0];
        assert_eq!(file.path, "src/app.ts");
        assert_eq!(file.old_path, None);
        assert_eq!(file.change, ChangeKind::Modified);
        assert_eq!((file.additions, file.deletions), (3, 2));
        assert_eq!(file.hunks.len(), 2);
        let first: Vec<u32> = file.hunks[0].new_line_numbers().collect();
        assert_eq!(first, vec![1, 2, 3, 4, 5]);
        let second: Vec<u32> = file.hunks[1].new_line_numbers().collect();
        assert_eq!(second, vec![11, 12]);
        let removed = &file.hunks[0].lines[1];
        assert_eq!(
            (removed.kind, removed.old_no, removed.new_no),
            (LineKind::Removed, Some(2), None)
        );
        assert_eq!(file.patch, MODIFIED);
    }

    #[test]
    fn handles_added_deleted_renamed_and_binary_files() {
        let text = "\
diff --git a/new.txt b/new.txt
new file mode 100644
index 0000000..3333333
--- /dev/null
+++ b/new.txt
@@ -0,0 +1,2 @@
+one
+two
\\ No newline at end of file
diff --git a/old.txt b/old.txt
deleted file mode 100644
index 4444444..0000000
--- a/old.txt
+++ /dev/null
@@ -1 +0,0 @@
-gone
diff --git a/a name.txt b/b name.txt
similarity index 100%
rename from a name.txt
rename to b name.txt
diff --git a/img/logo.png b/img/logo.png
index 5555555..6666666 100644
Binary files a/img/logo.png and b/img/logo.png differ
";
        let files = parse(text).files;
        let summary: Vec<_> = files
            .iter()
            .map(|f| {
                (
                    f.path.as_str(),
                    f.change,
                    f.binary,
                    f.has_new_lines(),
                    f.additions,
                    f.deletions,
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                ("new.txt", ChangeKind::Added, false, true, 2, 0),
                ("old.txt", ChangeKind::Deleted, false, false, 0, 1),
                ("b name.txt", ChangeKind::Renamed, false, false, 0, 0),
                ("img/logo.png", ChangeKind::Modified, true, false, 0, 0),
            ]
        );
        assert_eq!(files[2].old_path.as_deref(), Some("a name.txt"));
    }

    #[test]
    fn content_that_looks_like_a_header_stays_content() {
        let text = "\
diff --git a/notes.md b/notes.md
--- a/notes.md
+++ b/notes.md
@@ -1,3 +1,3 @@
 title
--- old rule
+++ new rule
 end
";
        let file = &parse(text).files[0];
        assert_eq!(file.path, "notes.md");
        assert_eq!((file.additions, file.deletions), (1, 1));
        assert_eq!(file.hunks[0].lines[2].text, "++ new rule");
    }

    #[test]
    fn unquotes_paths_with_special_characters() {
        let text = "\
diff --git \"a/dir/t\\303\\244st \\\"q\\\".txt\" \"b/dir/t\\303\\244st \\\"q\\\".txt\"
--- \"a/dir/t\\303\\244st \\\"q\\\".txt\"
+++ \"b/dir/t\\303\\244st \\\"q\\\".txt\"
@@ -1 +1 @@
-a
+b
";
        assert_eq!(parse(text).files[0].path, "dir/täst \"q\".txt");
    }

    #[test]
    fn keeps_paths_with_spaces_and_non_ascii() {
        let text = "\
diff --git a/док/мій файл.txt b/док/мій файл.txt
--- a/док/мій файл.txt\t
+++ b/док/мій файл.txt\t
@@ -1 +1 @@
-a
+b
";
        assert_eq!(parse(text).files[0].path, "док/мій файл.txt");
    }

    #[test]
    fn empty_input_gives_no_files() {
        assert!(parse("").files.is_empty());
    }
}
