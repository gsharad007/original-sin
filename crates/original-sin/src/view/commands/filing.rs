//! What is done with the chosen photos' files.

use super::{Command, say};
use crate::app::library::{Tool, organise, tools};

pub(super) const FILES: [Command; 8] = [
    say(("file.rename", "Rename\u{2026}"), &["F2"], |_| organise::Msg::Rename.into()),
    say(("file.move", "Move to folder\u{2026}"), &[], |_| organise::Msg::Move.into()),
    say(("file.trash", "Move to trash\u{2026}"), &["Del"], |_| organise::Msg::Trash.into()),
    say(("file.lost", "Choose thrown-away photos kept nowhere else"), &[], |_| {
        organise::Msg::ChooseLost.into()
    }),
    say(("file.back", "Put back what a phone threw away\u{2026}"), &[], |_| {
        organise::Msg::PutBack.into()
    }),
    say(("file.copy", "Make virtual copy"), &["Ctrl+'"], |_| organise::Msg::VirtualCopy.into()),
    say(("file.show", "Show in folder"), &[], |_| tools::Msg::Run(Tool::ShowInFolder).into()),
    say(("file.open", "Open in default app"), &[], |_| tools::Msg::Run(Tool::OpenFile).into()),
];
