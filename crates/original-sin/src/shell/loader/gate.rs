//! A gate before work that must not run while the app exits: shutting it
//! waits for those inside, and lets no one in again.

use std::sync::{PoisonError, RwLock, RwLockReadGuard};

#[derive(Default)]
pub(super) struct Gate {
    shut: RwLock<bool>,
}

impl Gate {
    /// Goes in for as long as what is given is kept; `None` once shut.
    pub(super) fn enter(&self) -> Option<RwLockReadGuard<'_, bool>> {
        let inside = self.shut.read().unwrap_or_else(PoisonError::into_inner);
        (!*inside).then_some(inside)
    }

    /// Shuts the gate once all inside have left.
    pub(super) fn shut(&self) {
        *self.shut.write().unwrap_or_else(PoisonError::into_inner) = true;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::*;

    #[test]
    fn shutting_waits_for_those_inside_and_lets_no_one_in_again() {
        let (gate, left) = (Gate::default(), AtomicBool::new(false));
        let (entered, inside) = channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let pass = gate.enter().expect("open");
                entered.send(()).expect("heard");
                std::thread::sleep(Duration::from_millis(30));
                left.store(true, Ordering::SeqCst);
                drop(pass);
            });
            inside.recv().expect("inside");
            gate.shut();
            assert!(left.load(Ordering::SeqCst), "shut only once it had left");
        });
        assert!(gate.enter().is_none());
    }
}
