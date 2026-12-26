//! Analyze pasted rows once per edit. Addresses remain in the editor until the user
//! accepts a review. A partial review only consumes supported file URLs.
use sha2::{Digest, Sha256};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Empty,
    File,
    Magnet,
    RepeatFile,
    RepeatMagnet,
    Invalid,
    Joined,
}

#[derive(Default)]
pub(super) struct Plan {
    digest: Option<[u8; 32]>,
    rows: Vec<Row>,
    ranges: Vec<std::ops::Range<usize>>,
    problems: Vec<usize>,
    editing: bool,
    problems_only: bool,
    pub files: usize,
    pub magnets: usize,
    pub repeats: usize,
    pub invalid: usize,
    pub joined: usize,
    pub problem_lines: String,
    pub extractable: usize,
}

fn file_url(line: &str) -> bool {
    !line.chars().any(|c| c.is_whitespace() || c.is_control())
        && url::Url::parse(line).is_ok_and(|u| mdm_engine::supported(&u))
}

// Only offer a manual repair when all pieces parse. Keep embedded URLs in
// signed query strings, redirect paths and archive snapshots intact.
fn pieces(line: &str) -> Option<Vec<&str>> {
    static SCHEME: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new("(?i)https?://").unwrap());
    let head = line.split('?').next()?;
    let mut matches = SCHEME.find_iter(head);
    if matches.next()?.start() != 0 {
        return None;
    }
    let mut start = 0;
    let mut parts = Vec::new();
    for m in matches {
        let prefix = &line[start..m.start()];
        if prefix.ends_with(['/', '=', ':', '&']) {
            continue;
        }
        if !file_url(prefix) {
            return None;
        }
        parts.push(prefix);
        start = m.start();
    }
    if parts.is_empty() || !file_url(&line[start..]) {
        return None;
    }
    parts.push(&line[start..]);
    Some(parts)
}

pub(super) fn joined(line: &str) -> bool {
    pieces(line).is_some()
}

impl Plan {
    pub fn ready(&self) -> bool {
        self.files + self.magnets > 0 && self.invalid + self.joined == 0
    }

    pub fn refresh(&mut self, input: &str) {
        let digest: [u8; 32] = Sha256::digest(input.as_bytes()).into();
        if self.digest == Some(digest) {
            return;
        }
        *self = Self {
            digest: Some(digest),
            editing: self.editing && input.len() > 65536,
            ..Self::default()
        };
        let mut seen = HashSet::new();
        let mut issues = Vec::new();
        let mut start = 0;
        for (i, line) in input.split_inclusive('\n').enumerate() {
            self.ranges.push(start..start + line.len());
            start += line.len();
            let s = line.trim();
            let row = if s.is_empty() {
                Row::Empty
            } else if joined(s) {
                self.joined += 1;
                Row::Joined
            } else if file_url(s) {
                if seen.insert(s) {
                    self.files += 1;
                    Row::File
                } else {
                    self.repeats += 1;
                    Row::RepeatFile
                }
            } else if !s.chars().any(|c| c.is_whitespace() || c.is_control())
                && mdm_torrent::Source::magnet(s).is_some()
            {
                if seen.insert(s) {
                    self.magnets += 1;
                    Row::Magnet
                } else {
                    self.repeats += 1;
                    Row::RepeatMagnet
                }
            } else {
                self.invalid += 1;
                Row::Invalid
            };
            if matches!(row, Row::Invalid | Row::Joined) {
                self.problems.push(i);
                if issues.len() < 4 {
                    issues.push((i + 1).to_string());
                }
            }
            self.rows.push(row);
        }
        self.problem_lines = issues.join(", ");
        if self.invalid + self.joined > issues.len() {
            self.problem_lines.push_str(" …");
        }
        if self.invalid != 0 && self.joined == 0 && input.len() <= 4_000_000 {
            self.extractable = super::text_links(input).len();
        }
    }

