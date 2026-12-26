//! Editing by name: the tools worked by hand, the tabs of the edits, and
//! the edits made in one go.

use sin_catalog::develop::{Adjust, Develop, Finish};

use super::{Command, Does, Title, does, say};
use crate::app::Msg;
use crate::app::library::retouch::{Brush, Msg as Retouch};
use crate::app::library::{Kit, Library, looks, viewer};

/// The photo open with this tab of the edits, as far as it is not already.
fn kit(library: &Library, kit: Kit) -> Vec<Msg> {
    let Some(at) = library.current() else { return Vec::new() };
    let shut = library.viewer.is_none();
    let open = shut.then(|| viewer::Msg::Open(at).into());
    let panel = (shut || !library.retouch.open).then(|| Retouch::Panel(true).into());
    open.into_iter().chain(panel).chain([looks::Msg::Kit(kit).into()]).collect()
}

fn hand(library: &Library, tab: Kit, brush: Brush) -> Vec<Msg> {
    let ready = kit(library, tab);
    let take = (!ready.is_empty()).then(|| Retouch::Brush(Some(brush)).into());
    ready.into_iter().chain(take).collect()
}

/// Opens the photo with the edits, or shuts them.
fn panel(library: &Library) -> Vec<Msg> {
    let turned = Retouch::Panel(!library.retouch.open).into();
    let open = library.viewer.is_some();
    if open { vec![turned] } else { kit(library, library.looks.kit) }
}

type Said = fn(&Library) -> Vec<Msg>;

const fn tool(title: Title, keys: super::Keys, said: Said) -> Command {
    does(title, keys, Does::Several(said))
}

fn fix(change: Adjust) -> Msg {
    Retouch::Adjust(change).into()
}

pub(super) const EDITS: [Command; 27] = [
    tool(("edit.panel", "Edit the photo, or stop"), &["E"], panel),
    tool(("edit.crop", "Crop\u{2026}"), &["Q C"], |l| hand(l, Kit::Fix, Brush::Crop)),
    tool(("edit.eyes", "Fix red eyes\u{2026}"), &["Q R"], |l| hand(l, Kit::Fix, Brush::RedEye)),
    tool(("edit.heal", "Heal a blemish\u{2026}"), &["Q H"], |l| hand(l, Kit::Fix, Brush::Heal)),
    tool(("edit.clone", "Clone a part\u{2026}"), &["Q K"], |l| hand(l, Kit::Fix, Brush::Clone)),
    tool(("edit.white", "Pick the white balance\u{2026}"), &["Q W"], |l| {
        hand(l, Kit::Colour, Brush::Neutral)
    }),
    tool(("edit.round", "Change a round area\u{2026}"), &["Q O"], |l| {
        hand(l, Kit::Areas, Brush::Radial)
    }),
    tool(("edit.fade", "Fade a change across\u{2026}"), &["Q G"], |l| {
        hand(l, Kit::Areas, Brush::Graduated)
    }),
    tool(("edit.focal", "Focal black & white\u{2026}"), &["Q F"], |l| {
        hand(l, Kit::Effects, Brush::Focal)
    }),
    say(("edit.lucky", "I'm feeling lucky: contrast and colour"), &["Q L"], |_| fix(Adjust::Lucky))
        .line("I'm feeling lucky"),
    say(("edit.contrast", "Auto contrast"), &["Q T"], |_| fix(Adjust::AutoContrast(true))),
    say(("edit.colour", "Auto colour"), &["Q A"], |_| fix(Adjust::AutoColour(true))),
    say(("edit.grey", "Black & white"), &["Q B"], |_| fix(Adjust::Finish(Finish::BlackWhite))),
    say(("edit.sepia", "Sepia"), &["Q S"], |_| fix(Adjust::Finish(Finish::Sepia))),
    say(("edit.uncrop", "Remove the crop"), &["Q X"], |_| fix(Adjust::Crop(None))),
    say(("edit.copy", "Copy edits"), &["Ctrl+Shift+C"], |_| Retouch::Copy.into()),
    say(("edit.paste", "Paste edits"), &["Ctrl+Shift+V"], |_| Retouch::Paste.into()),
    say(("edit.reset", "Reset all edits"), &["Ctrl+Shift+R"], |_| {
        fix(Adjust::All(Develop::default()))
    }),
    tool(("kit.fix", "Edit: Fix"), &["Q 1"], |l| kit(l, Kit::Fix)).line(TABS),
    tool(("kit.colour", "Edit: Colour"), &["Q 2"], |l| kit(l, Kit::Colour)).line(TABS),
    tool(("kit.hues", "Edit: Hues"), &["Q 3"], |l| kit(l, Kit::Hues)).line(TABS),
    tool(("kit.detail", "Edit: Detail"), &["Q 4"], |l| kit(l, Kit::Detail)).line(TABS),
    tool(("kit.lens", "Edit: Lens"), &["Q 5"], |l| kit(l, Kit::Lens)).line(TABS),
    tool(("kit.curve", "Edit: Curve"), &["Q 6"], |l| kit(l, Kit::Curve)).line(TABS),
    tool(("kit.areas", "Edit: Areas"), &["Q 7"], |l| kit(l, Kit::Areas)).line(TABS),
    tool(("kit.effects", "Edit: Effects"), &["Q 8"], |l| kit(l, Kit::Effects)).line(TABS),
    tool(("kit.presets", "Edit: Presets"), &["Q 9"], |l| kit(l, Kit::Presets)).line(TABS),
];

const TABS: &str = "The tabs of the edits";
