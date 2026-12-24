//! The pages written as a PDF: each photo a JPEG placed in its space.

use pdf_writer::{Content, Filter, Name, Pdf, Rect, Ref};

use super::Paper;
use super::layout::Area;
use sin_cast::NearestFrom;

/// A photo ready for the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    pub(crate) jpeg: Vec<u8>,
    pub(crate) pixels: (u32, u32),
    pub(crate) area: Area,
}

/// A PDF of `pages`, each the size of `paper`, with an XMP packet that
/// tells of it.
pub(crate) fn document(paper: Paper, pages: &[Vec<Placed>], packet: &str) -> Vec<u8> {
    let mut pdf = Pdf::new();
    let mut next = Ref::new(1);
    let (catalog, tree, details) = (next.bump(), next.bump(), next.bump());
    pdf.catalog(catalog).pages(tree).metadata(details);
    pdf.metadata(details, packet.as_bytes());
    let kids: Vec<Ref> =
        pages.iter().map(|page| write(&mut pdf, &mut next, (paper, tree), page)).collect();
    pdf.pages(tree).kids(kids.iter().copied()).count(whole(kids.len()));
    pdf.finish()
}

fn write(pdf: &mut Pdf, next: &mut Ref, (paper, tree): (Paper, Ref), photos: &[Placed]) -> Ref {
    let (page_id, content_id) = (next.bump(), next.bump());
    let mut content = Content::new();
    let mut images = Vec::new();
    for (n, placed) in photos.iter().enumerate() {
        let id = embed(pdf, next, placed);
        let name = format!("P{n}");
        let at = matrix(paper, placed.area);
        content.save_state().transform(at).x_object(Name(name.as_bytes())).restore_state();
        images.push((name, id));
    }
    pdf.stream(content_id, &content.finish());
    let mut page = pdf.page(page_id);
    page.media_box(Rect::new(0.0, 0.0, points(paper.width), points(paper.height)));
    page.parent(tree).contents(content_id);
    page.resources()
        .x_objects()
        .pairs(images.iter().map(|(name, id)| (Name(name.as_bytes()), *id)));
    page_id
}

/// Stretches an image, one unit square, over `area`; PDF pages count up
/// from the bottom.
fn matrix(paper: Paper, area: Area) -> [f32; 6] {
    let bottom = paper.height.saturating_sub(area.y + area.height);
    [points(area.width), 0.0, 0.0, points(area.height), points(area.x), points(bottom)]
}

/// Writes the photo's JPEG as it is, which PDF readers decode themselves.
fn embed(pdf: &mut Pdf, next: &mut Ref, placed: &Placed) -> Ref {
    let id = next.bump();
    let mut image = pdf.image_xobject(id, &placed.jpeg);
    image.filter(Filter::DctDecode);
    image.width(whole(placed.pixels.0)).height(whole(placed.pixels.1));
    image.color_space().device_rgb();
    image.bits_per_component(8);
    id
}

/// Tenths of a millimetre in PDF points, 72 to the inch.
fn points(tenths: u32) -> f32 {
    f32::nearest_from(tenths) * 72.0 / 254.0
}

fn whole(count: impl TryInto<i32>) -> i32 {
    count.try_into().unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(pdf: &[u8]) -> String {
        String::from_utf8_lossy(pdf).into_owned()
    }

    #[test]
    fn every_page_has_the_paper_size_and_its_photos() {
        let photo = Placed {
            jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9],
            pixels: (30, 20),
            area: Area { x: 60, y: 60, width: 300, height: 200 },
        };
        let pages = [vec![photo.clone(), photo.clone()], vec![photo]];
        let pdf = text(&document(Paper::A4, &pages, "<packet/>"));
        assert!(pdf.starts_with("%PDF-"));
        assert!(pdf.contains("/Count 2"));
        assert_eq!(pdf.matches("/Type /Page\n").count() + pdf.matches("/Type /Page ").count(), 2);
        assert_eq!(pdf.matches("/DCTDecode").count(), 3);
        assert!(pdf.contains("/MediaBox [0 0 595.2756 841.8898]"), "{pdf}");
        assert!(pdf.contains("/P1 Do"));
        assert!(pdf.contains("/Metadata") && pdf.contains("<packet/>"));
    }

    #[test]
    fn no_pages_still_make_a_document() {
        let pdf = text(&document(Paper::LETTER, &[], ""));
        assert!(pdf.contains("/Count 0") && pdf.trim_end().ends_with("%%EOF"));
    }
}
