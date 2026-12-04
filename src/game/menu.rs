//! Vertical menus (§1 "Menus", §12): Title, Pause, Game Over, Victory.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuKind {
    Title,
    Pause,
    GameOver,
    Victory,
    Shop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuItem {
    Start,
    /// Shows `Game.volume` as a 0–10 bar; Left/Right adjust it.
    Volume,
    /// "EFFECTS: FULL / REDUCED" (`Game.effects_reduced`).
    Effects,
    Quit,
    Resume,
    RestartRun,
    QuitToTitle,
    Retry,
    Title,
}

impl MenuItem {
    /// Destructive entries ask NO/YES first.
    pub fn needs_confirm(self) -> bool {
        matches!(self, MenuItem::RestartRun | MenuItem::QuitToTitle)
    }
}

/// A NO/YES prompt over a destructive item; `yes` is the highlighted
/// answer (starts false = NO).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmPrompt {
    pub item: MenuItem,
    pub yes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuView {
    pub kind: MenuKind,
    pub items: Vec<MenuItem>,
    pub cursor: u8,
    pub confirm_prompt: Option<ConfirmPrompt>,
}

impl MenuView {
    pub fn new(kind: MenuKind) -> Self {
        let items = match kind {
            MenuKind::Title => vec![
                MenuItem::Start,
                MenuItem::Volume,
                MenuItem::Effects,
                MenuItem::Quit,
            ],
            MenuKind::Pause => vec![
                MenuItem::Resume,
                MenuItem::Volume,
                MenuItem::Effects,
                MenuItem::RestartRun,
                MenuItem::QuitToTitle,
            ],
            MenuKind::GameOver => vec![MenuItem::Retry, MenuItem::Title],
            MenuKind::Victory => vec![MenuItem::Title],
            MenuKind::Shop => Vec::new(),
        };
        Self {
            kind,
            items,
            cursor: 0,
            confirm_prompt: None,
        }
    }

    pub fn selected(&self) -> Option<MenuItem> {
        self.items.get(self.cursor as usize).copied()
    }
}
