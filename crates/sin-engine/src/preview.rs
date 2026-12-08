use std::io;
use std::path::Path;

use sin_core::Roots;

use crate::source::Opener;

pub fn read_takeout_file(roots: &Roots, relative: &Path) -> io::Result<Vec<u8>> {
    Opener::default().read_all(roots.takeout().path(), relative)
}
