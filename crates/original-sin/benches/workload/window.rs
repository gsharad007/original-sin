//! The whole app used without a window: a library opened, scrolled,
//! searched and its photos viewed.

use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, TouchPhase, pos2, vec2,
};
use egui_kittest::Harness;
use original_sin::shell::Shell;

use super::samples::write_library;
use super::{Bench, Done};

const PHOTOS: u64 = 6_000;
/// How long the app is given to read the library.
const PATIENCE: usize = 2_000;

/// The app keeps thumbnails below `XDG_DATA_HOME`, so it is used only where
/// that names a folder below the system's temporary one, never the user's
/// own.
pub(super) fn run(bench: &Bench) -> Done {
    let tasks = ["window idle", "window scrolled", "window searched", "window viewed"];
    let home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let is_spare = home.is_some_and(|home| home.starts_with(std::env::temp_dir()));
    if !is_spare || !bench.wants_any(&tasks) {
        return Ok(());
    }
    let library = tempfile::tempdir()?;
    write_library(library.path(), PHOTOS)?;
    let mut window = opened(library.path());
    bench.time("window idle", || drawn(&mut window))?;
    bench.time("window scrolled", || scrolled(&mut window))?;
    bench.time("window searched", || searched(&mut window))?;
    bench.time("window viewed", || viewed(&mut window))
}

fn opened(library: &Path) -> Harness<'static, Shell> {
    let given = Some(library.to_path_buf());
    let mut window = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .with_max_steps(4)
        .build_eframe(|cc| Shell::new(cc, given));
    for _ in 0..PATIENCE {
        window.step();
        std::thread::sleep(Duration::from_millis(2));
    }
    window
}

/// A frame, with the triangles the graphics card is handed.
fn drawn(window: &mut Harness<'_, Shell>) -> usize {
    window.step();
    let shapes = window.output().shapes.clone();
    window.ctx.tessellate(shapes, window.ctx.pixels_per_point()).len()
}

fn scrolled(window: &mut Harness<'_, Shell>) -> usize {
    window.event(Event::PointerMoved(pos2(900.0, 600.0)));
    window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, -240.0),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    drawn(window)
}

fn searched(window: &mut Harness<'_, Shell>) -> usize {
    window.key_press_modifiers(Modifiers::COMMAND, Key::F);
    window.event(Event::Text("beach".to_owned()));
    let drew = drawn(window);
    window.key_press(Key::Escape);
    drew + drawn(window)
}

fn viewed(window: &mut Harness<'_, Shell>) -> usize {
    window.key_press(Key::Enter);
    let drew = drawn(window);
    window.key_press(Key::ArrowRight);
    let next = drawn(window);
    window.key_press(Key::Escape);
    drew + next + drawn(window)
}
