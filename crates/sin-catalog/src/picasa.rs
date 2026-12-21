//! Picasa kept stars, captions, albums, rotations and named faces in a
//! `.picasa.ini` next to the photos. This reads them so nothing is lost.

use std::collections::BTreeMap;

use crate::meta::{Area, Edit, Face, Rotation, Tag};
use crate::xml;

/// What a `.picasa.ini` says of one photo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PicasaFile {
    /// Whether it is starred.
    pub starred: bool,
    /// Its caption.
    pub caption: Option<String>,
    /// Its keywords.
    pub keywords: Vec<String>,
    /// The IDs of the albums it is in.
    pub albums: Vec<String>,
    /// Each face marked on it, with the ID of the contact it is.
    pub faces: Vec<(Area, String)>,
    /// How it is turned.
    pub rotation: Rotation,
}

/// What one folder's `.picasa.ini` says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PicasaFolder {
    /// The name of each album, by its ID.
    pub albums: BTreeMap<String, String>,
    /// The name of each contact, by its ID.
    pub contacts: BTreeMap<String, String>,
    /// What it says of each photo, by its file name.
    pub files: BTreeMap<String, PicasaFile>,
}

impl PicasaFolder {
    /// Reads the text of a `.picasa.ini`; lines it does not know are skipped.
    pub fn parse(text: &str) -> Self {
        let mut folder = Self::default();
        let mut section = String::new();
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                name.clone_into(&mut section);
            } else if let Some((key, value)) = line.split_once('=') {
                folder.take(&section, key.trim(), value.trim());
            }
        }
        folder
    }

    fn take(&mut self, section: &str, key: &str, value: &str) {
        if let Some(id) = section.strip_prefix(".album:") {
            if key == "name" {
                self.albums.insert(id.to_owned(), value.to_owned());
            }
        } else if section == "Contacts2" || section == "Contacts" {
            let name = value.split(';').next().unwrap_or_default().trim();
            if !name.is_empty() {
                self.contacts.insert(key.to_owned(), name.to_owned());
            }
        } else if !section.is_empty() && section != "Picasa" && !section.starts_with('.') {
            self.files.entry(section.to_owned()).or_default().take(key, value);
        }
    }

    /// The edits that carry one file's Picasa data over, with people named
    /// from this folder's contacts or the global `contacts.xml`.
    pub fn edits(&self, file: &str, contacts: &BTreeMap<String, String>) -> Vec<Edit> {
        let Some(found) = self.files.get(file) else { return Vec::new() };
        let mut edits = Vec::new();
        if found.starred {
            edits.push(Edit::Favorite(true));
        }
        edits.extend(found.caption.clone().map(|c| Edit::Caption(Some(c))));
        edits.extend(found.keywords.iter().filter_map(|k| Tag::parse(k)).map(Edit::AddTag));
        if found.rotation.turns() > 0 {
            edits.push(Edit::Rotate(found.rotation));
        }
        edits.extend(found.faces.iter().filter_map(|(area, id)| {
            let name = self.contacts.get(id).or_else(|| contacts.get(id))?;
            Some(Edit::AddPerson(Face { name: name.clone(), area: Some(*area) }))
        }));
        edits
    }

    /// Album name to the files in this folder that belong to it.
    #[must_use]
    pub fn album_members(&self) -> BTreeMap<String, Vec<String>> {
        let mut members: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (file, found) in &self.files {
            for id in &found.albums {
                let name = self.albums.get(id).cloned().unwrap_or_else(|| id.clone());
                members.entry(name).or_default().push(file.clone());
            }
        }
        members
    }
}

impl PicasaFile {
    fn take(&mut self, key: &str, value: &str) {
        match key {
            "star" => self.starred = value.eq_ignore_ascii_case("yes"),
            "caption" => self.caption = Some(value.to_owned()).filter(|c| !c.is_empty()),
            "keywords" => self.keywords = split_list(value),
            "albums" => self.albums = split_list(value),
            "faces" => self.faces = value.split(';').filter_map(face).collect(),
            "rotate" => self.rotation = rotation(value),
            _ => {}
        }
    }
}

fn split_list(value: &str) -> Vec<String> {
    value.split(',').map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned).collect()
}

fn rotation(value: &str) -> Rotation {
    let turns = value
        .trim()
        .strip_prefix("rotate(")
        .and_then(|v| v.strip_suffix(')'))
        .and_then(|v| v.parse::<u8>().ok());
    turns.map(Rotation::quarter_turns).unwrap_or_default()
}

