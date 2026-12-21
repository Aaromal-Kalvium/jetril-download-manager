//! Edit one package by its stable id, regardless of the current dashboard filter.
use super::*;
use crate::model::{PackagePriority, PackageTag};
use mdm_engine::naming::part_path;
use std::collections::HashSet;

pub(super) struct Editor {
    id: u64,
    name: String,
    priority: PackagePriority,
    extract: bool,
    recycle: bool,
    password: String,
    folder: Option<PathBuf>,
    error: Option<String>,
}

impl Editor {
    pub(super) fn new(tag: &PackageTag) -> Self {
        Self {
            id: tag.id,
            name: tag.name.clone(),
            priority: tag.priority,
            extract: tag.extract,
            recycle: tag.delete_after,
            password: tag.password.clone().unwrap_or_default(),
            folder: None,
            error: None,
        }
    }

    fn matches(&self, i: &Item) -> bool {
        i.package.as_ref().is_some_and(|p| p.id == self.id)
    }

    fn unstarted(i: &Item) -> bool {
        i.live.is_none()
            && i.downloaded == 0
            && i.status != Status::Complete
            && i.torrent.is_none()
            && i.gallery.is_none()
            && i.video.is_none()
            && i.remote.is_none()
    }

    // Validate every target before changing any row. Never silently renumber a volume:
    // changing part names can make a multi-volume archive impossible to extract.
    fn targets(&self, items: &[Item]) -> Result<Vec<(usize, PathBuf)>, String> {
        let Some(folder) = &self.folder else {
            return Ok(Vec::new());
        };
        if !folder.is_absolute() || !folder.is_dir() {
            return Err("Choose an existing destination folder.".into());
        }
        let mut taken = HashSet::new();
        let key = |p: &std::path::Path| p.to_string_lossy().to_lowercase();
        for i in items.iter().filter(|i| !self.matches(i)) {
            taken.insert(key(&i.dest));
        }
        let mut targets = Vec::new();
        for (index, i) in items.iter().enumerate().filter(|(_, i)| self.matches(i)) {
            if !Self::unstarted(i)
                || [part_path(&i.dest), state_path(&i.dest)]
                    .iter()
                    .any(|p| p.try_exists().unwrap_or(true))
            {
                return Err(
                    "This package has started. Keep its original folder to preserve file parts."
                        .into(),
                );
            }
            let file = i.dest.file_name().ok_or("Invalid destination name.")?;
            let dest = folder.join(file);
            if !taken.insert(key(&dest))
                || [&dest, &part_path(&dest), &state_path(&dest)]
                    .iter()
                    .any(|p| p.try_exists().unwrap_or(true))
            {
                return Err(format!(
                    "{} is already in use or inaccessible. Choose another folder.",
                    i.file_name
                ));
            }
            targets.push((index, dest));
        }
        Ok(targets)
    }

