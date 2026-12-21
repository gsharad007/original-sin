//! What a photo's own XMP packet says: the stars, tags, caption, people
//! and credits, Windows Photo Gallery's people included. Edits, turns,
//! places and dates are left out: the file gives those itself, and only
//! the user's own say goes in a sidecar.

use sin_core::{Person, Said};

use super::{Found, RDF, Value, descriptions, fields};
use crate::develop::lightroom;
use crate::meta::{Area, Flag, Meta};
use crate::xml;

/// Windows Photo Gallery's people: `MP:RegionInfo`.
const MP: &str = "http://ns.microsoft.com/photo/1.2/";
const MP_REG: &str = "http://ns.microsoft.com/photo/1.2/t/Region#";

/// What the packet embedded in a photo says of it.
#[must_use]
pub fn said(text: &str) -> Said {
    let Some(document) = xml::parse(text) else { return Said::default() };
    let mut found = Found::default();
    let mut windows = Vec::new();
    for description in descriptions(&document) {
        for (name, value) in fields(description) {
            if name.is(MP, "RegionInfo") {
                windows.extend(microsoft(&value));
            } else {
                found.take(name, &value);
            }
        }
    }
    let edits = found.lightroom.clone();
    let mut said = of(&found.finish());
    said.fill(Said { people: windows, ..Said::default() });
    if lightroom::recipe(&edits).is_some() {
        said.edits = edits;
    }
    said
}

/// The part of `meta` a photo can say of itself.
fn of(meta: &Meta) -> Said {
    let area = |area: Area| [area.x, area.y, area.w, area.h];
    Said {
        stars: meta.rating.stars(),
        rejected: meta.flag == Flag::Rejected,
        label: meta.label.map(|label| label.name().to_owned()),
        tags: meta.tags.iter().map(|tag| tag.as_str().to_owned()).collect(),
        caption: meta.caption.clone(),
        people: meta
            .people
            .iter()
            .map(|face| Person { name: face.name.clone(), area: face.area.map(area) })
            .collect(),
        creator: meta.creator.clone(),
        copyright: meta.copyright.clone(),
        edits: Vec::new(),
    }
}

/// The people Windows Photo Gallery named, each region's rectangle given
/// from its top left corner.
fn microsoft(value: &Value<'_>) -> Vec<Person> {
    let Value::Node(info) = value else { return Vec::new() };
    let regions = info.descendants().into_iter().filter(|e| e.name.is(RDF, "li"));
    regions
        .filter_map(|region| {
            let fields = fields(region);
            let text = |local: &str| {
                fields.iter().find(|(n, _)| n.is(MP_REG, local)).map(|(_, v)| v.text())
            };
            let name = text("PersonDisplayName")?.trim().to_owned();
            let area = text("Rectangle").and_then(|r| rectangle(&r));
            (!name.is_empty()).then_some(Person { name, area })
        })
        .collect()
}

