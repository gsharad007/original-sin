use super::*;
use crate::develop::Term;

/// A made-up database in lensfun's format: a full-frame mount that also
/// takes an older one, two cameras on it, and a compact camera.
const DATABASE: &str = r#"<lensdatabase version="1">
  <mount><name>Testar Z</name><compat>Testar Old</compat></mount>
  <camera><maker>Testco</maker><model>Testco Z5</model><mount>Testar Z</mount><cropfactor>1.0</cropfactor></camera>
  <camera><maker>Testco</maker><model>Testco Z50</model><mount>Testar Z</mount><cropfactor>1.5</cropfactor></camera>
  <camera><maker>Pocketco</maker><model>Pocket One</model><model lang="en">One</model><mount>pocketOne</mount><cropfactor>4.8</cropfactor></camera>
  <lens>
    <maker>Testco</maker>
    <model>Testco Z 24-70mm f/4 S</model>
    <mount>Testar Z</mount>
    <cropfactor>1.0</cropfactor>
    <calibration>
      <distortion model="ptlens" focal="24" a="0.01" b="-0.04" c="0.02"/>
      <distortion model="ptlens" focal="35" a="0.005" b="-0.01" c="0.0"/>
      <distortion model="ptlens" focal="50" a="0.002" b="0.004" c="-0.003"/>
      <distortion model="ptlens" focal="70" a="0.001" b="0.008" c="-0.004"/>
      <tca model="poly3" focal="24" vr="1.0004" vb="0.9997" br="0.00002"/>
      <tca model="poly3" focal="70" vr="1.0001" vb="0.9999"/>
      <vignetting model="pa" focal="24" aperture="4" distance="1000" k1="-0.5" k2="0.1" k3="-0.02"/>
      <vignetting model="pa" focal="24" aperture="8" distance="1000" k1="-0.2" k2="0.02" k3="0"/>
      <vignetting model="pa" focal="70" aperture="4" distance="1000" k1="-0.3" k2="0.05" k3="0"/>
    </calibration>
  </lens>
  <lens>
    <maker>Oldco</maker>
    <model>Oldco 50mm f/1.8</model>
    <mount>Testar Old</mount>
    <cropfactor>1.5</cropfactor>
    <aspect-ratio>4:3</aspect-ratio>
    <calibration><distortion model="poly3" focal="50" k1="-0.01"/></calibration>
  </lens>
  <lens>
    <maker>Pocketco</maker>
    <model>Pocketco Pocket One &amp; compatibles (Standard)</model>
    <mount>pocketOne</mount>
    <cropfactor>4.8</cropfactor>
    <calibration><distortion model="poly5" focal="5" k1="-0.03" k2="0.01"/></calibration>
  </lens>
</lensdatabase>"#;

fn lenses() -> Lenses {
    let mut lenses = Lenses::default();
    assert_eq!(lenses.add(DATABASE), Ok(3));
    lenses
}

fn shot(camera: &str, lens: &str, focal: f64, aperture: Option<f64>) -> Shot {
    let camera_maker = if camera.starts_with("Pocket") { "Pocketco" } else { "Testco" };
    let (camera_maker, camera_model) = (camera_maker.to_owned(), camera.to_owned());
    Shot {
        camera_maker,
        camera_model,
        lens_model: lens.to_owned(),
        focal,
        aperture,
        ..Shot::default()
    }
}

fn term(value: f64) -> Term {
    super::fit::tests::term(value)
}

const ZOOM: &str = "Testco Z 24-70mm f/4 S";

#[test]
fn names_split_into_words_as_lensfun_splits_them() {
    let split = words("smc PENTAX-DA 12-24mm F4 ED AL [IF]");
    let expected = ["12", "24", "4", "al", "da", "ed", "if", "mm", "pentax", "smc"];
    assert_eq!(split, expected);
    assert_eq!(
        words("Sigma 18-35mm f/1.8 DC HSM | A"),
        ["1.8", "18", "35", "a", "dc", "hsm", "mm", "sigma"]
    );
    assert_eq!(words("Lens * + f"), ["*", "+", "lens"]);
}

#[test]
fn a_lens_is_found_by_every_word_on_a_mount_the_camera_takes() {
    let lenses = lenses();
    let found = lenses.find(&shot("Testco Z5", ZOOM, 24.0, Some(4.0))).expect("found");
    assert_eq!(found.lens, ZOOM);
    let profile = found.profile;
    assert_eq!(profile.bend, Some(Bend::PtLens([term(0.01), term(-0.04), term(0.02)])));
    assert_eq!(profile.shade, Some([term(-0.5), term(0.1), term(-0.02)]));
    assert_eq!((profile.scale, profile.aspect), (Term::ONE, term(1.5)));
    let in_any_order = shot("Testco Z5", "S f/4 24-70mm Z TESTCO", 24.0, None);
    assert_eq!(lenses.find(&in_any_order).map(|f| f.lens), Some(ZOOM.to_owned()));
    for missed in [
        shot("Testco Z5", "Testco Z 24-70mm f/2.8 S", 24.0, None),
        shot("Testco Z5", ZOOM, 100.0, None),
        shot("Testco Z5", "Oldco 50mm f/1.8", 50.0, None),
    ] {
        assert_eq!(lenses.find(&missed), None, "{missed:?}");
    }
}

