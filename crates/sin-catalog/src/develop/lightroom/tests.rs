use super::*;
use crate::{Meta, xmp};

fn settings(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

/// Settings as Lightroom writes them for a typical edit.
const EDITED: [(&str, &str); 22] = [
    ("Exposure2012", "+0.50"),
    ("Contrast2012", "+20"),
    ("Highlights2012", "-40"),
    ("Shadows2012", "+30"),
    ("Whites2012", "+12"),
    ("Blacks2012", "-20"),
    ("Clarity2012", "+10"),
    ("Dehaze", "+5"),
    ("Vibrance", "+20"),
    ("Saturation", "-10"),
    ("IncrementalTemperature", "+15"),
    ("LuminanceSmoothing", "25"),
    ("HueAdjustmentOrange", "-10"),
    ("SaturationAdjustmentBlue", "+30"),
    ("LuminanceAdjustmentMagenta", "-5"),
    ("ToneCurvePV2012", "0, 0;64, 50;192, 210;255, 255"),
    ("HasCrop", "True"),
    ("CropLeft", "0.1"),
    ("CropTop", "0.2"),
    ("CropRight", "0.9"),
    ("CropBottom", "0.8"),
    ("CropAngle", "0"),
];

fn edited() -> Vec<(String, String)> {
    settings(&EDITED)
}

#[test]
fn a_lightroom_edit_comes_as_near_as_this_apps_sliders_go() {
    let develop = recipe(&edited()).expect("an edit");
    let tone = [develop.exposure, develop.contrast, develop.highlights, develop.shadows];
    assert_eq!(tone, [33, 10, -40, 30], "half a stop; contrast halved");
    assert_eq!((develop.black, develop.white), (5, 252));
    assert_eq!((develop.clarity, develop.dehaze, develop.noise), (10, 5, 25));
    assert_eq!((develop.saturation, develop.warmth), (0, 15), "vibrance counts half");
    assert_eq!(develop.bands.hue[1], -10);
    assert_eq!(develop.bands.saturation[5], 30);
    assert_eq!(develop.bands.lightness[7], -5);
    assert_eq!(develop.curve.points(), [[64, 50], [192, 210]]);
    assert_eq!(develop.crop, Crop::new(0.1, 0.2, 0.9, 0.8));
    assert_eq!(develop.finish, Finish::Colour);
}

#[test]
fn edits_already_in_the_pixels_defaults_and_far_values() {
    let mut applied = edited();
    applied.push(("AlreadyApplied".to_owned(), "True".to_owned()));
    assert_eq!(recipe(&applied), None, "an exported photo has its edits already");
    let defaults =
        settings(&[("Exposure2012", "0.00"), ("Contrast2012", "0"), ("HasCrop", "False")]);
    assert_eq!(recipe(&defaults), None, "nothing changed, no recipe");
    let far = recipe(&settings(&[("Exposure2012", "+5.00"), ("Blacks2012", "+50")])).expect("edit");
    assert_eq!((far.exposure, far.black), (100, 0), "the slider's end; lifted blacks cannot be");
    let grey = recipe(&settings(&[("ConvertToGrayscale", "True")])).expect("edit");
    assert_eq!(grey.finish, Finish::BlackWhite);
    assert_eq!(recipe(&settings(&[("Exposure2012", "lots")])), None);
}

#[test]
fn a_crop_is_left_out_when_tilted_turned_or_whole() {
    let with = |extra: (&str, &str)| {
        let mut found = edited();
        found.retain(|(name, _)| name != extra.0);
        found.push((extra.0.to_owned(), extra.1.to_owned()));
        recipe(&found).and_then(|develop| develop.crop)
    };
    assert_eq!(with(("CropAngle", "2.5")), None, "tilted");
    assert_eq!(with(("Orientation", "6")), None, "turned");
    assert!(with(("Orientation", "1")).is_some(), "upright");
    assert_eq!(with(("HasCrop", "False")), None);
    let whole = settings(&[("HasCrop", "True"), ("CropRight", "1"), ("CropBottom", "1")]);
    assert_eq!(recipe(&whole), None);
}

const SIDECAR: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:tiff="http://ns.adobe.com/tiff/1.0/" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmp:Rating="2" tiff:Orientation="1" crs:Exposure2012="+1.00" crs:Clarity2012="+15"><crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>128, 140</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></crs:ToneCurvePV2012></rdf:Description></rdf:RDF></x:xmpmeta>"#;

#[test]
fn a_lightroom_sidecar_is_shown_until_this_apps_own_recipe_is_written() {
    let read = xmp::read(SIDECAR);
    assert_eq!((read.develop.exposure, read.develop.clarity), (66, 15));
    assert_eq!(read.develop.curve.points(), [[128, 140]]);
    let edited = Meta { develop: Develop { exposure: 10, ..Develop::default() }, ..read.clone() };
    let written = xmp::write(Some(SIDECAR), &edited);
    assert!(written.contains("crs:Exposure2012"), "Lightroom's settings are kept for it");
    assert_eq!(xmp::read(&written).develop, edited.develop, "this app's recipe wins");
    let reset = Meta { develop: Develop::default(), ..read };
    let written = xmp::write(Some(SIDECAR), &reset);
    assert!(written.contains("sin:Recipe=\"own\""));
    assert_eq!(xmp::read(&written).develop, Develop::default(), "a reset stays reset");
    assert_eq!(
        xmp::read(&xmp::write(Some(&written), &Meta::default())).develop,
        Develop::default()
    );
}

#[test]
fn lightroom_settings_inside_a_photo_are_said_for_it() {
    let said = xmp::said(SIDECAR);
    assert_eq!(said.stars, 2);
    assert!(said.edits.iter().any(|(name, value)| name == "Exposure2012" && value == "+1.00"));
    assert_eq!(Meta::told(&said).develop.exposure, 66);
    let plain =
        xmp::said(&SIDECAR.replace("crs:Exposure2012=\"+1.00\" crs:Clarity2012=\"+15\"", ""));
    let curve_only = recipe(&plain.edits).map(|develop| develop.curve.points().to_vec());
    assert_eq!(curve_only, Some(vec![[128, 140]]));
}
