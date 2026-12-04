//! Spawn scheduling and edge warnings (§9). Legacy v1 scheduler until
//! §15 step 9.

use crate::levels::{Edge, EnemyKind, EntryPattern, LevelScript};

/// A chevron shown at an entry point before enemies arrive (§7.3 rule 3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeWarning {
    pub edge: Edge,
    /// x for Top/Bottom, y for Left/Right.
    pub offset: f32,
    pub ticks_left: u16,
    pub duration: u16,
    pub kind: EnemyKind,
}

pub struct Scheduler {
    pub script: LevelScript,
    next_index: usize,
}

const SPAWN_Y: f32 = -60.0;
const CENTER_X: f32 = super::PLAYFIELD_WIDTH / 2.0;

fn layout(pattern: EntryPattern, count: u32, spacing: f32) -> Vec<(f32, f32)> {
    let n = count as usize;
    (0..n)
        .map(|i| {
            let c = i as f32 - (n as f32 - 1.0) / 2.0;
            match pattern {
                EntryPattern::Line => (CENTER_X + c * spacing, SPAWN_Y),
                EntryPattern::Column => (CENTER_X, SPAWN_Y - i as f32 * spacing),
                EntryPattern::V => (CENTER_X + c * spacing, SPAWN_Y - c.abs() * spacing),
            }
        })
        .collect()
}

impl Scheduler {
    pub fn new(script: LevelScript) -> Self {
        Self {
            script,
            next_index: 0,
        }
    }

    /// Every `(kind, x, y)` whose trigger `scroll_y` has been reached.
    pub fn due(&mut self, scroll_y: f32) -> Vec<(EnemyKind, f32, f32)> {
        let mut out = Vec::new();
        while let Some((trigger, wave)) = self.script.waves.get(self.next_index) {
            if *trigger > scroll_y {
                break;
            }
            for (x, y) in layout(wave.pattern, wave.count, wave.spacing) {
                out.push((wave.enemy, x, y));
            }
            self.next_index += 1;
        }
        out
    }

    pub fn is_done(&self) -> bool {
        self.next_index >= self.script.waves.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::levels;

    #[test]
    fn spawns_never_happen_before_their_trigger() {
        let mut s = Scheduler::new(levels::level(1).unwrap());
        assert!(s.due(299.0).is_empty());
        assert_eq!(s.due(300.0).len(), 5);
        assert!(!s.is_done());
        s.due(1e9);
        assert!(s.is_done());
    }
}
