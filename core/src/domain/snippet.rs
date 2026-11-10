//! The piece of the diff shown next to a finding, so it can be judged without opening the host.

use serde::Serialize;

use super::diff_parser::{FileDiff, LineKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum SnippetLineKind {
    Context,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SnippetLine {
    pub kind: SnippetLineKind,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    pub text: String,
    /// Inside the range the finding points at.
    pub highlighted: bool,
}

/// Lines of the first hunk the range touches, with some context on both sides.
pub fn around(file: &FileDiff, start_line: u32, end_line: u32, context: u32) -> Vec<SnippetLine> {
    let (low, high) = (start_line.min(end_line), start_line.max(end_line));
    let in_range = |line: u32| (low..=high).contains(&line);
    let Some(hunk) = file
        .hunks
        .iter()
        .find(|hunk| hunk.new_line_numbers().any(in_range))
    else {
        return Vec::new();
    };
    let from = low.saturating_sub(context);
    let to = high.saturating_add(context);
    // A removed line has no new number; it is placed after the last new line before it.
    let mut position = hunk.new_start;
    hunk.lines
        .iter()
        .filter_map(|line| {
            if let Some(new_no) = line.new_no {
                position = new_no;
            }
            (from..=to).contains(&position).then(|| SnippetLine {
                kind: match line.kind {
                    LineKind::Context => SnippetLineKind::Context,
                    LineKind::Added => SnippetLineKind::Added,
                    LineKind::Removed => SnippetLineKind::Removed,
                },
                old_no: line.old_no,
                new_no: line.new_no,
                text: line.text.clone(),
                highlighted: line.new_no.is_some_and(in_range),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::diff_parser::parse;

    const PATCH: &str = include_str!("../../tests/fixtures/pr-basic.patch");

    fn service() -> FileDiff {
        let diff = parse(PATCH);
        diff.files
            .into_iter()
            .find(|file| file.path == "src/users/service.ts")
            .expect("file in fixture")
    }

    #[test]
    fn shows_the_range_with_context_and_removed_lines() {
        let lines = around(&service(), 13, 13, 2);
        let view: Vec<_> = lines
            .iter()
            .map(|l| (l.kind, l.old_no, l.new_no, l.highlighted))
            .collect();
        use SnippetLineKind::{Added, Context, Removed};
        assert_eq!(
            view,
            vec![
                (Context, Some(11), Some(11), false),
                (Context, Some(12), Some(12), false),
                (Removed, Some(13), None, false),
                (Added, None, Some(13), true),
                (Added, None, Some(14), false),
                (Added, None, Some(15), false),
            ]
        );
        assert!(lines[3]
            .text
            .contains("SELECT id, name FROM users WHERE id = '${id}'"));
    }

    #[test]
    fn removed_lines_show_up_next_to_their_replacement() {
        let lines = around(&service(), 21, 21, 1);
        let kinds: Vec<_> = lines.iter().map(|l| (l.kind, l.new_no)).collect();
        use SnippetLineKind::{Added, Context, Removed};
        assert_eq!(
            kinds,
            vec![
                (Context, Some(20)),
                (Removed, None),
                (Added, Some(21)),
                (Added, Some(22))
            ]
        );
    }

    #[test]
    fn stays_inside_the_hunk_and_handles_misses() {
        let file = service();
        let lines = around(&file, 27, 27, 50);
        assert_eq!(lines.first().and_then(|l| l.new_no), Some(10));
        assert_eq!(lines.last().and_then(|l| l.new_no), Some(27));
        assert!(around(&file, 1, 5, 3).is_empty());
    }
}
