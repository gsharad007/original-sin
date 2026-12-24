//! A web gallery: a new folder holding a page of the chosen photos.
//!
//! The page shows them as a grid of thumbnails, each opening large with its
//! caption, the arrow keys or a swipe moving between them. Whoever looks can
//! pick photos and remark on them; the page keeps that in their browser and
//! makes a text of it to send back. It needs no server and no internet, so it
//! can be opened from the folder, copied to a stick or put on any web host.
//! Originals are only read.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use image::DynamicImage;

use sin_catalog::picks::Mark;
use sin_catalog::{Develop, Making, Rotation};
use sin_engine::Cancel;

use crate::embed::embed;
use crate::export::Format;
use crate::record;
use crate::watermark::{Watermark, stamp};
use sin_imaging::develop::developed;
use sin_imaging::kept::each_counted;
use sin_imaging::picture::{decode, encode_jpeg, fitted, rotated};

/// The longest side of each thumbnail, enough for a sharp grid on a
/// high-density screen.
const THUMB_SIDE: u32 = 480;
const QUALITY: u8 = 88;
const PAGE: &str = include_str!("gallery/page.html");
/// Why a photo was not made: the work was stopped first.
const STOPPED: &str = "stopped";

/// A photo for the gallery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GalleryItem {
    /// The photo, relative to the library.
    pub relative: PathBuf,
    /// What picks sent back from the page call it.
    pub mark: Mark,
    /// How it is turned.
    pub rotation: Rotation,
    /// Its edits.
    pub develop: Develop,
    /// The caption the page shows under it.
    pub caption: String,
    /// When it was taken, as the page shows it.
    pub when: String,
    /// An XMP packet for the large photo to carry besides how it was made,
    /// if any.
    pub xmp: Option<String>,
}

/// How a gallery is made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GalleryOptions {
    /// Where the gallery's own folder is made.
    pub parent: PathBuf,
    /// The page's title, also the name of the gallery's folder.
    pub title: String,
    /// The longest side of each large photo.
    pub side: u32,
    /// A mark to put on each photo, if any.
    pub watermark: Option<Watermark>,
}

/// What was made: the page to open, a line for each photo that could not
/// be made, and whether it was stopped before every photo was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gallery {
    /// The page to open.
    pub page: PathBuf,
    /// How many photos the page shows.
    pub shown: usize,
    /// A line for each photo that could not be made.
    pub problems: Vec<String>,
    /// Whether the work was stopped before every photo was made.
    pub stopped: bool,
}

/// One photo as written: its file name and the large picture's size.
struct Made {
    name: String,
    width: u32,
    height: u32,
}

/// Makes the gallery in a new folder named after its title, numbered if
/// that name is taken. Photos are made side by side.
///
/// # Errors
///
/// Fails when the folder or a page cannot be written.
pub fn make(
    root: &Path,
    items: &[GalleryItem],
    options: &GalleryOptions,
    cancel: &Cancel,
    report: &(dyn Fn(usize) + Sync),
) -> Result<Gallery, String> {
    let folder = new_folder(&options.parent, &options.title)?;
    for part in ["photos", "thumbs"] {
        fs::create_dir(folder.join(part)).map_err(|e| e.to_string())?;
    }
    let made = pictures(root, items, options, &folder, (cancel, report));
    let page = folder.join("index.html");
    let shown: Vec<_> = items
        .iter()
        .zip(&made)
        .filter_map(|(item, made)| Some((item, made.as_ref().ok()?)))
        .collect();
    fs::write(&page, html(&options.title, &shown)).map_err(|e| e.to_string())?;
    let shown = shown.len();
    let (stopped, problems): (Vec<_>, Vec<_>) =
        made.into_iter().filter_map(Result::err).partition(|why| why == STOPPED);
    Ok(Gallery { page, shown, problems, stopped: !stopped.is_empty() })
}

/// Each photo made side by side, counted as it is done; those not made
/// say why.
fn pictures(
    root: &Path,
    items: &[GalleryItem],
    options: &GalleryOptions,
    folder: &Path,
    (cancel, report): (&Cancel, &(dyn Fn(usize) + Sync)),
) -> Vec<Result<Made, String>> {
    let made = each_counted(items, (cancel, report), |at, item| {
        picture(root, item, options, folder, at + 1)
    });
    made.into_iter().map(|made| made.unwrap_or_else(|| Err(STOPPED.to_owned()))).collect()
}

