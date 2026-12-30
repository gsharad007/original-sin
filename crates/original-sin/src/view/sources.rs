//! Where photos come from: phones and cameras plugged in, and Google Drive.
//! Choosing one makes it the import folder; the wizard does the rest.

use eframe::egui::{self, CollapsingHeader, RichText, TextEdit};
use sin_cloud::drive::RemoteFile;

mod left;

pub(crate) use left::left;

use super::library::fixed::line;
use super::library::muted;
use super::widgets::card;
use crate::app::drive::{Drive, Msg as DriveMsg, Stage};
use crate::app::phone::{self, Phone};
use crate::app::{App, Msg, home};
use crate::text;
use crate::theme;
use sin_devices::{Device, Place};

pub(crate) fn show(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    card(ui, None, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(RichText::new("Phones and cameras").strong());
        ui.horizontal_wrapped(|ui| {
            picked.extend(ui.button("Look again").clicked().then_some(Msg::DetectDevices));
            let send = ui.button("Send from a phone\u{2026}").on_hover_text(SEND);
            picked.extend(send.clicked().then(|| home::Msg::Ask.into()));
            picked.extend(app.devices.iter().filter_map(|device| chip(device, ui)));
            if app.devices.is_empty() {
                ui.label(muted(none_found(app.looking)));
            }
        });
        line(ui, ui.available_width(), copying(&app.phone));
    });
    picked
}

const LOOKING: &str = "Looking for phones and cameras\u{2026}";
const PLUG_IN: &str =
    "Plug in a phone (as a USB drive or file transfer), a camera or a card reader.";
const SEND: &str = "Over your home network, from the phone's own browser: nothing to install.";

const fn none_found(looking: bool) -> &'static str {
    if looking { LOOKING } else { PLUG_IN }
}

/// Google Drive, below the rest of the page, which opening it leaves in
/// place.
pub(crate) fn online(drive: &Drive, ui: &mut egui::Ui) -> Vec<Msg> {
    let header = CollapsingHeader::new("Google Drive");
    header.show(ui, |ui| self::drive(drive, ui)).body_returned.unwrap_or_default()
}

fn chip(device: &Device, ui: &mut egui::Ui) -> Option<Msg> {
    let chip = ui.button(format!("\u{1f4f7}  {}", device.name)).on_hover_text(device.shown());
    chip.clicked().then(|| chosen(device))
}

/// Choosing a device: a mounted one is imported from straight away; one
/// the Windows shell reaches is copied from first.
fn chosen(device: &Device) -> Msg {
    match &device.place {
        Place::Folder(folder) => Msg::UseSource(folder.clone()),
        Place::Portable(portable) => phone::Msg::Copy(device.name.clone(), portable.clone()).into(),
    }
}

/// How copying from a phone or camera is going, or how it went.
fn copying(phone: &Phone) -> RichText {
    match &phone.stage {
        phone::Stage::Idle => RichText::default(),
        phone::Stage::Copying { device, done, total } => RichText::new(format!(
            "Copying {} of {} from {device}\u{2026}",
            text::count(*done),
            text::count(*total)
        )),
        phone::Stage::Done { staged, .. } => {
            let told = phone::told(&phone.stage).unwrap_or_default();
            let failed = staged.failed.iter().take(5).map(String::as_str);
            let said = std::iter::once(told.as_str()).chain(failed).collect::<Vec<_>>().join("  ");
            let said = RichText::new(said);
            if staged.failed.is_empty() { said } else { said.color(theme::DANGER) }
        }
        phone::Stage::Failed(why) => RichText::new(why).color(theme::DANGER),
    }
}

fn drive(drive: &Drive, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    match &drive.account {
        None => picked.extend(sign_in(drive, ui)),
        Some(account) => {
            ui.horizontal(|ui| {
                ui.label(format!("Signed in as {account}"));
                picked.extend(ui.button("Sign out").clicked().then(|| DriveMsg::SignOut.into()));
            });
            picked.extend(folder(drive, ui));
        }
    }
    picked.extend(stage(&drive.stage, ui));
    picked
}

const OWN_CLIENT: &str = "Uses your own Google Cloud OAuth client (type: Desktop app). It reads \
                            your Drive, and adds files to it only when you upload.";

fn sign_in(drive: &Drive, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label(muted(OWN_CLIENT));
    let mut id = drive.client.id.clone();
    let mut secret = drive.client.secret.clone();
    let mut picked = Vec::new();
    if ui.add(TextEdit::singleline(&mut id).hint_text("Client ID")).changed() {
        picked.push(DriveMsg::ClientId(id).into());
    }
    if ui.add(TextEdit::singleline(&mut secret).hint_text("Client secret").password(true)).changed()
    {
        picked.push(DriveMsg::ClientSecret(secret).into());
    }
    ui.horizontal(|ui| {
        let ready = drive.client.is_set() && !drive.is_busy();
        picked.extend(button(ui, ready, "Sign in with Google\u{2026}", DriveMsg::SignIn));
        if drive.is_busy() {
            picked.extend(button(ui, true, text::CANCEL, DriveMsg::Cancel));
        }
    });
    picked
}

fn folder(drive: &Drive, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut link = drive.link.clone();
    let mut picked = Vec::new();
    let typed = ui.add(
        TextEdit::singleline(&mut link)
            .hint_text("Folder link, or empty for all of My Drive")
            .desired_width(f32::INFINITY),
    );
    picked.extend(typed.changed().then(|| DriveMsg::Link(link).into()));
    ui.horizontal(|ui| {
        let listed = matches!(drive.stage, Stage::Listed(_));
        picked.extend(button(ui, !drive.is_busy(), "Find photos", DriveMsg::List));
        picked.extend(button(ui, listed, "Download for import", DriveMsg::Download));
        picked.extend(button(ui, drive.is_busy(), text::CANCEL, DriveMsg::Cancel));
    });
    picked
}

fn button(ui: &mut egui::Ui, enabled: bool, label: &str, msg: DriveMsg) -> Option<Msg> {
    ui.add_enabled(enabled, egui::Button::new(label)).clicked().then(|| msg.into())
}

fn stage(stage: &Stage, ui: &mut egui::Ui) -> Vec<Msg> {
    match stage {
        Stage::Idle => {}
        Stage::Failed(why) => {
            ui.label(RichText::new(why).color(theme::DANGER));
        }
        _ => {
            ui.label(describe(stage));
        }
    }
    Vec::new()
}

fn describe(stage: &Stage) -> String {
    match stage {
        Stage::Idle | Stage::Failed(_) => String::new(),
        Stage::SigningIn => "Finish signing in in your browser\u{2026}".to_owned(),
        Stage::Listing => "Looking through the folder\u{2026}".to_owned(),
        Stage::Listed(files) => listed(files),
        Stage::Downloading { done, total, failed } => {
            format!("Downloading {done} of {total} ({failed} failed)")
        }
        Stage::Done { saved, already, failed, .. } => {
            format!("Downloaded {saved}, {already} were already here, {} failed.", failed.len())
        }
    }
}

fn listed(files: &[RemoteFile]) -> String {
    let bytes: u64 = files.iter().filter_map(|f| f.size).sum();
    format!("Found {} photos and videos ({}).", files.len(), text::human_bytes(bytes))
}
