//! The item catalogue; each row is also a point class a map places by name.

use crate::skills::{PISTOLS, RIFLES};
use crate::weapon::{PISTOL_SWAP, RIFLE_SWAP, Recoil, Swap};

pub static ITEMS: [ItemDef; 4] = [
    ItemDef {
        class: "weapon_pistol",
        name: "9mm pistol",
        about: "A polymer-framed service pistol, worn at the edges. Common as rain in this city, and as easy to lose.",
        model: "pistol",
        size: (2, 2),
        view: (0.0, 0.0),
        most: 1,
        gun: Some(Gun {
            rounds: 12,
            clip: "ammo_9mm",
            shot: "pistol_shot",
            pace: 0.16,
            auto: false,
            skill: PISTOLS,
            recoil: Recoil {
                climb: 5.0,
                wander: 1.2,
                stray: 0.6,
            },
            scope: None,
            swap: &PISTOL_SWAP,
            slide: Some("pistol_slide"),
        }),
    },
    ItemDef {
        class: "ammo_9mm",
        name: "9mm clip",
        about: "Twelve rounds in a steel magazine. Fits the service pistol.",
        model: "clip",
        size: (1, 1),
        view: (0.0, 0.0),
        most: 6,
        gun: None,
    },
    ItemDef {
        class: "weapon_rifle",
        name: "Tactical rifle",
        about: "A short black carbine with a foregrip, built for stairwells and corridors. Somebody will be missing it.",
        model: "rifle",
        size: (4, 2),
        view: (0.0, 0.0),
        most: 1,
        gun: Some(Gun {
            rounds: 30,
            clip: "ammo_556",
            shot: "rifle_shot",
            pace: 0.1,
            auto: true,
            skill: RIFLES,
            recoil: Recoil {
                climb: 7.0,
                wander: 2.5,
                stray: 1.0,
            },
            scope: Some(4.0),
            swap: &RIFLE_SWAP,
            slide: None,
        }),
    },
    ItemDef {
        class: "ammo_556",
        name: "5.56 magazine",
        about: "Thirty rounds in a polymer box magazine. Fits the tactical rifle.",
        model: "magazine",
        size: (1, 2),
        view: (0.0, 0.0),
        most: 4,
        gun: None,
    },
];

/// What makes an item a gun.
pub struct Gun {
    /// The rounds its magazine holds.
    pub rounds: u16,
    /// The class of the clip that fills it.
    pub clip: &'static str,
    /// The sound of a shot.
    pub shot: &'static str,
    /// The least time between its shots, in seconds, and whether it goes on
    /// firing while the trigger is held.
    pub pace: f32,
    pub auto: bool,
    /// The skill that handles it, of `SKILLS`.
    pub skill: usize,
    pub recoil: Recoil,
    /// How many times its scope enlarges the view, if it has one.
    pub scope: Option<f32>,
    pub swap: &'static Swap,
    /// The model of its slide, thrown back by each shot, if one is seen.
    pub slide: Option<&'static str>,
}

pub struct ItemDef {
    /// The point class a map places it as.
    pub class: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub model: &'static str,
    /// The cells it takes in the inventory, across and down.
    pub size: (u8, u8),
    /// How its icon shows it: degrees turned about +Z, then tipped toward
    /// the eye.
    pub view: (f32, f32),
    /// How many of it one inventory spot holds.
    pub most: u16,
    pub gun: Option<Gun>,
}

impl ItemDef {
    /// The models it is drawn from, all about one origin: its own, a gun's
    /// slide, and with `clip` the clip in it.
    pub fn parts(&self, clip: bool) -> impl Iterator<Item = &'static str> {
        let gun = self.gun.as_ref();
        let clip = gun.filter(|_| clip).and_then(|gun| item(gun.clip));
        let clip = clip.map(|clip| clip.model);
        let parts = [Some(self.model), gun.and_then(|gun| gun.slide), clip];
        parts.into_iter().flatten()
    }
}

pub fn item(class: &str) -> Option<&'static ItemDef> {
    ITEMS.iter().find(|def| def.class == class)
}