    fn apply(&self, items: &mut [Item]) -> Result<(), String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Enter a package name.".into());
        }
        if !items.iter().any(|i| self.matches(i)) {
            return Err("This package is no longer available.".into());
        }
        let targets = self.targets(items)?;
        for (index, target) in targets {
            take_place(&mut items[index], target);
        }
        for tag in items
            .iter_mut()
            .filter_map(|i| i.package.as_mut())
            .filter(|p| p.id == self.id)
        {
            tag.name = name.to_owned();
            tag.priority = self.priority;
            tag.extract = self.extract;
            tag.password = (!self.password.is_empty()).then(|| self.password.clone());
            tag.delete_after = self.extract && self.recycle;
        }
        Ok(())
    }

    pub(super) fn show(&mut self, app: &mut App, ctx: &egui::Context, area: egui::Rect) -> bool {
        let members: Vec<_> = app.items.iter().filter(|i| self.matches(i)).collect();
        let Some(first) = members.first() else {
            return false;
        };
        let original = first.dest.parent();
        let mixed = members.iter().any(|i| i.dest.parent() != original);
        let editable = members.iter().all(|i| Self::unstarted(i));
        let picker = format!("package-folder-{}", self.id);
        if let Some(folder) = winui::picked(ctx, &picker) {
            self.folder = Some(folder);
            self.error = None;
        }
        let mut save = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("package-settings"))
            .frame(card(false))
            .show(ctx, |ui| {
                skin(ui);
                ui.set_width((area.width() - 56.).clamp(190., 460.));
                ui.label(heading("Package settings"));
                minor(
                    ui,
                    format!(
                        "Applies to all {} files, including hidden files.",
                        members.len()
                    ),
                );
                ui.separator();
                ScrollArea::vertical()
                    .max_height((area.height() - 205.).max(60.))
                    .min_scrolled_height(40.)
                    .show(ui, |ui| {
                        ui.label("Package name");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.name)
                                .desired_width(f32::INFINITY)
                                .char_limit(240),
                        );
                        ui.add_space(8.);
                        ui.label("Destination");
                        let path = if self.folder.is_none() && mixed {
                            "Multiple folders".to_owned()
                        } else {
                            self.folder
                                .as_deref()
                                .or(original)
                                .map(|p| p.display().to_string())
                                .unwrap_or_default()
                        };
                        ui.add(egui::Label::new(&path).truncate())
                            .on_hover_text(&path);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(editable, egui::Button::new("Choose folder"))
                                .clicked()
                            {
                                let from =
                                    self.folder.clone().or_else(|| original.map(PathBuf::from));
                                winui::start_pick(ctx, &picker, move || {
                                    let mut dialog =
                                        rfd::FileDialog::new().set_title("Package destination");
                                    if let Some(dir) = from {
                                        dialog = dialog.set_directory(dir);
                                    }
                                    dialog.pick_folder()
                                });
                            }
                            if self.folder.is_some() && ui.button("Keep original").clicked() {
                                self.folder = None;
                                self.error = None;
                            }
                        });
                        if !editable {
                            minor(ui, "The folder is locked once any file has started.")
                        }
                        ui.add_space(8.);
                        ui.label("Queue priority");
                        ui.horizontal_wrapped(|ui| {
                            for (priority, label) in [
                                (PackagePriority::High, "High"),
                                (PackagePriority::Normal, "Normal"),
                                (PackagePriority::Low, "Low"),
                            ] {
                                ui.selectable_value(&mut self.priority, priority, label);
                            }
                        });
                        minor(
                            ui,
                            "Higher priority files get the next free slot in this queue.",
                        );
                        ui.add_space(8.);
                        ui.checkbox(&mut self.extract, "Extract archives as they finish");
                        ui.label("Archive password");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.password)
                                .password(true)
                                .hint_text("Ask when needed")
                                .desired_width(f32::INFINITY),
                        );
                        minor(ui, "Used for this package during this session only.");
                        if self.extract {
                            ui.checkbox(
                                &mut self.recycle,
                                "Recycle archives after successful extraction",
                            );
                        } else {
                            self.recycle = false;
                        }
                        if let Some(error) = &self.error {
                            ui.colored_label(crate::theme::colors().error, error);
                        }
                    });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    cancel = ui.button("Cancel").clicked();
                    save = ui.add(primary("Save package")).clicked();
                });
            });
        if cancel || modal.should_close() {
            return false;
        }
        if save {
            match self.apply(&mut app.items) {
                Ok(()) => {
                    app.dirty = true;
                    return false;
                }
                Err(error) => self.error = Some(error),
            }
        }
        true
    }
}

#[test]
fn package_edit_is_atomic_and_scoped() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("out");
    std::fs::create_dir(&folder).unwrap();
    let mut files: Vec<_> = (1..=3)
        .map(|id| {
            let mut file = Item::new(
                id,
                "https://example.invalid/a".parse().unwrap(),
                tmp.path().join(format!("part{id}.rar")),
                Category::Compressed,
            );
            file.package = Some(PackageTag {
                id: if id == 2 { 2 } else { 1 },
                name: "Shared name".into(),
                password: Some("memory only".into()),
                ..Default::default()
            });
            file
        })
        .collect();
    let mut edit = Editor::new(files[0].package.as_ref().unwrap());
    edit.folder = Some(folder.clone());
    edit.name = "  Photos  ".into();
    edit.priority = PackagePriority::High;
    edit.extract = true;
    edit.recycle = true;
    std::fs::write(folder.join("part3.rar"), b"existing").unwrap();
    assert!(edit.apply(&mut files).is_err());
    assert_eq!(files[0].dest, tmp.path().join("part1.rar"));
    assert_eq!(files[0].package.as_ref().unwrap().name, "Shared name");
    assert_eq!(
        std::fs::read(folder.join("part3.rar")).unwrap(),
        b"existing"
    );
    let target = tmp.path().join("chosen");
    std::fs::create_dir(&target).unwrap();
    edit.folder = Some(target.clone());
    files[2].downloaded = 10;
    assert!(edit.apply(&mut files).is_err());
    files[2].downloaded = 0;
    edit.apply(&mut files).unwrap();
    for i in [&files[0], &files[2]] {
        assert_eq!(i.dest.parent().unwrap(), target);
        let tag = i.package.as_ref().unwrap();
        assert_eq!(tag.name, "Photos");
        assert_eq!(tag.priority, PackagePriority::High);
        assert!(tag.extract && tag.delete_after);
        assert_eq!(tag.password.as_deref(), Some("memory only"));
        assert!(!serde_json::to_string(tag).unwrap().contains("memory only"));
    }
    assert_eq!(files[1].dest, tmp.path().join("part2.rar"));
    assert_eq!(
        files[1].package.as_ref().unwrap().priority,
        PackagePriority::Normal
    );
    edit.folder = None;
    edit.extract = false;
    edit.apply(&mut files).unwrap();
    assert!(!files[0].package.as_ref().unwrap().delete_after);
}
