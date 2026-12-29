//! Where commands apply, and which can be in each other's way.

/// Where a command applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// Over menus and dialogs too.
    Everywhere,
    Window,
    /// The library, in the grid and the viewer alike.
    Photos,
    /// What also works while sorting through photos.
    Marks,
    Zoom,
    Grid,
    /// Moving over the grid: with Shift a run is chosen, with Ctrl nothing
    /// is, and with both the run is added to what was chosen.
    Moves,
    Viewer,
    /// Editing with a tool in hand.
    Hand,
    Video,
    Sorting,
    Map,
    Review,
}

impl Place {
    /// Whether it goes before the others while it applies, and so may use
    /// their keys for things of its own.
    const fn is_apart(self) -> bool {
        matches!(self, Self::Hand | Self::Video | Self::Sorting)
    }

    /// Whether commands of both places can answer at the same time.
    fn meets(self, other: Self) -> bool {
        let grid = |place: Self| matches!(place, Self::Grid | Self::Moves);
        let photo = |place: Self| matches!(place, Self::Viewer | Self::Zoom);
        let page = |place: Self| matches!(place, Self::Map | Self::Review);
        let window = |place: Self| matches!(place, Self::Window | Self::Everywhere);
        let apart = |a: Self, b: Self| (grid(a) && photo(b)) || (page(a) && !window(b));
        !apart(self, other) && !apart(other, self)
    }

    /// Whether two commands with one key would be in each other's way.
    pub(crate) fn clashes(self, other: Self) -> bool {
        self == other || (!self.is_apart() && !other.is_apart() && self.meets(other))
    }

    /// Whether holding the key does it again and again.
    pub(crate) const fn repeats(self) -> bool {
        matches!(self, Self::Moves | Self::Viewer | Self::Zoom | Self::Map)
    }

    /// Whether the finder offers it whatever is on screen.
    pub(super) const fn is_offered(self) -> bool {
        matches!(self, Self::Everywhere | Self::Window | Self::Photos | Self::Marks | Self::Grid)
    }
}
