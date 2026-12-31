//! What is on the screen but not told to a screen reader, and what is marked
//! as picked.

use egui::Color32;
use egui::accesskit::{Role, Toggled};
use egui::epaint::Shape;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::State;

/// The words drawn, each run of them with its colour.
pub(super) fn words(harness: &Harness<'static, State>) -> Vec<(String, Color32)> {
    let shapes = harness.output().shapes.iter().flat_map(|clipped| match &clipped.shape {
        Shape::Vec(shapes) => shapes.iter().collect(),
        shape => vec![shape],
    });
    let texts = shapes.filter_map(|shape| match shape {
        Shape::Text(text) => {
            let format = text.galley.job.sections.first()?.format.color;
            let colour = if format == Color32::PLACEHOLDER { text.fallback_color } else { format };
            Some((text.galley.text().to_owned(), colour))
        }
        _ => None,
    });
    texts.collect()
}

/// The names of what is picked, among what has this role.
pub(super) fn marked(harness: &Harness<'static, State>, role: Role) -> Vec<String> {
    let nodes = harness.query_all_by_role(role);
    let picked = nodes.filter(|node| node.accesskit_node().toggled() == Some(Toggled::True));
    picked.filter_map(|node| node.accesskit_node().label()).collect()
}