/// `rect64(3f845bcb59418507),8e62398ebda8c1a5`: four 16-bit edges and a contact.
fn face(entry: &str) -> Option<(Area, String)> {
    let (rect, contact) = entry.split_once(',')?;
    let hex = rect.trim().strip_prefix("rect64(")?.strip_suffix(')')?;
    let bits = u64::from_str_radix(hex, 16).ok()?;
    let edge =
        |shift: u32| f64::from(u16::try_from((bits >> shift) & 0xFFFF).unwrap_or(0)) / 65535.0;
    let (left, top, right, bottom) = (edge(48), edge(32), edge(16), edge(0));
    let area = Area::from_fractions(
        f64::midpoint(left, right),
        f64::midpoint(top, bottom),
        (right - left).abs(),
        (bottom - top).abs(),
    )?;
    let contact = contact.trim();
    (!contact.is_empty() && contact != "ffffffffffffffff").then(|| (area, contact.to_owned()))
}

/// The id-to-name map of Picasa's global `contacts.xml`.
#[must_use]
pub fn contacts_xml(text: &str) -> BTreeMap<String, String> {
    let Some(document) = xml::parse(text) else { return BTreeMap::new() };
    let Some(root) = document.root() else { return BTreeMap::new() };
    let mut all = root.descendants();
    all.insert(0, root);
    all.into_iter()
        .filter(|e| e.name.local == "contact")
        .filter_map(|e| {
            let attr = |key: &str| {
                e.attrs.iter().find(|a| a.name.local == key).map(crate::xml::Attr::value)
            };
            Some((attr("id")?, attr("name").filter(|n| !n.trim().is_empty())?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::Meta;

    const INI: &str = "[Picasa]\nname=Summer\n[.album:a1]\nname=Best of\ntoken=x\n[Contacts2]\n8e62398ebda8c1a5=Ada Lovelace;;\nempty=;;\n[IMG_1.JPG]\nstar=yes\ncaption=On the beach\nkeywords=sea, Places/Spain\nalbums=a1,zz\nfaces=rect64(3f845bcb59418507),8e62398ebda8c1a5;rect64(1),ffffffffffffffff;junk\nrotate=rotate(1)\n[IMG_2.JPG]\nalbums=a1\n";

    #[test]
    fn a_picasa_ini_yields_every_field() {
        let folder = PicasaFolder::parse(INI);
        assert_eq!(folder.albums.get("a1").map(String::as_str), Some("Best of"));
        assert_eq!(folder.contacts.len(), 1);
        let file = &folder.files["IMG_1.JPG"];
        assert!(file.starred);
        assert_eq!(file.caption.as_deref(), Some("On the beach"));
        assert_eq!(file.keywords, ["sea", "Places/Spain"]);
        assert_eq!(file.faces.len(), 1);
        assert_eq!(file.rotation.degrees(), 90);
    }

    #[test]
    fn edits_carry_picasa_data_into_our_metadata() {
        let folder = PicasaFolder::parse(INI);
        let edits = folder.edits("IMG_1.JPG", &BTreeMap::new());
        let meta = edits.iter().fold(Meta::default(), |meta, edit| edit.applied(&meta));
        assert!(meta.favorite && meta.rotation.degrees() == 90);
        assert_eq!(meta.tags.len(), 2);
        assert_eq!(meta.people[0].name, "Ada Lovelace");
        let area = meta.people[0].area.expect("area");
        assert!(area.x > 0 && area.w > 0);
        assert_eq!(folder.edits("missing.jpg", &BTreeMap::new()), Vec::<Edit>::new());
    }

    #[test]
    fn faces_fall_back_to_the_global_contacts() {
        let folder = PicasaFolder::parse("[a.jpg]\nfaces=rect64(0000000080008000),42\n");
        assert_eq!(folder.edits("a.jpg", &BTreeMap::new()), Vec::<Edit>::new());
        let global = BTreeMap::from([("42".to_owned(), "Grace".to_owned())]);
        assert_eq!(folder.edits("a.jpg", &global).len(), 1);
    }

    #[test]
    fn albums_list_their_members_by_name() {
        let members = PicasaFolder::parse(INI).album_members();
        assert_eq!(members["Best of"], ["IMG_1.JPG", "IMG_2.JPG"]);
        assert_eq!(members["zz"], ["IMG_1.JPG"]);
    }

    #[test]
    fn odd_rotations_are_ignored() {
        assert_eq!(rotation("rotate(x)"), Rotation::default());
        assert_eq!(rotation("flip"), Rotation::default());
    }

    #[test]
    fn contacts_xml_maps_ids_to_names() {
        let xml = r#"<contacts><contact id="1" name="Ada" modified="x"/><contact id="2" name=" "/><contact name="Nobody"/></contacts>"#;
        let contacts = contacts_xml(xml);
        assert_eq!(contacts.len(), 1);
        assert_eq!(contacts["1"], "Ada");
        assert!(contacts_xml("<<").is_empty());
    }
}