/// A photo developed, turned and stamped, written large and as a thumbnail.
fn picture(
    root: &Path,
    item: &GalleryItem,
    options: &GalleryOptions,
    folder: &Path,
    number: usize,
) -> Result<Made, String> {
    let source = root.join(&item.relative);
    let bytes = fs::read(&source).map_err(|e| format!("{}: {e}", source.display()))?;
    let image =
        decode(&bytes, &source).ok_or_else(|| format!("{}: not a picture", source.display()))?;
    let image = DynamicImage::ImageRgba8(developed(&image, &item.develop, Some(options.side)));
    let mut large = rotated(image, item.rotation).into_rgba8();
    if let Some(watermark) = &options.watermark {
        stamp(&mut large, watermark);
    }
    let original = record::original(&item.relative, &bytes, (item.rotation, &item.develop));
    let how = (Format::Jpeg { quality: QUALITY }, Some(options.side), options.watermark.as_ref());
    written(&DynamicImage::ImageRgba8(large), item, record::copy(original, how), (folder, number))
}

/// The photo as shown written large and as a thumbnail, each saying how it
/// was made.
fn written(
    large: &DynamicImage,
    item: &GalleryItem,
    making: Making,
    (folder, number): (&Path, usize),
) -> Result<Made, String> {
    let name = format!("{number:04}.jpg");
    let write = |part: &str, bytes: Vec<u8>| {
        fs::write(folder.join(part).join(&name), bytes).map_err(|e| e.to_string())
    };
    write("photos", embed(&encode_jpeg(large, QUALITY), item.xmp.as_deref(), &making)?)?;
    let small = encode_jpeg(&fitted(large.clone(), THUMB_SIDE), QUALITY);
    write("thumbs", embed(&small, None, &making.with("Thumbnail", &THUMB_SIDE))?)?;
    Ok(Made { name, width: large.width(), height: large.height() })
}

/// A new folder for the gallery: its title made safe for a file name, then
/// numbered from 2 while that is taken. Nothing already there is touched.
fn new_folder(parent: &Path, title: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let base = folder_name(title);
    for number in 1..1000 {
        let name = if number == 1 { base.clone() } else { format!("{base} ({number})") };
        let folder = parent.join(name);
        match fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("Every gallery folder name is taken.".to_owned())
}

/// A title as a folder name on Windows and Linux alike.
fn folder_name(title: &str) -> String {
    let kept: String = title
        .chars()
        .map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { ' ' } else { c })
        .collect();
    let words = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = words.trim_matches('.').chars().take(80).collect();
    if name.trim().is_empty() { "Gallery".to_owned() } else { name.trim().to_owned() }
}

/// The page: the title, how many photos, and each as a link to its large
/// picture around its thumbnail, sized so rows fill the width.
fn html(title: &str, shown: &[(&GalleryItem, &Made)]) -> String {
    let photos: Vec<String> = shown.iter().map(|(item, made)| figure(item, made)).collect();
    let count =
        if shown.len() == 1 { "1 photo".to_owned() } else { format!("{} photos", shown.len()) };
    PAGE.replace("{{title}}", &escape(title))
        .replace("{{count}}", &count)
        .replace("{{photos}}", &photos.join("\n"))
}

fn figure(item: &GalleryItem, made: &Made) -> String {
    let shape = f64::from(made.width) / f64::from(made.height.max(1));
    let (caption, when) = (escape(&item.caption), escape(&item.when));
    format!(
        r#"<a class="photo" href="photos/{name}" data-id="{mark}" data-caption="{caption}" data-when="{when}" style="flex: {grow:.0} 1 {basis:.0}px; aspect-ratio: {w} / {h}"><img src="thumbs/{name}" alt="{caption}" loading="lazy"></a>"#,
        name = made.name,
        mark = item.mark,
        grow = shape * 100.0,
        basis = shape * 220.0,
        w = made.width,
        h = made.height,
    )
}

/// Text made safe to put in a page or an attribute.
fn escape(text: &str) -> String {
    text.chars().fold(String::with_capacity(text.len()), |mut out, c| {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
        out
    })
}

#[cfg(test)]
mod tests;
