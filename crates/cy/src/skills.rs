//! What the player is trained in, and what training buys.

/// The share of a gun's kick and reload time each rank takes off.
const EASE: f32 = 0.15;

pub const PISTOLS: usize = 0;

/// The ranks of a skill, the least first.
pub const RANKS: [&str; 4] = ["Untrained", "Trained", "Advanced", "Master"];

pub const RIFLES: usize = 1;

pub static SKILLS: [Skill; 2] = [
    Skill {
        name: "Pistols",
        about: "Handguns, the service pistol first among them. Training steadies the hand against the kick and quickens the change of a clip.",
    },
    Skill {
        name: "Rifles",
        about: "Carbines and rifles, held in both hands. Training keeps the muzzle down through a burst and quickens the reload.",
    },
];

pub struct Skill {
    pub name: &'static str,
    pub about: &'static str,
}

/// The player's rank in each skill, and the points left to raise them with.
pub struct Training {
    pub ranks: [u8; SKILLS.len()],
    pub points: u8,
}

impl Default for Training {
    fn default() -> Training {
        Training {
            ranks: [1, 0],
            points: 3,
        }
    }
}

impl Training {
    /// The points the next rank of `skill` costs, unless it is mastered.
    pub fn cost(&self, skill: usize) -> Option<u8> {
        let rank = self.ranks[skill];
        ((rank as usize) < RANKS.len() - 1).then_some(rank + 1)
    }

    /// Raise `skill` a rank, if the points are there.
    pub fn raise(&mut self, skill: usize) {
        if let Some(cost) = self.cost(skill).filter(|&cost| cost <= self.points) {
            self.points -= cost;
            self.ranks[skill] += 1;
        }
    }

    /// The share of a gun's kick and reload time left at this rank of
    /// `skill`.
    pub fn ease(&self, skill: usize) -> f32 {
        1.0 - EASE * self.ranks[skill] as f32
    }
}
