use std::path::PathBuf;

use sin_catalog::naming;
use sin_output::export::{ExportItem, ExportOptions, Format};
use sin_output::sheet::SheetItem;
use sin_output::watermark::Watermark;

use crate::app::library::Field;
use crate::app::library::Library;

impl Library {
    pub(in crate::app::library) fn export_options(&self, folder: PathBuf) -> ExportOptions {
        let side = self.draft(Field::Side).trim().parse().ok().filter(|&side| side > 0);
        ExportOptions {
            folder,
            longest_side: side,
            format: self.format,
            watermark: self.watermark(),
            effort: self.pace.effort(),
        }
    }

    /// The watermark typed in the export settings, if any.
    pub(in crate::app::library) fn watermark(&self) -> Option<Watermark> {
        let text = self.draft(Field::Watermark).trim();
        (!text.is_empty()).then(|| Watermark { text: text.to_owned(), corner: self.corner })
    }

    pub(in crate::app::library) fn export_items(&self, batch: &[usize]) -> Vec<ExportItem> {
        let template =
            Some(self.draft(Field::Template).trim()).filter(|t| !t.is_empty()).unwrap_or("{name}");
        let entries = batch.iter().filter_map(|&at| self.catalog.get(at));
        let photos = entries.filter(|e| self.format == Format::Original || !e.is_video());
        photos
            .enumerate()
            .map(|(sequence, entry)| {
                let extension = self.format.extension(entry.path());
                self.export_item(entry, naming::file_name(template, entry, sequence + 1, extension))
            })
            .collect()
    }

    /// A copy of the photo to make, under this name.
    pub(in crate::app::library) fn export_item(
        &self,
        entry: &sin_catalog::Entry,
        file_name: String,
    ) -> ExportItem {
        ExportItem {
            relative: entry.path().to_path_buf(),
            rotation: entry.meta.rotation,
            develop: entry.meta.develop.clone(),
            file_name,
            xmp: self.copy_xmp(entry),
        }
    }

    pub(in crate::app::library) fn sheet_items(&self, batch: &[usize]) -> Vec<SheetItem> {
        let entries = batch.iter().filter_map(|&at| self.catalog.get(at)).filter(|e| !e.is_video());
        let item = |e: &sin_catalog::Entry| SheetItem {
            relative: e.path().to_path_buf(),
            content: e.facts.content,
            rotation: e.meta.rotation,
            develop: e.meta.develop.clone(),
        };
        entries.map(item).collect()
    }
}