#[test]
fn a_smaller_sensor_sees_less_of_the_lens_and_old_mounts_fit() {
    let lenses = lenses();
    let found = lenses.find(&shot("Testco Z50", ZOOM, 24.0, None)).expect("found");
    assert_eq!(found.profile.scale, term(1.0 / 1.5));
    assert_eq!(found.profile.shade, None, "no aperture, no shading");
    let old = lenses.find(&shot("Testco Z50", "Oldco 50mm f/1.8", 50.0, None)).expect("adapted");
    assert_eq!((old.profile.scale, old.profile.aspect), (Term::ONE, term(4.0 / 3.0)));
    let unknown = Shot { crop: Some(2.0), ..shot("Testco Z9", ZOOM, 24.0, None) };
    assert_eq!(lenses.find(&unknown).map(|f| f.profile.scale), Some(term(0.5)));
}

#[test]
fn between_measured_focal_lengths_the_bend_follows_lensfuns_spline() {
    let lenses = lenses();
    let found = lenses.find(&shot("Testco Z5", ZOOM, 40.0, None)).expect("found");
    let Some(Bend::PtLens([a, _, _])) = found.profile.bend else { panic!("{found:?}") };
    let t = (40.0 - 35.0) / (50.0 - 35.0);
    let (y1, y2, y3, y4) = (0.01 * 24.0, 0.005 * 35.0, 0.002 * 50.0, 0.001 * 70.0);
    let expected = fit::tests::spline(Some(y1), y2, y3, Some(y4), t) / 40.0;
    assert!((a.get() - expected).abs() < 1e-7, "{} {expected}", a.get());
    // Beyond the last measured, the nearest is used as it is.
    let wide = lenses.find(&shot("Testco Z5", ZOOM, 70.0, None)).expect("found");
    assert_eq!(wide.profile.bend, Some(Bend::PtLens([term(0.001), term(0.008), term(-0.004)])));
}

#[test]
fn shading_between_apertures_lies_between_their_measurements() {
    let lenses = lenses();
    let found = lenses.find(&shot("Testco Z5", ZOOM, 24.0, Some(5.6))).expect("found");
    let [k1, _, _] = found.profile.shade.expect("shaded");
    assert!((-0.5..-0.2).contains(&k1.get()), "{}", k1.get());
    let fringe = found.profile.fringe.expect("fringes");
    assert_eq!(fringe.terms()[0], term(1.0004));
}

#[test]
fn a_compact_camera_that_names_no_lens_uses_its_own() {
    let lenses = lenses();
    let found = lenses.find(&shot("Pocket One", "", 5.0, None)).expect("built in");
    assert!(found.lens.contains("Pocket One"));
    assert_eq!(lenses.find(&shot("Testco Z5", "", 24.0, None)), None, "a mount many lenses fit");
    assert_eq!(lenses.find(&shot("Nobody", "", 24.0, None)), None);
}

#[test]
fn a_lens_measured_on_two_sensors_is_chosen_by_the_cameras() {
    let mut lenses = lenses();
    // The same zoom measured again on the smaller sensor, as the
    // database lists many lenses.
    let smaller = DATABASE
        .replace(
            "<cropfactor>1.0</cropfactor>\n    <calibration>",
            "<cropfactor>1.5</cropfactor>\n    <calibration>",
        )
        .replace(r#"focal="24" a="0.01""#, r#"focal="24" a="0.03""#);
    assert_eq!(lenses.add(&smaller), Ok(3));
    assert_eq!(lenses.len(), 6);
    let first = |camera: &str| {
        let found = lenses.find(&shot(camera, ZOOM, 24.0, None)).expect("found");
        found.profile.bend.map(|b| b.terms()[0])
    };
    assert_eq!(first("Testco Z5"), Some(term(0.01)), "full frame: the full-frame measurement");
    assert_eq!(first("Testco Z50"), Some(term(0.03)), "the smaller sensor's own");
}

#[test]
fn bad_files_are_refused() {
    let mut lenses = lenses();
    assert!(lenses.add("<not closed").is_err() && lenses.add("<other/>").is_err());
    assert!(Lenses::default().is_empty() && !lenses.is_empty());
    assert_eq!(aspect("16:9").map(|a| (a * 9.0).round()), Some(16.0));
    assert_eq!(aspect("1.5"), Some(1.5));
}