    // Large pastes can contain millions of characters. Only lay out
    // the visible lines until the user explicitly requests a text editor.
    pub fn editor(&mut self, ui: &mut egui::Ui, text: &mut String, height: f32) -> bool {
        if text.len() <= 65536 {
            return super::link_editor(ui, text, height);
        }
        self.refresh(text);
        let mut appended = false;
        ui.horizontal_wrapped(|ui| {
            ui.toggle_value(&mut self.editing, "Edit full text");
            if !self.editing && !self.problems.is_empty() {
                ui.checkbox(&mut self.problems_only, "Problem lines only");
            }
            if !self.editing
                && ui.button("Append clipboard").clicked()
                && let Some(value) = crate::clipboard_text().filter(|v| !v.trim().is_empty())
            {
                if !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(value.trim());
                appended = true;
            }
        });
        if self.editing {
            return super::link_editor(ui, text, height);
        }
        if appended {
            return true;
        }
        let count = if self.problems_only {
            self.problems.len()
        } else {
            self.rows.len()
        };
        egui::ScrollArea::vertical()
            .id_salt(("batch-preview", self.problems_only))
            .max_height(height)
            .min_scrolled_height(20.)
            .show_rows(
                ui,
                ui.text_style_height(&egui::TextStyle::Body),
                count,
                |ui, visible| {
                    for item in visible {
                        let i = if self.problems_only {
                            self.problems[item]
                        } else {
                            item
                        };
                        let line = text[self.ranges[i].clone()].trim_end();
                        let tag = match self.rows[i] {
                            Row::Invalid => "Check",
                            Row::Joined => "Joined?",
                            Row::RepeatFile | Row::RepeatMagnet => "Repeat",
                            _ => "",
                        };
                        let sample = line.chars().take(250).collect::<String>();
                        let more = if sample.len() < line.len() { "…" } else { "" };
                        ui.add(
                            egui::Label::new(format!("{}   {tag}  {sample}{more}", i + 1))
                                .truncate(),
                        );
                    }
                },
            );
        false
    }

    pub fn repair(&mut self, input: &str) -> String {
        self.refresh(input);
        let mut output = String::with_capacity(input.len());
        for (line, row) in input.split_inclusive('\n').zip(&self.rows) {
            if *row == Row::Joined
                && let Some(parts) = pieces(line.trim())
            {
                output.push_str(&line.replacen(line.trim(), &parts.join("\n"), 1));
            } else {
                output.push_str(line);
            }
        }
        output
    }

    pub fn take(&mut self, input: &mut String, partial: bool) -> Vec<String> {
        self.refresh(input);
        if !partial && !self.ready() {
            return Vec::new();
        }
        let mut accepted = Vec::with_capacity(self.files + self.magnets);
        let mut left = String::new();
        for (line, row) in input.split_inclusive('\n').zip(&self.rows) {
            match row {
                Row::File => accepted.push(line.trim().to_owned()),
                Row::Magnet if !partial => accepted.push(line.trim().to_owned()),
                Row::Empty | Row::RepeatMagnet if !partial => (),
                Row::RepeatFile => (),
                _ => left.push_str(line),
            }
        }
        *input = if left.trim().is_empty() {
            String::new()
        } else {
            left
        };
        accepted
    }
}

// The editor may contain arbitrary clipboard text. Only persist it on an
// explicit Save draft gesture. Never feed restored text directly to the engine.
#[cfg(windows)]
const DRAFT_HEADER: &str = "Jetril draft 1\n";

#[cfg(windows)]
fn save_draft(path: &std::path::Path, text: &str) -> Result<(), String> {
    if text.trim().is_empty() || text.len() > 4_000_000 {
        return Err("Drafts must contain text and be at most 4 MB.".into());
    }
    crate::grabber::Grabber::write_protected(path, &format!("{DRAFT_HEADER}{text}"))
}

#[cfg(windows)]
fn read_draft(path: &std::path::Path) -> Result<String, String> {
    let data = crate::grabber::Grabber::read_protected(path)?;
    data.strip_prefix(DRAFT_HEADER)
        .filter(|text| !text.trim().is_empty() && text.len() <= 4_000_000)
        .map(str::to_owned)
        .ok_or_else(|| {
            "Choose a Jetril draft (.jdraft). Open saved reviews in Link Grabber.".into()
        })
}

#[cfg(windows)]
pub fn draft_controls(ui: &mut egui::Ui, links: &mut String, note: &mut String) -> bool {
    let dialog = || rfd::FileDialog::new().add_filter("Jetril draft", &["jdraft"]);
    if links.trim().is_empty() {
        if ui
            .button("Open draft")
            .on_hover_text("Restore an encrypted draft saved by this Windows account.")
            .clicked()
            && let Some(path) = dialog().pick_file()
        {
            match read_draft(&path) {
                Ok(text) => {
                    *links = text;
                    *note = "Draft restored. Review the links before continuing.".into();
                    return true;
                }
                Err(e) => *note = e,
            }
        }
    } else if ui
        .button("Save draft")
        .on_hover_text(
            "Save all text, including any private links, encrypted for this Windows account.",
        )
        .clicked()
        && let Some(path) = dialog().set_file_name("Links.jdraft").save_file()
    {
        *note = match save_draft(&path, links) {
            Ok(()) => "Saved an encrypted draft. Open it from an empty Add download window.".into(),
            Err(e) => e,
        };
    }
    false
}

