use std::path::Path;

use sin_catalog::develop::{Adjust, Area, Develop, Effect, Local, Neutral, Patch, Point, Spot};

use super::{Brush, FOCAL_SIZE, camera};
use crate::app::library::{Cmd, Library};

impl Library {
    /// A press with a brush, found on the photo as it comes from the
    /// camera and sized by the brush.
    pub(super) fn press(&mut self, point: (f64, f64), shown: (f64, f64)) -> Vec<Cmd> {
        let Some(recipe) = self.current_develop() else { return Vec::new() };
        let camera = camera(&recipe, shown);
        let (x, y) = recipe.source_point(point, camera);
        if self.retouch.brush == Some(Brush::Neutral) {
            return self.pick_neutral((x, y));
        }
        let seen = shown.0.min(shown.1) / recipe.mapping(camera.0, camera.1).zoom();
        let radius = f64::from(self.retouch.spot) / 100.0 * seen / camera.0.min(camera.1);
        let adjust = self.pressed((x, y), radius, &recipe);
        adjust.map_or_else(Vec::new, |adjust| self.adjust(adjust))
    }

    /// What a press at `(x, y)` on the camera picture does: red-eye fixes
    /// an eye, heal covers a blemish, clone first picks the part to copy
    /// and then covers a spot with it, and focal moves the circle kept in
    /// colour.
    fn pressed(&mut self, (x, y): (f64, f64), radius: f64, recipe: &Develop) -> Option<Adjust> {
        let spot = Spot::new(x, y, radius);
        match self.retouch.brush? {
            Brush::RedEye => spot.map(Adjust::AddRedEye),
            Brush::Heal => spot.map(|spot| Adjust::AddPatch(Patch::heal(spot))),
            Brush::Clone => {
                let Some(from) = self.retouch.source.take() else {
                    self.retouch.source = Point::new(x, y);
                    return None;
                };
                spot.map(|spot| Adjust::AddPatch(Patch::copy(spot, from)))
            }
            Brush::Focal => {
                let radius = recipe.effects.focal.map_or(FOCAL_SIZE, |spot| spot.parts()[2]);
                Spot::new(x, y, radius).map(|spot| Adjust::Effect(Effect::Focal(Some(spot))))
            }
            Brush::Crop | Brush::Radial | Brush::Graduated | Brush::Neutral => None,
        }
    }

    /// Asks for the photo's colour at `point` on the camera picture, to
    /// balance the white to; one press, and the brush is put down.
    fn pick_neutral(&mut self, point: (f64, f64)) -> Vec<Cmd> {
        self.retouch.brush = None;
        let entry = self.current().and_then(|at| self.catalog.get(at));
        let (Some(root), Some(entry)) = (self.root.clone(), entry) else { return Vec::new() };
        vec![Cmd::Sample { root, path: entry.path().to_path_buf(), point }]
    }

    /// Balances the white of the photo still shown to the colour picked on
    /// it, or says why it cannot.
    pub(super) fn balance(&mut self, path: &Path, colour: Option<[f64; 3]>) -> Vec<Cmd> {
        let entry = self.current().and_then(|at| self.catalog.get(at));
        if entry.is_none_or(|entry| entry.path() != path) {
            return Vec::new();
        }
        let Some(neutral) = colour.and_then(Neutral::picked) else {
            self.notice = Some(
                "That part is too dark or too bright to balance the colours to. Pick a grey or \
                    white part with some light in it."
                    .to_owned(),
            );
            return Vec::new();
        };
        self.adjust(Adjust::Neutral(Some(neutral)))
    }

    /// A drag with the radial or graduated brush adds a local adjustment
    /// and shows its sliders.
    pub(super) fn drawn(
        &mut self,
        from: (f64, f64),
        to: (f64, f64),
        shown: (f64, f64),
    ) -> Vec<Cmd> {
        let Some(recipe) = self.current_develop() else { return Vec::new() };
        let camera = camera(&recipe, shown);
        let (start, end) = (recipe.source_point(from, camera), recipe.source_point(to, camera));
        let area = match self.retouch.brush {
            Some(Brush::Radial) => {
                let reach = ((end.0 - start.0) * camera.0).hypot((end.1 - start.1) * camera.1);
                let radius = (reach / camera.0.min(camera.1)).min(1.0);
                Spot::new(start.0, start.1, radius)
                    .map(|spot| Area::Radial { spot, outside: false })
            }
            Some(Brush::Graduated) => {
                let point = |(x, y): (f64, f64)| Point::new(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
                point(start).zip(point(end)).map(|(from, to)| Area::Graduated { from, to })
            }
            _ => None,
        };
        let Some(area) = area.filter(|_| start != end) else { return Vec::new() };
        self.retouch.chosen = Some(recipe.local.len());
        self.adjust(Adjust::AddLocal(Local::new(area)))
    }
}
