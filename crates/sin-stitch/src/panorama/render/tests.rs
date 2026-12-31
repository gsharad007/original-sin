use super::super::lens::Lens;
use super::*;

/// Two photos side by side, their middles 40 pixels apart, on a panorama
/// of 140 by 60.
fn plan() -> Plan {
    let lens = Lens::new((100, 60), Some(50.0));
    let laid =
        [-20.0, 20.0].map(|x| Laid { lens, place: Similarity { a: 1.0, b: 0.0, x, y: 0.0 } });
    let area = Area { left: -70.0, top: -30.0, width: 140, height: 60 };
    Plan { laid: laid.to_vec(), gains: vec![[1.0; 3]; 2], area, scale: 1.0, size: (140, 60) }
}

#[test]
fn each_part_is_taken_from_the_photo_whose_middle_is_nearest() {
    let plan = plan();
    let drawing = Drawing::new(&plan);
    let nearest =
        |x: u32| [0, 1].map(|photo| drawing.is_nearest(photo, (drawing.point((x, 30)), (x, 30))));
    assert_eq!([40, 69].map(nearest), [[true, false]; 2]);
    assert_eq!([71, 100].map(nearest), [[false, true]; 2]);
    assert_eq!(nearest(70), [true, false], "the first where both are as near");
}

#[test]
fn a_photo_weighs_nothing_where_it_does_not_reach() {
    let plan = plan();
    let drawing = Drawing::new(&plan);
    let (picture, tables) = (Deep::new(100, 60), [1.0; 3].map(table));
    let weight = |photo, x| drawing.pixel(photo, &picture, &tables, (x, 30))[3];
    assert_eq!([weight(0, 60), weight(1, 60), weight(1, 90)], [1.0, 0.0, 1.0]);
    assert_eq!([weight(0, 139), weight(1, 139)], [0.0, 0.0], "past the edge of both");
}
