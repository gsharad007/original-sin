//! Printing: a dialog for paper, layout and cropping, then pages made as a
//! PDF and opened in the system's PDF viewer to print, or saved in a folder.

use std::path::PathBuf;

use sin_output::print::{Layout, Paper, PrintOptions};
use sin_output::sheet::SheetItem;

use super::{Cmd, Library, Purpose};
use crate::app::tasks::Kind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Open,
    Close,
    Paper(Paper),
    Layout(Layout),
    Fill(bool),
    /// Make the pages and open them to print.
    Print,
    /// Ask where to save the pages as a PDF.
    Save,
    /// What became of the pages, to tell the user.
    Printed(Result<String, String>),
}

/// Where the pages go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    /// Opened in the PDF viewer, from the app's cache.
    Printer,
    Folder(PathBuf),
    /// Beside this file of pages, which are made again, and named after it.
    Beside(PathBuf),
}

/// Pages to make: the photos, how they are laid out and where they go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pages {
    pub root: PathBuf,
    pub items: Vec<SheetItem>,
    pub options: PrintOptions,
    pub to: Destination,
}

/// The print dialog, and the settings it keeps between prints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Printing {
    pub open: bool,
    pub options: PrintOptions,
}

impl Library {
    pub(super) fn print(&mut self, msg: Msg) -> Vec<Cmd> {
        match msg {
            Msg::Open => self.no_command(Self::open_print),
            Msg::Close => self.no_command(|library| library.printing.open = false),
            Msg::Paper(paper) => self.no_command(|library| library.printing.options.paper = paper),
            Msg::Layout(layout) => {
                self.no_command(|library| library.printing.options.layout = layout)
            }
            Msg::Fill(fill) => self.no_command(|library| library.printing.options.fill = fill),
            Msg::Print => self.make_pages(Destination::Printer),
            Msg::Save => {
                self.printing.open = false;
                vec![Cmd::PickFolder(Purpose::Pdf)]
            }
            Msg::Printed(told) => self.no_command(|library| {
                library.tasks.finish(Kind::Print);
                library.notice = Some(told.unwrap_or_else(|why| why));
            }),
        }
    }

    fn open_print(&mut self) {
        if self.root.is_none() {
            return;
        }
        if let Some(why) = self.tasks.why_not(Kind::Print) {
            self.notice = Some(why);
        } else if self.print_photos().is_empty() {
            self.notice = Some("There are no photos here to print.".to_owned());
        } else {
            self.printing.open = true;
        }
    }

    /// Where the photos to print are: the one in the viewer, else the chosen
    /// ones in the order shown, else every one shown; never videos.
    pub fn print_photos(&self) -> Vec<usize> {
        let at: Vec<usize> = match &self.viewer {
            Some(viewer) => vec![viewer.at],
            None if self.selected.is_empty() => self.shown.clone(),
            None => self.shown.iter().copied().filter(|at| self.selected.contains(at)).collect(),
        };
        at.into_iter().filter(|&at| self.catalog.get(at).is_some_and(|e| !e.is_video())).collect()
    }

    pub fn to_print(&self) -> Vec<SheetItem> {
        self.sheet_items(&self.print_photos())
    }

    pub(super) fn make_pages(&mut self, to: Destination) -> Vec<Cmd> {
        self.printing.open = false;
        let Some(root) = self.root.clone() else { return Vec::new() };
        let items = self.to_print();
        if items.is_empty() {
            return Vec::new();
        }
        let (options, total) = (self.printing.options, items.len());
        self.start(Kind::Print, total, Cmd::Print(Pages { root, items, options, to }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::library::testing::library;
    use crate::app::library::{Viewer, tools};

    fn printed(commands: &[Cmd]) -> (usize, PrintOptions, Destination) {
        match commands {
            [Cmd::Print(pages)] => (pages.items.len(), pages.options, pages.to.clone()),
            other => panic!("expected a print, got {other:?}"),
        }
    }

    #[test]
    fn the_dialog_keeps_its_settings_and_prints_every_photo_shown() {
        let mut library = library(&["a.jpg", "b.jpg", "c.mp4"]);
        assert_eq!(library.print(Msg::Open), Vec::<Cmd>::new());
        assert!(library.printing.open);
        let wallet = Layout::ALL[3].1;
        for msg in [Msg::Paper(Paper::LETTER), Msg::Layout(wallet), Msg::Fill(true)] {
            assert_eq!(library.print(msg), Vec::<Cmd>::new());
        }
        let (count, options, to) = printed(&library.print(Msg::Print));
        assert_eq!((count, to), (library.shown.len() - 1, Destination::Printer));
        assert_eq!(options, PrintOptions { paper: Paper::LETTER, layout: wallet, fill: true });
        assert!(!library.printing.open);
        assert_eq!(library.tasks.get(Kind::Print).map(|task| task.name), Some("Making pages"));
        library.print(Msg::Printed(Ok("Opened 1 page".into())));
        let told = (library.tasks.is_empty(), library.notice.as_deref());
        assert_eq!(told, (true, Some("Opened 1 page")));
        library.print(Msg::Printed(Err("Disk full".into())));
        assert_eq!(library.notice.as_deref(), Some("Disk full"));
    }

    #[test]
    fn the_chosen_photos_or_the_one_viewed_are_printed() {
        let mut library = library(&["a.jpg", "b.jpg", "c.mp4"]);
        let photo = |name: &str| library.catalog.find(std::path::Path::new(name)).expect("found");
        let (a, b, video) = (photo("a.jpg"), photo("b.jpg"), photo("c.mp4"));
        library.selected = [a, video].into();
        let names = |items: Vec<SheetItem>| -> Vec<PathBuf> {
            items.into_iter().map(|item| item.relative).collect()
        };
        assert_eq!(names(library.to_print()), vec![PathBuf::from("a.jpg")]);
        library.selected.clear();
        library.viewer = Some(Viewer::new(b));
        assert_eq!(names(library.to_print()), vec![PathBuf::from("b.jpg")]);
    }

    #[test]
    fn pages_can_be_saved_as_a_pdf_in_a_chosen_folder() {
        let mut library = library(&["a.jpg", "b.jpg", "c.mp4"]);
        library.printing.open = true;
        assert_eq!(library.print(Msg::Save), [Cmd::PickFolder(Purpose::Pdf)]);
        assert!(!library.printing.open);
        let picked = library.tool(tools::Msg::Picked(Purpose::Pdf, "/out".into()));
        assert_eq!(printed(&picked).2, Destination::Folder("/out".into()));
    }

    #[test]
    fn nothing_prints_while_busy_or_with_nothing_to_print() {
        let mut library = library(&["a.jpg", "b.jpg", "c.mp4"]);
        library.tasks.start(Kind::Print, 1);
        library.print(Msg::Open);
        assert!(!library.printing.open);
        assert_eq!(library.notice.as_deref(), Some("Making pages is already under way."));
        assert_eq!(library.print(Msg::Print), Vec::<Cmd>::new());
        library.tasks.finish(Kind::Print);
        library.shown.clear();
        library.print(Msg::Open);
        assert_eq!(library.notice.as_deref(), Some("There are no photos here to print."));
        assert_eq!(library.print(Msg::Print), Vec::<Cmd>::new());
        library.root = None;
        library.print(Msg::Open);
        assert!(!library.printing.open);
        assert_eq!(library.print(Msg::Close), Vec::<Cmd>::new());
    }
}