#[cfg(all(test, windows))]
#[test]
fn draft_round_trip_keeps_5000_rows_and_rejects_plaintext() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("links.jdraft");
    let input = (0..5000)
        .map(|i| format!("https://host.test/{i}?token=signed%2Bvalue!"))
        .collect::<Vec<_>>()
        .join("\r\n")
        + "\nunfinished row";
    save_draft(&path, &input).unwrap();
    assert!(save_draft(&path, "replacement").is_err());
    assert_eq!(read_draft(&path).unwrap(), input);
    assert!(
        !std::fs::read_to_string(&path)
            .unwrap()
            .contains("signed%2Bvalue")
    );
    std::fs::write(&path, &input).unwrap();
    assert!(read_draft(&path).is_err());
    std::fs::write(&path, "dpapi:invalid").unwrap();
    assert!(read_draft(&path).is_err());
    assert!(save_draft(&dir.path().join("too-big"), &"x".repeat(4_000_001)).is_err());
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repair_is_explicit_and_preserves_signed_queries() {
        let input = "https://a.org/#file.rarHtTpS://b.org/ahttps://c.org/?to=https://d.org\r\nhttps://web.archive.org/123/https://a.org/x\nhttps://x.org/?url=https://a.org";
        let mut plan = Plan::default();
        let mut text = input.to_owned();
        assert!(plan.take(&mut text, false).is_empty());
        assert_eq!(text, input);
        assert_eq!(plan.problem_lines, "1");
        let repaired = plan.repair(&text);
        assert_eq!(
            repaired,
            "https://a.org/#file.rar\nHtTpS://b.org/a\nhttps://c.org/?to=https://d.org\r\nhttps://web.archive.org/123/https://a.org/x\nhttps://x.org/?url=https://a.org"
        );
        plan.refresh(&repaired);
        assert!(plan.ready());
        assert_eq!(plan.files, 5);
    }

    #[test]
    fn partial_review_keeps_problem_lines_and_magnets() {
        let magnet = "magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let mut text = format!(
            "https://a.org/file?token=1!\r\nbad line\r\n{magnet}\r\nhttps://a.org/file?token=1!\r\nhttps://x.org/ahttps://x.org/b"
        );
        let mut plan = Plan::default();
        let files = plan.take(&mut text, true);
        assert_eq!(files, ["https://a.org/file?token=1!"]);
        assert_eq!(plan.repeats, 1);
        assert_eq!(plan.magnets, 1);
        assert_eq!(plan.problem_lines, "2, 5");
        assert_eq!(
            text,
            format!("bad line\r\n{magnet}\r\nhttps://x.org/ahttps://x.org/b")
        );
        assert!(plan.take(&mut text, true).is_empty());
    }

    #[test]
    fn preview_lays_out_only_visible_lines_and_preserves_unicode() {
        let mut input = (0..5000)
            .map(|n| format!("https://example.org/{n}?key={}", "x".repeat(480)))
            .collect::<Vec<_>>()
            .join("\r\n");
        input.push_str("\r\ncheck \u{00e9}\r\n");
        let original = input.clone();
        let mut plan = Plan::default();
        let ctx = egui::Context::default();
        for filter in [false, true] {
            plan.problems_only = filter;
            let mut output = ctx.run_ui(Default::default(), |ui| {
                assert!(!plan.editor(ui, &mut input, 120.));
            });
            // No renderer consumes the font atlas in this layout-only test.
            output.textures_delta.clear();
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect();
            assert!(labels.len() < 40, "rendered {} labels", labels.len());
            assert!(labels.iter().any(|l| if filter {
                l.contains("5001") && l.contains("check")
            } else {
                l.contains("example.org")
            }));
            assert_eq!(plan.files, 5000);
            assert_eq!(plan.problems, [5000]);
            assert_eq!(input, original);
        }
    }

    #[test]
    fn partition_5000_and_edit_same_length() {
        let mut input = (0..5000)
            .map(|n| {
                if n % 10 == 0 {
                    format!("bad {n}")
                } else {
                    format!("https://example.org/{n}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let mut plan = Plan::default();
        plan.refresh(&input);
        assert_eq!(plan.files, 4500);
        assert_eq!(plan.invalid, 500);
        assert_eq!(plan.take(&mut input, true).len(), 4500);
        assert_eq!(input.lines().count(), 500);
        assert!(input.lines().all(|s| s.starts_with("bad ")));
        input = "https://example.org".into();
        plan.refresh(&input);
        assert!(plan.ready());
        input.replace_range(..1, "!");
        plan.refresh(&input);
        assert!(!plan.ready());
    }
}