/// `x, y, w, h` from the top left, as the centre-based area this app keeps.
fn rectangle(text: &str) -> Option<[u16; 4]> {
    let parts: Vec<f64> = text.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let [x, y, w, h] = parts.as_slice() else { return None };
    let area = Area::from_fractions(x + w / 2.0, y + h / 2.0, *w, *h)?;
    Some([area.x, area.y, area.w, area.h])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(body: &str) -> String {
        format!(
            r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">{body}</rdf:RDF></x:xmpmeta><?xpacket end="w"?>"#
        )
    }

    #[test]
    fn lightroom_stars_labels_keywords_and_credits_are_said() {
        let text = packet(concat!(
            r#"<rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:lr="http://ns.adobe.com/lightroom/1.0/" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmp:Rating="4" xmp:Label="Red" crs:Exposure2012="+0.50">
            <dc:subject><rdf:Bag><rdf:li>Paris</rdf:li><rdf:li>Places</rdf:li><rdf:li>dog</rdf:li></rdf:Bag></dc:subject>
            <lr:hierarchicalSubject><rdf:Bag><rdf:li>Places|Paris</rdf:li></rdf:Bag></lr:hierarchicalSubject>
            <dc:description><rdf:Alt><rdf:li xml:lang="x-default">Eiffel tower</rdf:li></rdf:Alt></dc:description>
            <dc:creator><rdf:Seq><rdf:li>Ann Lee</rdf:li></rdf:Seq></dc:creator>
            <dc:rights><rdf:Alt><rdf:li xml:lang="x-default">"#,
            "\u{a9}",
            r#" Ann Lee</rdf:li></rdf:Alt></dc:rights>
            </rdf:Description>"#
        ));
        let said = said(&text);
        assert_eq!((said.stars, said.rejected), (4, false));
        assert_eq!(said.label.as_deref(), Some("Red"));
        assert_eq!(said.tags, ["Places/Paris", "dog"]);
        assert_eq!(said.caption.as_deref(), Some("Eiffel tower"));
        assert_eq!(said.creator.as_deref(), Some("Ann Lee"));
        assert_eq!(said.copyright.as_deref(), Some("\u{a9} Ann Lee"));
    }

    #[test]
    fn windows_people_are_said_with_their_faces_and_a_minus_one_is_rejected() {
        let text = packet(
            r#"<rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:MP="http://ns.microsoft.com/photo/1.2/" xmlns:MPRI="http://ns.microsoft.com/photo/1.2/t/RegionInfo#" xmlns:MPReg="http://ns.microsoft.com/photo/1.2/t/Region#" xmp:Rating="-1">
            <MP:RegionInfo rdf:parseType="Resource"><MPRI:Regions><rdf:Bag>
            <rdf:li MPReg:Rectangle="0.1, 0.2, 0.2, 0.4" MPReg:PersonDisplayName="Bob Smith"/>
            <rdf:li rdf:parseType="Resource"><MPReg:PersonDisplayName>Cy</MPReg:PersonDisplayName></rdf:li>
            <rdf:li MPReg:Rectangle="0.5, 0.5, 0.1, 0.1"/>
            </rdf:Bag></MPRI:Regions></MP:RegionInfo></rdf:Description>"#,
        );
        let said = said(&text);
        assert!(said.rejected);
        let bob = Person { name: "Bob Smith".to_owned(), area: Some([2000, 4000, 2000, 4000]) };
        let cy = Person { name: "Cy".to_owned(), area: None };
        assert_eq!(said.people, [bob, cy], "an unnamed region is nobody");
    }

    #[test]
    fn named_regions_dates_and_places_and_broken_packets() {
        let text = packet(
            r#"<rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" xmlns:mwg-rs="http://www.metadataworkinggroup.com/schemas/regions/" xmlns:stArea="http://ns.adobe.com/xmp/sType/Area#" exif:DateTimeOriginal="2020-01-02T03:04:05" exif:GPSLatitude="51,30.0N" exif:GPSLongitude="0,7.5W">
            <mwg-rs:Regions rdf:parseType="Resource"><mwg-rs:RegionList><rdf:Bag>
            <rdf:li rdf:parseType="Resource"><mwg-rs:Name>Ann</mwg-rs:Name><mwg-rs:Type>Face</mwg-rs:Type>
            <mwg-rs:Area stArea:x="0.5" stArea:y="0.5" stArea:w="0.2" stArea:h="0.3"/></rdf:li>
            </rdf:Bag></mwg-rs:RegionList></mwg-rs:Regions></rdf:Description>"#,
        );
        let said = said(&text);
        let ann = Person { name: "Ann".to_owned(), area: Some([5000, 5000, 2000, 3000]) };
        assert_eq!(said.people, [ann]);
        assert!(Said { people: Vec::new(), ..said }.is_empty(), "dates and places are not said");
        assert!(super::said("<x:xmpmeta").is_empty());
        assert_eq!(rectangle("0.1, 0.2, 0.3"), None);
        assert_eq!(rectangle("0.9, 0.9, 0.5, 0.5"), None, "beyond the picture");
    }
}
