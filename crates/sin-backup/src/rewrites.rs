//! Files this app wrote details into, in an earlier version, since a backup last compared them.
//!
//! They keep their times and often their size, so only comparing them tells
//! that they changed. The backup keeps how far through each computer's
//! record of them it has come.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use sin_engine::Written;

use crate::{OWN_FOLDER, Plan, Summary};

#[derive(Default)]
pub(crate) struct Rewrites {
    files: HashSet<String>,
    /// Where the backup keeps how far it has come, and how far this is.
    reached: Option<(PathBuf, usize)>,
}

impl Rewrites {
    /// Those not yet compared with this backup.
    pub(crate) fn load(plan: Plan<'_>) -> Self {
        let written = plan.scans.map(Written::load).unwrap_or_default();
        if written.files().is_empty() {
            return Self::default();
        }
        let kept = plan.backup.join(OWN_FOLDER).join("compared").join(written.id());
        let before = fs::read_to_string(&kept).ok().and_then(|text| text.trim().parse().ok());
        let files = written.files().iter().skip(before.unwrap_or(0)).cloned().collect();
        Self { files, reached: Some((kept, written.files().len())) }
    }

    /// Whether the library's file here is one of these.
    pub(crate) fn holds(&self, file: &Path) -> bool {
        self.files.contains(&Written::named(file))
    }

    /// How to back up one file: compared by hash if it is one of these.
    pub(crate) fn plan<'a>(&self, plan: Plan<'a>, relative: &Path) -> Plan<'a> {
        let is_one = self.holds(&plan.library.join(relative));
        Plan { deep: plan.deep || is_one, ..plan }
    }

    /// Notes that all of them were compared, if the backup did all it was
    /// to. If that cannot be kept, they are compared again next time, which
    /// only takes longer.
    pub(crate) fn compared(&self, summary: &Summary) {
        if summary.stopped || !summary.failed.is_empty() {
            return;
        }
        let Some((kept, count)) = &self.reached else { return };
        if let Some(folder) = kept.parent() {
            drop(fs::create_dir_all(folder));
        }
        drop(fs::write(kept, count.to_string()));
    }
}
