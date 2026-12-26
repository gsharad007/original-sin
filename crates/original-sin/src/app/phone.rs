//! Copying the new photos off a phone or camera that Windows reaches only
//! through its shell.
//!
//! They go into a staging folder that is then imported like any other.
//! Once an import from it goes in cleanly, the copies are dropped.

use std::path::{Path, PathBuf};

use sin_devices::portable::{Portable, Staged};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Idle,
    Copying { device: String, done: usize, total: usize },
    Done { device: String, staged: Staged },
    Failed(String),
}

#[derive(Debug)]
pub struct Phone {
    pub stage: Stage,
    /// The staging folder handed to the import, until it is imported.
    importing: Option<PathBuf>,
}

impl Default for Phone {
    fn default() -> Self {
        Self { stage: Stage::Idle, importing: None }
    }
}

#[derive(Debug)]
pub enum Msg {
    /// Copy from the device shown with this name.
    Copy(String, Portable),
    Progress(usize, usize),
    Copied(Result<Staged, String>),
    Cancel,
}

#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum Cmd {
    Copy(Portable),
    /// Drop the copies in this staging folder, remembering them.
    Forget(PathBuf),
    Cancel,
}

/// What finishing a copy asks of the rest of the app.
#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    UseSource(PathBuf),
}

impl Phone {
    pub fn on(&mut self, msg: Msg) -> (Vec<Cmd>, Effect) {
        match msg {
            Msg::Copy(device, portable) if !self.is_busy() => {
                self.stage = Stage::Copying { device, done: 0, total: 0 };
                (vec![Cmd::Copy(portable)], Effect::None)
            }
            Msg::Progress(done_now, total_now) => {
                if let Stage::Copying { done, total, .. } = &mut self.stage {
                    (*done, *total) = (done_now, total_now);
                }
                (Vec::new(), Effect::None)
            }
            Msg::Copied(result) => (Vec::new(), self.copied(result)),
            Msg::Cancel if self.is_busy() => (vec![Cmd::Cancel], Effect::None),
            Msg::Copy(..) | Msg::Cancel => (Vec::new(), Effect::None),
        }
    }

    #[must_use]
    pub const fn is_busy(&self) -> bool {
        matches!(self.stage, Stage::Copying { .. })
    }

    /// How far copying has got, while it goes on.
    #[must_use]
    pub const fn progress(&self) -> Option<(usize, usize)> {
        match self.stage {
            Stage::Copying { done, total, .. } => Some((done, total)),
            _ => None,
        }
    }

    /// Has the photos in this folder dropped once they are all imported.
    pub fn hand_over(&mut self, folder: PathBuf) {
        self.importing = Some(folder);
    }

    /// After an import from `source`: drops the copies if they all went in.
    pub fn imported(&mut self, source: &Path, clean: bool) -> Option<Cmd> {
        if self.importing.as_deref() != Some(source) {
            return None;
        }
        let folder = self.importing.take()?;
        clean.then_some(Cmd::Forget(folder))
    }

    fn copied(&mut self, result: Result<Staged, String>) -> Effect {
        let device = match &self.stage {
            Stage::Copying { device, .. } => device.clone(),
            _ => return Effect::None,
        };
        match result {
            Ok(staged) => {
                let import = !staged.stopped && staged.waiting() > 0;
                let folder = staged.folder.clone();
                self.stage = Stage::Done { device, staged };
                if !import {
                    return Effect::None;
                }
                self.hand_over(folder.clone());
                Effect::UseSource(folder)
            }
            Err(why) => {
                self.stage = Stage::Failed(format!("Could not copy from {device}: {why}"));
                Effect::None
            }
        }
    }
}

/// What the status line says when copying ends.
#[must_use]
pub(crate) fn told(stage: &Stage) -> Option<String> {
    match stage {
        Stage::Done { device, staged } if staged.copied + staged.failed.len() == 0 => {
            Some(format!("Nothing new on {device}."))
        }
        Stage::Done { device, staged } => {
            let failed = match staged.failed.len() {
                0 => String::new(),
                n => format!(" {} could not be copied; see Import.", crate::text::count(n)),
            };
            Some(format!(
                "Copied {} files from {device}.{failed}",
                crate::text::count(staged.copied)
            ))
        }
        Stage::Failed(why) => Some(why.clone()),
        Stage::Idle | Stage::Copying { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel() -> Portable {
        Portable::new(None, vec!["Pixel 8".into(), "DCIM".into()])
    }

    fn copying() -> Phone {
        let mut phone = Phone::default();
        let (commands, _) = phone.on(Msg::Copy("Pixel 8".into(), pixel()));
        assert_eq!(commands, [Cmd::Copy(pixel())]);
        phone
    }

    fn staged(copied: usize, remembered: usize, stopped: bool) -> Staged {
        Staged { folder: "/stage".into(), copied, remembered, stopped, ..Staged::default() }
    }

    #[test]
    fn copying_counts_then_imports_what_is_new() {
        let mut phone = copying();
        assert!(phone.on(Msg::Copy("Other".into(), pixel())).0.is_empty(), "one at a time");
        drop(phone.on(Msg::Progress(2, 5)));
        assert_eq!(phone.progress(), Some((2, 5)));
        assert_eq!(phone.on(Msg::Cancel).0, [Cmd::Cancel]);
        let (_, effect) = phone.on(Msg::Copied(Ok(staged(5, 1, false))));
        assert_eq!(effect, Effect::UseSource("/stage".into()));
        assert!(!phone.is_busy() && phone.progress().is_none());
        assert_eq!(phone.on(Msg::Cancel).0, Vec::<Cmd>::new());
        assert!(phone.imported(Path::new("/other"), true).is_none());
        assert_eq!(phone.imported(Path::new("/stage"), true), Some(Cmd::Forget("/stage".into())));
        assert!(phone.imported(Path::new("/stage"), true).is_none(), "once");
    }

    #[test]
    fn nothing_new_stopped_and_failed_copies_import_nothing() {
        for done in [staged(0, 4, false), staged(2, 0, true)] {
            let mut phone = copying();
            assert_eq!(phone.on(Msg::Copied(Ok(done))).1, Effect::None);
            assert!(matches!(phone.stage, Stage::Done { .. }));
        }
        let mut phone = copying();
        assert_eq!(phone.on(Msg::Copied(Err("gone".into()))).1, Effect::None);
        assert_eq!(phone.stage, Stage::Failed("Could not copy from Pixel 8: gone".into()));
        assert_eq!(Phone::default().on(Msg::Copied(Ok(staged(1, 0, false)))).1, Effect::None);
    }

    #[test]
    fn the_status_line_says_how_copying_went() {
        let done = |staged| Stage::Done { device: "Pixel 8".into(), staged };
        assert_eq!(told(&done(staged(0, 3, false))), Some("Nothing new on Pixel 8.".into()));
        let mut some = staged(2, 0, false);
        assert_eq!(told(&done(some.clone())), Some("Copied 2 files from Pixel 8.".into()));
        some.failed.push("a.jpg: locked".into());
        let said = told(&done(some)).expect("said");
        assert!(said.ends_with("1 could not be copied; see Import."), "{said}");
        assert_eq!(told(&Stage::Failed("gone".into())), Some("gone".into()));
        assert!(told(&Stage::Idle).is_none());
    }

    #[test]
    fn an_import_that_did_not_all_go_in_keeps_the_copies() {
        let mut phone = copying();
        drop(phone.on(Msg::Copied(Ok(staged(3, 0, false)))));
        assert!(phone.imported(Path::new("/stage"), false).is_none());
    }
}
