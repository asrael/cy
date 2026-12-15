#[cfg(test)]
mod fgd;

mod hud;
mod inventory;
mod items;
mod skills;
mod weapon;

use std::f32::consts::FRAC_PI_3;
use std::ops::Range;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use pxl8::assets::Assets;
use pxl8::camera::Camera;
use pxl8::collision::{Brush, trace_box};
use pxl8::console::{Console, LogLevel};
use pxl8::map::{MapEntity, player_start};
use pxl8::math::{Vec2, Vec3, smoothstep};
use pxl8::movement::{Cmd, MoveParams, Player, fly, move_player};
use pxl8::music::Music;
use pxl8::noise::{hash, unit};
use pxl8::pak::{Pak, PakModel, PropValue, SKIN_PREFIX};
use pxl8::palette::{Cycle, Palette};
use pxl8::raster::{PixelLight, Texture};
use pxl8::shell::{self, Button, Cursor, Key, Timings};
use pxl8::sky::{Night, Stars, Stop, daylight};
use pxl8::synth::player::{AudioCmd, Snapshot, heard};
use pxl8::ui::Picture;
use pxl8_editor::{Editor, Has, Host, command, edit, help, input};
use pxl8_fps::arm::{Arm, Fist, Gesture};
use pxl8_fps::{ViewFeel, clear_ahead};
use pxl8_world::body::{Body, play};
use pxl8_world::brushwork::Builder;
use pxl8_world::day::Day;
use pxl8_world::door::{Swing, USE_REACH, Used, use_door};
use pxl8_world::entity::{
    CLIP, Class, Classname, Component, FACING, FILL, KeyKind, LOCK, MODEL, NPC, POINT_LIGHT,
    Registry, SLIDING, Shape, key, text_key,
};
use pxl8_world::impostor::{Shades, icon};
use pxl8_world::level::{Level, Source, sweep_box};
use pxl8_world::light::{DIE, Flicker, Light, PointLight, Shine, lit_by};
use pxl8_world::prop::{Outfit, Point, Spawned};
use pxl8_world::render::{Renderer, View};
use pxl8_world::skyline::Skyline;
use pxl8_world::solid::{Openable, Solid, posed, relight_smooth};
use pxl8_world::{Entity, World};

use crate::hud::{CELL, FULL_HEALTH, Hud, Tab};
use crate::inventory::{Inventory, Stack};
use crate::items::{ITEMS, ItemDef, item};
use crate::skills::Training;
use crate::weapon::{
    AIM_SECS, AIMED, BODY, CALM, DIP, FETCH, FIST, FLASH_HALF, FLASH_LIGHT, FLASH_REACH,
    FLASH_SECS, HOLES, Hole, KICK_BACK, KICK_TIP, Pickup, RELOAD_SECS, RELOAD_SOUNDS, ROOM,
    SHOT_REACH, SPARK_HALF, SPARK_SECS, SWING, THROW_SECS, aimed, flash, kick, lay, lens, lens_box,
    lying, slid,
};

/// How dark what is in hand falls against the eye at a scope, the reach at
/// which it starts to clear and the further reach over which it does.
const BLUR: (f32, f32, f32) = (0.3, 4.0, 10.0);

const COMPONENTS: &[&Component] =
    &[&CLIP, &FACING, &FILL, &GUN, &LOCK, &MODEL, &POINT_LIGHT, &SLIDING];

/// What the Entities tab names on an entity.
const COMPONENT_NAMES: &[(&str, Has)] = &[
    ("Solid", |e| e.has::<Solid>()),
    ("Body", |e| e.has::<Body>()),
    ("Openable", |e| e.has::<Openable>()),
    ("Light", |e| e.has::<Light>()),
    ("Flicker", |e| e.has::<Flicker>()),
    ("Pickup", |e| e.has::<Pickup>()),
];

/// The angle, in degrees, past which two faces of a prop meet at a hard
/// edge; under it light runs smoothly across them.
const CREASE: f32 = 40.0;

/// Half the room a dropped item needs.
const DROP_HALF: Vec3 = Vec3::splat(4.0);

/// How far ahead a dropped item lands.
const DROP_REACH: f32 = 40.0;

/// Below this much daylight the night lamps burn.
const DUSK: f32 = 0.35;

/// How far off a sound in the world is heard at all.
const EARSHOT: f32 = 768.0;

/// The health a landing costs for each unit a second over the safe speed.
const FALL_HURT: f32 = 0.12;

/// How strongly light spills round what glows, by night and at noon.
const GLOW: (f32, f32) = (1.8, 0.7);

const GUN: Component = Component {
    name: "Gun",
    keys: &[key("empty", KeyKind::Flag, "0", "Lies with no clip in it")],
};

/// The height of the internal frame a game starts at; the shell resizes it to
/// the display's aspect.
const IH: usize = 540;

/// The width of the internal frame a game starts at; the shell resizes it to
/// the display's aspect.
const IW: usize = 960;

/// How near a lamp sight may stop and still have reached it: the lamp's own
/// housing stands round its light.
const LAMP_BODY: f32 = 24.0;

pub const MAP_NAME: &str = "scenes/start.map";

/// The night over a city: few stars, none of them colored or pointed.
const NIGHT: Night = Night {
    faint: 900,
    lit: 40,
    band: false,
    ..Night::PLAIN
};

/// What names a glowing texture's unlit twin: faces painted `emitter` wear
/// `emitter_off` while the night lamps are out.
const OFF: &str = "_off";

/// The classes this game's maps spawn.
static REGISTRY: LazyLock<Registry> = LazyLock::new(|| Registry {
    components: COMPONENTS,
    classes: vec![
        Class {
            name: "func_door",
            shape: Shape::Brush,
            description: "Sliding brush door; leaves that touch when shut open as one.",
            bases: &[&SLIDING, &LOCK],
            model: None,
        },
        Class {
            name: "prop_static",
            shape: Shape::Point,
            description: "A model standing in the world.",
            bases: &[&MODEL, &FACING],
            model: None,
        },
        NPC,
        Class {
            name: "weapon_pistol",
            shape: Shape::Point,
            description: "A 9mm pistol lying on its side, to be picked up.",
            bases: &[&FACING, &GUN],
            model: Some("pistol"),
        },
        Class {
            name: "ammo_9mm",
            shape: Shape::Point,
            description: "A clip for the 9mm pistol, to be picked up.",
            bases: &[&FACING],
            model: Some("clip"),
        },
        Class {
            name: "weapon_rifle",
            shape: Shape::Point,
            description: "A tactical rifle lying on its side, to be picked up.",
            bases: &[&FACING, &GUN],
            model: Some("rifle"),
        },
        Class {
            name: "ammo_556",
            shape: Shape::Point,
            description: "A magazine for the tactical rifle, to be picked up.",
            bases: &[&FACING],
            model: Some("magazine"),
        },
        Class {
            name: "light",
            shape: Shape::Point,
            description: "A steady light.",
            bases: &[&POINT_LIGHT, &FILL],
            model: None,
        },
        Class {
            name: "light_flicker",
            shape: Shape::Point,
            description: "A light that flickers a little.",
            bases: &[&POINT_LIGHT, &FILL],
            model: None,
        },
        Class {
            name: "light_night",
            shape: Shape::Point,
            description: "A lamp that comes on at dusk and dies at dawn.",
            bases: &[&POINT_LIGHT, &FILL],
            model: None,
        },
        Class {
            name: "light_neon",
            shape: Shape::Point,
            description: "A steady light that comes on at dusk and goes out at dawn.",
            bases: &[&POINT_LIGHT, &FILL],
            model: None,
        },
    ],
});

/// A landing faster than this hurts, in units a second.
const SAFE_FALL: f32 = 400.0;

/// Mouse-look sensitivity, radians per pixel of raw motion.
const SENS: f32 = 0.0022;

/// The sky's zenith and horizon at midnight, dawn, noon and dusk: a city's,
/// hazed by day and glowing at its edge by night.
const SKY: [Stop; 4] = [
    (0.00, 0x00060410, 0x002c1030),
    (0.25, 0x00283a5c, 0x00b86a5a),
    (0.50, 0x004a6c96, 0x00a4b0b4),
    (0.75, 0x00301c3a, 0x00b04a2a),
];

/// The hour the game begins at, as a share of the day: late afternoon, with
/// dusk a moment off.
const START_TIME: f32 = 0.72;

/// Texels every texture puts in each of a map's: all of cy's are painted at
/// twice the grain maps are laid in.
const TEXELS: f32 = 2.0;

/// Movement runs on a fixed 125 Hz tick, whatever the frame rate.
const TICK: f32 = 1.0 / 125.0;

/// How much the eye takes in from top to bottom, in radians.
const WIDE: f32 = FRAC_PI_3;

pub struct Game {
    renderer: Renderer,
    assets: Assets,
    /// The palette looked up per fragment: the pak's, its emissive ramps
    /// cycled.
    palette: Palette,
    cycle: Cycle,
    /// Whether textures with an unlit twin wear it now.
    unlit: bool,
    day: Day,
    stars: Stars,
    level: Level,
    /// The map being played, its text kept to tell an art-only pak from a
    /// new level.
    map: Source,
    /// Where the map starts the player, and facing which way.
    start: (Vec3, f32),
    player: Player,
    params: MoveParams,
    /// How the eye rides the body: bob, stairs, crouch and landings.
    feel: ViewFeel,
    /// What the player carries, and which of it is in hand.
    inventory: Inventory,
    hand: Option<(u32, Arm)>,
    /// Whether it is held in both hands, and how far ahead of the hold its
    /// muzzle lies.
    both: bool,
    lead: f32,
    /// Its slide and the clip in it, models of their own held as it is;
    /// whether the clip is in, and whether its reload began with none.
    slide: Option<Arm>,
    clip: Option<Arm>,
    loaded: bool,
    bare: bool,
    /// The other hand while it changes a clip, and once it is off the gun
    /// whether its clip shows.
    off: Option<(Arm, Option<bool>)>,
    /// Whether the trigger is held, and whether a pull of it waits on the
    /// gun's pace.
    trigger: bool,
    pull: bool,
    /// Seconds since the last shot, and the seconds a reload has left.
    since_shot: f32,
    reload: f32,
    /// The shots' worth of recoil built up, the shots in the burst that
    /// built it, and where it has the aim thrown, right and up.
    heat: f32,
    burst: u32,
    thrown: Vec2,
    /// Whether the eye is at the scope of the gun in hand.
    scoped: bool,
    aim: f32,
    training: Training,
    health: f32,
    /// The pickup the eye is on, in reach.
    target: Option<Target>,
    hud: Hud,
    /// Every catalogue item's picture, in catalogue order.
    icons: Vec<Picture>,
    noclip: bool,
    /// Wall-clock seconds not yet spent on ticks, and since the game began.
    acc: f32,
    elapsed: f32,
    held: Held,
    /// Whether `use` was down last frame: it works once a press.
    used: bool,
    /// Whether the cursor is captured for mouse-look.
    locked: bool,
    console: Console,
    editor: Editor<()>,
    music: Music,
    /// Sounds for the audio thread, not yet taken.
    sounds: Vec<AudioCmd>,
    /// The marks shots have left, newest first.
    holes: Vec<Hole>,
    /// Where the last shot struck sparks.
    struck: Option<Vec3>,
    wants_quit: bool,
}

impl Game {
    pub fn from_pak(pak: &Pak) -> Result<Self, String> {
        let (map, entities) = Source::open(pak, &REGISTRY, MAP_NAME)?;
        let assets = Assets::from_pak(pak).dense(TEXELS);
        let mut game = Game {
            renderer: Renderer::new(IW, IH),
            palette: Palette {
                rgb: assets.palette.rgb,
            },
            assets,
            cycle: Cycle::default(),
            unlit: false,
            day: Day::default(),
            stars: Stars::new(1, &NIGHT),
            level: Level::default(),
            map,
            start: (Vec3::ZERO, 0.0),
            player: Player::default(),
            params: walk_params(),
            feel: ViewFeel::default(),
            inventory: Inventory::default(),
            hand: None,
            both: false,
            lead: 0.0,
            slide: None,
            clip: None,
            loaded: false,
            bare: false,
            off: None,
            trigger: false,
            pull: false,
            since_shot: 1.0,
            reload: 0.0,
            heat: 0.0,
            burst: 0,
            thrown: Vec2::ZERO,
            scoped: false,
            aim: 0.0,
            training: Training::default(),
            health: FULL_HEALTH,
            target: None,
            hud: Hud::default(),
            icons: Vec::new(),
            noclip: false,
            acc: 0.0,
            elapsed: 0.0,
            held: Held::default(),
            used: false,
            locked: true,
            console: Console::default(),
            editor: Editor::default(),
            music: Music::from_pak(pak),
            sounds: Vec::new(),
            holes: Vec::new(),
            struck: None,
            wants_quit: false,
        };
        // The frame at the display's own rows, and each pixel rastered once.
        game.renderer.hd = true;
        game.renderer.set_supersample(1);
        (game.day.time, game.day.colors) = (START_TIME, &SKY);
        game.set_world(&entities);
        game.respawn();
        Ok(game)
    }

    /// Take a newly published pak into the running game; a map that will not
    /// parse leaves the world as it stands.
    pub fn apply_pak(&mut self, pak: &Pak) {
        self.music.apply_pak(pak);
        let unlit = self.unlit;
        self.dress(false);
        let changed = self.assets.apply(pak);
        self.dress(unlit);
        match self.map.reload(pak, &REGISTRY, changed.rebind) {
            Ok(Some(entities)) => {
                self.set_world(&entities);
                self.log(LogLevel::Info, format!("{}: reloaded", self.map.name));
            }
            // The map stands, but its skyline may have been repainted.
            Ok(None) if !changed.textures.is_empty() => {
                let textures = &self.assets.textures;
                let named = |name: &String| textures.iter().position(|(n, _)| n == name);
                if let Some(skyline) = &mut self.renderer.skyline
                    && changed.textures.iter().filter_map(named).any(|tex| skyline.shows(tex))
                {
                    skyline.fit(textures, &self.assets.palette);
                }
            }
            Ok(None) => {}
            Err(e) => self.log(LogLevel::Error, e),
        }
    }

    /// Build the level `entities` describe and find where it starts the
    /// player.
    fn set_world(&mut self, entities: &[MapEntity]) {
        self.day.relight();
        let rig = self.day.rig();
        let (textures, models) = (&self.assets.textures, &self.assets.models);
        let (level, said) = Level::build(&REGISTRY, entities, textures, models, &rig, &mut Things);
        self.level = level;
        // The far city the map stands in, if it names one.
        let (skyline, unseen) = match Skyline::from_map(entities, textures, &self.assets.palette) {
            Ok(skyline) => (skyline, None),
            Err(said) => (None, Some(said)),
        };
        self.renderer.skyline = skyline;
        (self.inventory, self.hand, self.target) = (Inventory::default(), None, None);
        self.holes.clear();
        self.icons = icons(models, textures, &self.assets.palette);
        self.level.shine(&rig);
        let (start, complaints) = player_start(entities);
        self.start = start.unwrap_or_else(|| (self.level.brushwork.open_spot(&self.params), 0.0));
        for line in said.into_iter().chain(complaints).chain(unseen) {
            self.log(LogLevel::Warn, line);
        }
    }

    fn respawn(&mut self) {
        let (origin, yaw) = self.start;
        self.player = Player {
            origin,
            yaw,
            ..Player::default()
        };
        self.health = FULL_HEALTH;
    }

    /// Put a line up on the HUD, and in the console.
    fn say(&mut self, line: impl Into<String>) {
        let line = line.into();
        self.log(LogLevel::Info, line.clone());
        self.hud.note(line);
    }

    fn log(&mut self, level: LogLevel, msg: impl Into<String>) {
        self.console.log(level, msg)
    }

    /// Every brush a move from `from` to `to` could meet.
    fn worlds(&self, from: Vec3, to: Vec3) -> Vec<&[Brush]> {
        let mut worlds = Vec::new();
        let reach = sweep_box(&self.params, from, to);
        (self.level).touching(&self.params, (from, to), reach, false, &mut worlds);
        worlds
    }

    /// Advance the game by `dt` wall-clock seconds, movement in fixed ticks.
    pub fn sim(&mut self, dt: f32) {
        let capped = dt.min(0.1);
        self.elapsed += dt;
        self.editor.note_frame(dt);
        self.console.tick(self.elapsed);
        self.day.step(dt);
        if self.day.stale() {
            self.relight();
        }
        self.burn_lamps(dt);
        play(&mut self.level.world, &self.day.rig(), capped);
        self.level.note_doors();
        edit::fall(self, capped);
        (self.cycle).apply(&self.assets.palette, &mut self.palette, self.elapsed);
        self.hud.tick(dt);
        self.since_shot += capped;
        let spent = |left: f32| 1.0 - left / RELOAD_SECS;
        let gun = self.in_hand().and_then(|stack| stack.def.gun.as_ref());
        let ease = gun.map_or(1.0, |gun| self.training.ease(gun.skill));
        let was = spent(self.reload);
        self.reload = (self.reload - capped / ease).max(0.0);
        let (from, to) = gun.map_or((0.0, 0.0), |gun| gun.swap.skips(self.bare));
        if (from..to).contains(&spent(self.reload)) {
            self.reload = RELOAD_SECS * (1.0 - to);
        }
        for (at, name) in RELOAD_SOUNDS {
            if was < at && at <= spent(self.reload) && (at > FETCH.1 || !self.bare) {
                self.sound(name);
            }
        }
        let scope = gun.is_some_and(|gun| gun.scope.is_some());
        let up = scope && self.scoped && self.reload == 0.0;
        let by = if up { capped } else { -capped };
        self.aim = (self.aim + by / AIM_SECS).clamp(0.0, 1.0);
        self.heat = (self.heat - (CALM + self.heat) * capped).max(0.0);
        if self.heat == 0.0 {
            self.burst = 0;
        }
        let to = gun.map(|gun| gun.recoil.thrown(self.heat, self.burst) * ease);
        let to = to.unwrap_or_default();
        let thrown = self.thrown + (to - self.thrown) * (1.0 - (-capped / THROW_SECS).exp());
        self.player.yaw -= thrown.x - self.thrown.x;
        self.player.pitch += thrown.y - self.thrown.y;
        self.thrown = thrown;
        self.target = self.aim();
        if self.held.use_ && !self.used {
            self.press_use();
        }
        self.used = self.held.use_;
        let loaded = self.in_hand().filter(|stack| stack.rounds > Some(0));
        let gun = loaded.and_then(|stack| stack.def.gun.as_ref());
        if self.pull || (self.trigger && gun.is_some_and(|gun| gun.auto)) {
            self.fire();
        }

        let held = self.held;
        let cmd = Cmd {
            forward: (held.fwd as i32 - held.back as i32) as f32,
            side: (held.right as i32 - held.left as i32) as f32,
            jump: held.jump,
            crouch: held.down,
        };
        self.acc += capped;
        while self.acc >= TICK {
            self.acc -= TICK;
            (self.level).tick_doors(&self.player, &self.params, TICK);
            let mut player = self.player;
            if self.noclip {
                let speed = self.params.max_speed * 2.0;
                fly(&mut player, &cmd, held.down, speed, TICK);
            } else {
                let worlds = self.worlds(player.origin, player.origin + player.velocity * TICK);
                let (was_air, fall_speed) = (!player.on_ground, (-player.velocity.z).max(0.0));
                move_player(&mut player, &cmd, &worlds, &self.params, TICK);
                (self.feel).tick(&player, &self.params, was_air, fall_speed, TICK);
                if was_air && player.on_ground {
                    self.health -= (fall_speed - SAFE_FALL).max(0.0) * FALL_HURT;
                }
            }
            self.player = player;
        }
        if self.health <= 0.0 {
            self.say("You died.");
            self.respawn();
        }
        let rig = self.day.rig();
        self.level.retrace_doors();
        self.level.shine(&rig);
    }

    /// Night lamps catch at dusk and die at dawn; every flickering light flickers.
    fn burn_lamps(&mut self, dt: f32) {
        let dark = daylight(self.day.time) < DUSK;
        let mut burning = None;
        let lamps =
            (self.level.world).query_mut::<(&mut Flicker, &mut Shine, Option<&NightLamp>)>();
        for (flicker, shine, night) in lamps {
            if dark || night.is_none() {
                flicker.burn(dt);
            } else {
                flicker.quench(dt, DIE);
            }
            shine.brightness = flicker.brightness();
            if night.is_some() {
                burning = Some(burning.unwrap_or(false) || flicker.level >= 0.5);
            }
        }
        self.dress(!burning.unwrap_or(dark));
    }

    /// Put every texture with an unlit twin in it when `unlit`, and back in
    /// its own when not: the two trade places, so faces need no telling.
    fn dress(&mut self, unlit: bool) {
        if self.unlit == unlit {
            return;
        }
        self.unlit = unlit;
        let pairs: Vec<(usize, usize)> = (self.assets.textures.iter().enumerate())
            .filter_map(|(i, (name, lit))| {
                let twin = format!("{name}{OFF}");
                let j = (self.assets.textures.iter()).position(|(n, _)| *n == twin)?;
                (self.assets.textures[j].1.size() == lit.size()).then_some((i, j))
            })
            .collect();
        let textures = Arc::make_mut(&mut self.assets.textures);
        for (i, j) in pairs {
            let twin = textures[j].1.clone();
            textures[j].1 = std::mem::replace(&mut textures[i].1, twin);
        }
    }

    /// Light every face again under the rig as it is now.
    fn relight(&mut self) {
        self.day.relight();
        self.level.relight(&self.day.rig());
    }

    /// What use would work now: the pickup the eye is on, if one is in
    /// reach with nothing before it, or the door it is on.
    fn aim(&self) -> Option<Target> {
        let eye = self.player.eye(&self.params);
        let end = eye + self.player.view_dir() * USE_REACH;
        let (clear, door) = self.level.sight(&self.params, eye, end);
        let item = aimed(&self.level.world, eye, end).filter(|p| p.0 < clear);
        (item.map(|(_, pickup, stack)| Target::Item(pickup, stack))).or(door.map(Target::Door))
    }

    /// Use what the eye is on, if it is in reach: pick an item up, or work a
    /// door.
    fn press_use(&mut self) {
        match self.aim() {
            Some(Target::Item(pickup, stack)) => {
                let def = stack.def;
                if self.inventory.pick_up(stack) == 0 {
                    return self.say(format!("No room for the {}.", def.name));
                }
                let _ = self.level.world.despawn(pickup);
                self.target = None;
                if let (None, Some(new)) = (&self.hand, self.inventory.entries().last()) {
                    self.wield(new.id);
                }
            }
            Some(Target::Door(door)) => {
                let world = &mut self.level.world;
                let shut = world.get::<&Swing>(door).is_ok_and(|s| s.target == 0.0);
                let at = (world.get::<&Solid>(door)).map(|s| (s.shut_min + s.shut_max) * 0.5);
                let at = at.unwrap_or(self.player.origin);
                match use_door(world, door, |_| false) {
                    Used::Locked => self.say("It's locked."),
                    _ if shut => self.sound_at("door_open", at),
                    _ => self.sound_at("door_close", at),
                }
            }
            None => {}
        }
    }

    /// The arm that holds the model `part` of gun `def` as the gun is held,
    /// in both hands if `both` and the gun has the grips for it; and how far
    /// ahead of the hold its muzzle lies.
    fn arm(&self, def: &ItemDef, part: &str, both: bool) -> Option<(Arm, f32)> {
        let (models, textures, rig) = (&self.assets.models, &self.assets.textures, self.day.rig());
        let named = |name: &str| models.iter().find(|m| m.name == name);
        let gun = named(def.model)?;
        let grip = gun.tag("tag_grip").filter(|_| def.gun.is_some())?;
        let muzzle = gun.tag("tag_muzzle").map(|tag| tag.at);
        let shift = grip.prop("shift").and_then(PropValue::vec3);
        let lead = shift.map_or(0.0, |s| s.x) + muzzle.map_or(0.0, |m| m.x);
        let fist = Fist {
            off: FIST.off.filter(|_| both),
            ..FIST
        };
        let model = PakModel {
            tags: gun.tags.clone(),
            ..named(part)?.clone()
        };
        let arm = Arm::new(&model, fist, &BODY, muzzle, 1.0, models, textures, &rig);
        Some((arm, lead))
    }

    /// Take inventory item `id` in hand, putting away what was there; an item
    /// already in hand is only put away.
    fn wield(&mut self, id: u32) {
        (self.reload, self.off, self.slide, self.clip) = (0.0, None, None, None);
        (self.scoped, self.aim) = (false, 0.0);
        let was = self.hand.take().map(|(was, _)| was);
        let Some(def) = (self.inventory.get(id).filter(|_| was != Some(id))).map(|e| e.stack.def)
        else {
            return;
        };
        self.both = true;
        let held = self.arm(def, def.model, true);
        self.lead = held.as_ref().map_or(0.0, |(_, lead)| *lead);
        self.hand = held.map(|(held, _)| (id, held));
        let part = |part: &str| Some(self.arm(def, part, false)?.0);
        let gun = def.gun.as_ref().filter(|_| self.hand.is_some());
        let slide = gun.and_then(|gun| part(gun.slide?));
        let clip = gun.and_then(|gun| part(item(gun.clip)?.model));
        (self.slide, self.clip) = (slide, clip);
        if self.hand.is_none() {
            self.say(format!("The {} will not sit in the hand.", def.name));
        }
    }

    /// Lay inventory item `id` on the ground ahead of the player, short of any
    /// wall.
    fn drop_item(&mut self, id: u32) {
        let (from, yaw) = (self.player.origin, self.player.yaw);
        let to = from + Vec3::new(yaw.cos(), yaw.sin(), 0.0) * DROP_REACH;
        let spot = trace_box(from, to, -DROP_HALF, DROP_HALF, &self.worlds(from, to)).end;
        self.lay_item(id, spot);
    }

    /// Lay the item in hand on what the eye is on, if that is in reach, or
    /// else on the ground ahead.
    fn place_held(&mut self) {
        let Some(&(id, _)) = self.hand.as_ref() else {
            return;
        };
        let eye = self.player.eye(&self.params);
        let end = eye + self.player.view_dir() * USE_REACH;
        let tr = trace_box(eye, end, Vec3::ZERO, Vec3::ZERO, &self.worlds(eye, end));
        match tr.fraction < 1.0 {
            true => self.lay_item(id, tr.end + tr.normal * DROP_HALF.x),
            false => self.drop_item(id),
        }
    }

    /// Take item `id` out of the inventory and lay it on what is under
    /// `spot`.
    fn lay_item(&mut self, id: u32, spot: Vec3) {
        if self.hand.as_ref().is_some_and(|(held, _)| *held == id) {
            self.wield(id);
        }
        let Some(stack) = self.inventory.remove(id) else {
            return;
        };
        let below = spot - Vec3::Z * 256.0;
        let worlds = self.worlds(spot, below);
        let floor = trace_box(spot, below, Vec3::ZERO, Vec3::ZERO, &worlds).end;
        let rig = self.day.rig();
        let mut b = Builder::new(&self.assets.textures, &rig, &[]);
        let (world, models) = (&mut self.level.world, &self.assets.models);
        lay(world, &mut b, models, stack, floor, self.player.yaw);
    }

    /// Fire the gun in hand, if it is ready: a round spent, with its flash,
    /// kick and report, and its mark on what it hits. An empty one is
    /// reloaded; a pull too soon after the last shot waits for the gun.
    fn fire(&mut self) {
        let pull = std::mem::take(&mut self.pull);
        let held = self.hand.as_ref().map(|(id, _)| *id);
        let Some(entry) = held.and_then(|id| self.inventory.get_mut(id)) else {
            return;
        };
        let Some(gun) = &entry.stack.def.gun else {
            return;
        };
        if self.reload > 0.0 || self.since_shot < gun.pace {
            self.pull = pull && self.reload == 0.0;
            return;
        }
        let Some(rounds) = entry.stack.rounds.filter(|&rounds| rounds > 0) else {
            return self.reload();
        };
        entry.stack.rounds = Some(rounds - 1);
        self.since_shot = 0.0;
        self.sound(gun.shot);
        let eye = self.player.eye(&self.params);
        let chance = |salt| unit(hash(Vec3::new(self.elapsed, self.heat, 0.0), salt));
        let heat = self.heat * self.training.ease(gun.skill);
        let ahead = (gun.recoil).strayed(self.player.view_dir(), heat, (chance(0), chance(1)));
        (self.heat, self.burst) = (self.heat + 1.0, self.burst + 1);
        let end = eye + ahead * SHOT_REACH;
        let tr = trace_box(eye, end, Vec3::ZERO, Vec3::ZERO, &self.worlds(eye, end));
        self.struck = (tr.fraction < 1.0).then_some(tr.end - ahead * SPARK_HALF);
        let roll = self.elapsed * 1000.0;
        if let Some(hole) = Hole::on(&self.level.brushwork, tr.end, tr.normal, roll) {
            self.holes.truncate(HOLES - 1);
            self.holes.insert(0, hole);
        }
    }

    /// How many times the scope of the gun in hand enlarges what is seen in
    /// its glass, while the eye is at it.
    fn zoom(&self) -> Option<f32> {
        let scope = self.in_hand()?.def.gun.as_ref()?.scope;
        scope.filter(|_| self.aim == 1.0 && self.reload == 0.0 && self.hud.tab.is_none())
    }

    /// How far off what the eye is on stands, if a shot would reach it.
    fn range(&self) -> Option<f32> {
        let eye = self.player.eye(&self.params);
        let end = eye + self.player.view_dir() * SHOT_REACH;
        let tr = trace_box(eye, end, Vec3::ZERO, Vec3::ZERO, &self.worlds(eye, end));
        (tr.fraction < 1.0).then_some(tr.fraction * SHOT_REACH)
    }

    /// What is in hand.
    fn in_hand(&self) -> Option<Stack> {
        let (id, _) = self.hand.as_ref()?;
        Some(self.inventory.get(*id)?.stack)
    }

    /// Play the sound called `name` as it is heard from `at`.
    fn sound_at(&mut self, name: &str, at: Vec3) {
        let (eye, yaw) = (self.player.eye(&self.params), self.player.yaw);
        let ears = heard(eye, Vec3::new(yaw.sin(), -yaw.cos(), 0.0), at, EARSHOT);
        if let Some(found) = self.assets.sounds.iter().find(|s| s.name == name) {
            self.sounds.push(AudioCmd::SoundAt(found.sound.clone(), ears));
        }
    }

    /// Play the sound called `name`.
    fn sound(&mut self, name: &str) {
        if let Some(found) = self.assets.sounds.iter().find(|s| s.name == name) {
            self.sounds.push(AudioCmd::Sound(found.sound.clone()));
        }
    }

    /// Fill the gun in hand from a clip in the inventory. A gun held in one
    /// hand has its clip changed by the other.
    fn reload(&mut self) {
        let held = self.hand.as_ref().map(|(id, _)| *id);
        let Some(stack) = self.in_hand() else {
            return;
        };
        let Some(gun) = &stack.def.gun else {
            return;
        };
        if self.reload > 0.0 || stack.rounds == Some(gun.rounds) {
            return;
        }
        let mut clips = self.inventory.entries().iter().rev();
        let Some(clip) = clips.find(|e| e.stack.def.class == gun.clip).map(|e| e.id) else {
            return;
        };
        self.inventory.split_off(clip, 1);
        if let Some(entry) = held.and_then(|id| self.inventory.get_mut(id)) {
            entry.stack.rounds = Some(gun.rounds);
        }
        (self.reload, self.bare) = (RELOAD_SECS, stack.rounds.is_none());
        let (models, textures, rig) = (&self.assets.models, &self.assets.textures, self.day.rig());
        let named = |name: &str| models.iter().find(|m| m.name == name);
        let clip = item(gun.clip).and_then(|def| named(def.model));
        let clip = clip.filter(|m| m.tag("tag_grip").is_some());
        let clip = clip.filter(|_| named(gun.swap.fist.model).is_some());
        self.off = clip.map(|m| {
            let arm = Arm::new(m, gun.swap.fist, &BODY, None, -1.0, models, textures, &rig);
            (arm, None)
        });
    }

    /// Carry the weapon in hand at `eye`, swung with the stride, thrown by a
    /// shot, lowered for a reload and pulled back from a wall close ahead.
    /// Returns where its muzzle is.
    fn hold_hand(&mut self, eye: Vec3) -> Option<Vec3> {
        let (yaw, pitch) = (self.player.yaw, self.player.pitch);
        let ahead = eye + Vec3::new(yaw.cos(), yaw.sin(), 0.0) * ROOM;
        let room = clear_ahead(eye, yaw, ROOM, &self.worlds(eye, ahead));
        let (across, dip) = self.feel.carry(SWING, DIP);
        // The hold is a place in the world, which a wider frame shows nearer
        // its middle: it goes out with the frame's width.
        let (w, h) = (self.renderer.width, self.renderer.height);
        let across = across + BODY.hold.y * ((w * IH) as f32 / (h * IW) as f32 - 1.0);
        let swung = Vec3::new(yaw.sin(), -yaw.cos(), 0.0) * across - Vec3::Z * dip;
        let held = eye + swung * (1.0 - self.aim);
        let spent = 1.0 - self.reload / RELOAD_SECS;
        let (id, stack) = (self.hand.as_ref()?.0, self.in_hand()?);
        if self.reload == 0.0 {
            self.off = None;
        }
        let rig = self.day.rig();
        let (lowered, loose, loaded) = match (&mut self.off, &stack.def.gun) {
            (Some((off, clip)), Some(gun)) => {
                let (tipped, reach, loose) = gun.swap.at(spent, self.bare);
                if let Some((reach, _)) = reach {
                    off.hold(held, yaw, pitch, room - self.lead);
                    off.gesture(reach);
                    off.relight(&rig);
                }
                let there = spent >= FETCH.1 || !self.bare;
                let shows = reach.is_some_and(|(_, shows)| shows);
                *clip = reach.map(|_| shows && there);
                (tipped, loose, there && !shows)
            }
            _ => (Gesture::default(), Vec3::ZERO, stack.rounds.is_some()),
        };
        let lowered = lowered.toward(AIMED, self.aim);
        self.loaded = loaded;
        let both = !matches!(self.off, Some((_, Some(_))));
        if both != self.both
            && let Some((arm, _)) = self.arm(stack.def, stack.def.model, both)
        {
            (self.hand, self.both) = (Some((id, arm)), both);
        }
        // Through a scope the eye is against the weapon, which a shot
        // would throw through it: there the shot is felt in the aim alone.
        let kick = if self.zoom().is_some() { 0.0 } else { kick(self.since_shot) };
        let gesture = Gesture {
            pitch: lowered.pitch - KICK_TIP * kick,
            offset: lowered.offset + KICK_BACK * kick,
            ..lowered
        };
        let (sin, cos) = gesture.pitch.to_radians().sin_cos();
        let thrown = Vec3::new(cos, 0.0, -sin) * slid(self.since_shot);
        for (part, by) in [(&mut self.slide, -thrown), (&mut self.clip, loose)] {
            let Some(part) = part else {
                continue;
            };
            part.hold(held, yaw, pitch, room);
            part.gesture(Gesture {
                offset: gesture.offset + by,
                ..gesture
            });
            part.relight(&rig);
        }
        let (_, arm) = self.hand.as_mut()?;
        arm.hold(held, yaw, pitch, room);
        arm.gesture(gesture);
        arm.relight(&rig);
        arm.carried().map(|(muzzle, _)| muzzle)
    }

    pub fn render(&mut self) -> &[u32] {
        let eye = self.player.eye(&self.params) + Vec3::Z * self.feel.eye_offset();
        let fired = self.since_shot < FLASH_SECS;
        let muzzle = self.hold_hand(eye).filter(|_| fired);
        let (w, h) = (self.renderer.width, self.renderer.height);
        let spots = || lens(w, h).flatten();
        let glass: Option<Vec<u32>> = self.zoom().map(|zoom| {
            // Only the glass is kept of what the scope sees.
            self.renderer.scissor = Some(lens_box(w, h));
            self.draw(eye, muzzle, Some(zoom));
            self.renderer.scissor = None;
            spots().map(|at| self.renderer.color[at]).collect()
        });
        self.draw(eye, muzzle, None);
        for (at, seen) in spots().zip(glass.into_iter().flatten()) {
            self.renderer.color[at] = seen;
        }
        self.renderer.resolve()
    }

    /// The burning lights that reach `eye` with nothing opaque between, and
    /// how brightly each burns.
    fn lamps(&self, eye: Vec3) -> (Vec<PointLight>, Vec<f32>) {
        let level = &self.level;
        (level.sources.iter().zip(&level.brightness))
            .filter(|&(source, &bright)| {
                let far = source.pos.distance(eye);
                let clear = || level.sight(&self.params, eye, source.pos).0 * far > far - LAMP_BODY;
                bright > 0.0 && far < source.radius && clear()
            })
            .map(|(source, bright)| (*source, *bright))
            .unzip()
    }

    /// Raster the world as `eye` sees it with the flash of a shot at `muzzle`:
    /// through a scope that enlarges it `zoom` times, or with what is in hand.
    fn draw(&mut self, eye: Vec3, muzzle: Option<Vec3>, zoom: Option<f32>) {
        let camera = Camera {
            eye,
            target: eye + self.player.view_dir(),
            up: Vec3::Z,
            aspect: self.renderer.width as f32 / self.renderer.height as f32,
            fov_y: 2.0 * ((WIDE * 0.5).tan() / zoom.unwrap_or(1.0)).atan(),
            ..Camera::default()
        };
        let unscoped = zoom.is_none();
        if unscoped {
            self.renderer.view.camera = camera;
            edit::pick_pending(self);
        }
        let (w, h) = (self.renderer.width, self.renderer.height);
        let view = View {
            camera,
            time: self.day.time,
            clock: self.elapsed,
            sky: self.day.sky(),
            haze: self.day.haze(),
            sky_light: self.day.rig().face_light(Vec3::Z),
            pixel_light: muzzle
                .map(|at| PixelLight::new(&camera, w, h, at, FLASH_LIGHT, FLASH_REACH)),
        };
        let (near, bright) = self.lamps(eye);
        let scoped = self.zoom().is_some();
        let levels = [&self.level];
        self.renderer.glow.strength = GLOW.0 + (GLOW.1 - GLOW.0) * daylight(self.day.time);
        self.renderer.begin(view, &levels);
        // A game's own triangles go on this queue before it is rastered.
        let textures = &self.assets.textures;
        let (overlay, sway) = (vec![0.0; textures.len()], vec![None; textures.len()]);
        let mut queue = (self.renderer).queue(&levels, textures, &overlay, &sway);
        // What is in hand takes the light of every lamp the eye can see, as
        // well as the sky's, each corner by the normal the sky lit it by.
        // Against a scope the eye is on the far end of it, and what is under
        // its cheek is a shape out of focus and in its own shadow.
        let shade = |v: Vec3| match scoped {
            true => BLUR.0 + (1.0 - BLUR.0) * smoothstep((v.distance(eye) - BLUR.1) / BLUR.2),
            false => 1.0,
        };
        let mut carry = |arm: &Arm, part: Range<usize>| {
            let (solid, normals) = (&arm.solid, &arm.normals()[part.clone()]);
            for (mut tri, normals) in posed(solid, &solid.tris[part]).zip(normals) {
                for ((light, v), normal) in tri.light.iter_mut().zip(tri.v).zip(normals) {
                    *light = lit_by(&near, &bright, *light, v, *normal, None) * shade(v);
                }
                queue.push(&tri, None);
            }
        };
        if let Some((_, arm)) = self.hand.as_ref().filter(|_| unscoped) {
            carry(arm, 0..arm.solid.tris.len());
            let clip = self.clip.as_ref().filter(|_| self.loaded);
            let parts = [self.slide.as_ref(), clip];
            for part in parts.into_iter().flatten() {
                carry(part, 0..part.holds());
            }
        }
        if let Some((off, Some(clip))) = self.off.as_ref().filter(|_| self.hand.is_some()) {
            let from = if *clip { 0 } else { off.holds() };
            carry(off, from..off.solid.tris.len());
        }
        let named = |name: &str| {
            let tex = textures.iter().position(|(n, _)| n == name)?;
            let (tw, th) = textures[tex].1.size();
            Some((tex, Vec2::new(tw as f32, th as f32)))
        };
        let (ahead, roll) = (camera.target - eye, self.elapsed * 1000.0);
        let sparks = self.struck.filter(|_| self.since_shot < SPARK_SECS);
        let muzzle = muzzle.filter(|_| unscoped);
        for (at, half, name) in [(muzzle, FLASH_HALF, "flash"), (sparks, SPARK_HALF, "spark")] {
            if let (Some(at), Some(tex)) = (at, named(name)) {
                for tri in flash(at, ahead, roll, half, tex) {
                    queue.push(&tri, None);
                }
            }
        }
        if let Some((tex, texels)) = named("hole") {
            let marks =
                (self.holes.iter()).flat_map(|h| h.tris(&self.level.brushwork, tex, texels));
            marks.for_each(|tri| queue.push(&tri, None));
        }
        let sky = self.day.sky();
        let bands = self.renderer.bands;
        (self.renderer).raster(bands, textures, &self.palette, |up, t| sky.color(up, t));
        if !self.renderer.wire {
            self.renderer.stars(&self.stars, &self.palette);
        }
    }

    /// Run one console line, echoing it first.
    pub fn run_command(&mut self, line: &str) {
        let line = line.trim();
        self.console.print(LogLevel::Command, line.to_string());
        let (cmd, args) = match line.split_once(char::is_whitespace) {
            Some((cmd, args)) => (cmd, args.trim()),
            None => (line, ""),
        };
        match cmd {
            "" => {}
            "quit" => self.wants_quit = true,
            "use" => self.press_use(),
            "place" => self.place_held(),
            "fire" => self.fire(),
            "reload" => self.reload(),
            "scope" => self.scoped = !self.scoped,
            "noclip" => {
                self.noclip = !self.noclip;
                let state = if self.noclip { "on" } else { "off" };
                self.log(LogLevel::Info, format!("noclip {state}"));
            }
            "screen" => match Tab::named(args) {
                Some(tab) => self.show(Some(tab)),
                None => self.show(None),
            },
            "map" => self.switch_map(args),
            "help" => {
                let own = [
                    "map [<name>]",
                    "noclip",
                    "use",
                    "place",
                    "fire",
                    "reload",
                    "scope",
                    "help",
                    "quit",
                ];
                for line in own.into_iter().chain(help()) {
                    self.console.print(LogLevel::Info, line.to_string());
                }
            }
            other if command(self, other, args) => {}
            other => {
                let line = format!("unknown command: {other}");
                self.console.print(LogLevel::Error, line);
            }
        }
    }

    /// Load another of the pak's maps by name, or with no name say which
    /// there are.
    fn switch_map(&mut self, name: &str) {
        if name.is_empty() {
            return self.log(LogLevel::Info, self.map.listing(&self.assets));
        }
        match self.map.switch(&self.assets, &REGISTRY, name) {
            Ok((entities, _)) => {
                self.set_world(&entities);
                self.respawn();
                self.log(LogLevel::Info, format!("{}: loaded", self.map.name));
            }
            Err(e) => self.log(LogLevel::Error, e),
        }
    }
}

impl Host for Game {
    /// One level, so nothing to tell apart.
    type Key = ();

    fn editor(&self) -> &Editor<()> {
        &self.editor
    }

    fn editor_mut(&mut self) -> &mut Editor<()> {
        &mut self.editor
    }

    fn console(&self) -> &Console {
        &self.console
    }

    fn console_mut(&mut self) -> &mut Console {
        &mut self.console
    }

    fn run(&mut self, line: &str) {
        self.run_command(line)
    }

    fn log(&mut self, level: LogLevel, msg: String) {
        Game::log(self, level, msg)
    }

    fn pointer_free(&self) -> bool {
        !self.locked
    }

    fn capture(&mut self, captured: bool) {
        self.locked = captured;
        if !captured {
            self.held = Held::default();
        }
    }

    fn renderer(&self) -> &Renderer {
        &self.renderer
    }

    fn renderer_mut(&mut self) -> &mut Renderer {
        &mut self.renderer
    }

    fn params(&self) -> &MoveParams {
        &self.params
    }

    fn player(&self) -> &Player {
        &self.player
    }

    fn player_mut(&mut self) -> &mut Player {
        &mut self.player
    }

    fn music(&self) -> &Music {
        &self.music
    }

    fn music_mut(&mut self) -> &mut Music {
        &mut self.music
    }

    fn cycle_mut(&mut self) -> &mut Cycle {
        &mut self.cycle
    }

    fn components(&self) -> &[(&'static str, Has)] {
        COMPONENT_NAMES
    }

    fn levels(&self) -> impl Iterator<Item = ((), &Level)> {
        std::iter::once(((), &self.level))
    }

    fn level_mut(&mut self, _: ()) -> Option<(&mut Level, &[(String, Texture)])> {
        Some((&mut self.level, &self.assets.textures[..]))
    }

    fn in_scene(&self, _: (), p: Vec3, yaw: f32) -> Option<(String, Vec3, f32)> {
        let name = Path::new(&self.map.name).file_stem()?.to_string_lossy();
        Some((name.into_owned(), p, yaw))
    }

    fn day(&self) -> &Day {
        &self.day
    }

    fn day_mut(&mut self) -> &mut Day {
        &mut self.day
    }

    fn relight(&mut self) {
        Game::relight(self)
    }
}

impl shell::Game for Game {
    const NAME: &'static str = "cy";
    const TITLE: &'static str = "Parousia";
    const MAP: &'static str = MAP_NAME;
    const ASSETS: &'static str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");

    fn from_pak(pak: &Pak) -> Result<Self, String> {
        Game::from_pak(pak)
    }

    fn apply_pak(&mut self, pak: &Pak) {
        Game::apply_pak(self, pak)
    }

    fn log(&mut self, level: LogLevel, msg: String) {
        Game::log(self, level, msg)
    }

    fn set_verbosity(&mut self, level: u8) {
        self.console.set_verbosity(level)
    }

    fn run_command(&mut self, line: &str) {
        Game::run_command(self, line)
    }

    /// The editor has first refusal; escape frees the cursor and takes it
    /// back.
    fn key(&mut self, key: Key, down: bool, shift: bool, text: Option<&str>) {
        if key == Key::Backquote && down {
            self.show(None);
        }
        if input::key(self, key, down, shift, text) {
            return;
        }
        if let Some(tab) = Tab::of(key) {
            if down {
                self.show(Some(tab).filter(|_| self.hud.tab != Some(tab)));
            }
            return;
        }
        if self.hud.tab.is_some() {
            if down && key == Key::Escape {
                self.show(None);
            }
            return;
        }
        let held = &mut self.held;
        match key {
            Key::Escape if down => self.capture(!self.locked),
            Key::Digit(n) if down => {
                if let Some(id) = self.inventory.bar()[(n as usize + 9) % 10] {
                    self.wield(id);
                }
            }
            Key::W => held.fwd = down,
            Key::S => held.back = down,
            Key::A => held.left = down,
            Key::D => held.right = down,
            Key::Space => held.jump = down,
            Key::C | Key::Control => held.down = down,
            Key::E => held.use_ = down,
            Key::G if down => self.place_held(),
            Key::R if down => self.reload(),
            _ => {}
        }
    }

    fn look(&mut self, dx: f32, dy: f32) {
        self.player.look(dx, dy, SENS / self.zoom().unwrap_or(1.0))
    }

    fn point(&mut self, x: f64, y: f64, w: usize, h: usize) {
        self.hud.point(x, y);
        input::point(self, x, y, w, h)
    }

    fn button(&mut self, button: Button, down: bool, w: usize, h: usize) {
        match button {
            Button::Left => self.trigger = false,
            Button::Right => self.scoped = false,
        }
        if self.hud.tab.is_some() {
            self.hud_button(button, down);
        } else if !input::button(self, button, down, w, h) && down {
            match button {
                Button::Left => {
                    (self.trigger, self.pull) = (true, true);
                    self.fire();
                }
                Button::Right => self.scoped = true,
            }
        }
    }

    fn wheel(&mut self, notches: f32, shift: bool, h: usize) {
        input::wheel(self, notches, shift, h)
    }

    fn focus_lost(&mut self) {
        self.capture(false)
    }

    fn cursor(&self) -> Cursor {
        if self.locked {
            Cursor::Captured
        } else if self.hud.tab.is_some() {
            Cursor::Confined
        } else if self.editor.open && self.editor.hover.is_some() {
            Cursor::Pointing
        } else {
            Cursor::Free
        }
    }

    fn step(&mut self, dt: f32) {
        pxl8_editor::step(self, dt);
        self.sim(dt);
    }

    fn frame_size(&self) -> (usize, usize) {
        self.renderer.frame_size()
    }

    fn hd(&self) -> bool {
        self.renderer.hd
    }

    fn resize(&mut self, width: usize, height: usize) {
        self.renderer.resize(width, height)
    }

    fn render(&mut self) -> &[u32] {
        Game::render(self)
    }

    fn scene_rows(&self, h: usize) -> usize {
        pxl8_editor::scene_rows(self, h)
    }

    fn note_timings(&mut self, t: &Timings) {
        self.editor.note_timings(t)
    }

    fn draw(&mut self, dst: &mut [u32], w: usize, h: usize, still: bool) {
        let rows = pxl8_editor::scene_rows(self, h);
        self.draw_hud(dst, w, h, rows);
        pxl8_editor::draw(self, dst, w, h, still)
    }

    fn ansi(&self, cols: u16, rows: u16) -> String {
        pxl8_editor::dock::ansi(self, cols, rows)
    }

    fn wants_quit(&self) -> bool {
        self.wants_quit
    }

    fn take_audio(&mut self) -> Vec<AudioCmd> {
        let mut cmds = self.music.take();
        cmds.append(&mut self.sounds);
        cmds
    }

    fn note_music(&mut self, view: &Snapshot, dt: f32) {
        self.editor.note_music(view, dt)
    }
}

/// The keys held.
#[derive(Clone, Copy, Default)]
struct Held {
    fwd: bool,
    back: bool,
    left: bool,
    right: bool,
    jump: bool,
    down: bool,
    use_: bool,
}

/// Marks a lamp that burns only by night.
struct NightLamp;

/// What use would work, were it pressed now.
#[derive(Clone, Copy)]
enum Target {
    Door(Entity),
    Item(Entity, Stack),
}

/// What this game spawns of its own from a map's points: its lights, and
/// its items as things to pick up.
struct Things;

impl Outfit for Things {
    fn takes(&mut self, world: &mut World, _: &mut Builder, _: &[PakModel], point: &Point) -> bool {
        let name = point.class.name;
        if !matches!(name, "light" | "light_flicker" | "light_night" | "light_neon") {
            return false;
        }
        let shine = Shine {
            pos: point.origin,
            brightness: if matches!(name, "light_night" | "light_neon") { 0.0 } else { 1.0 },
        };
        let light = world.spawn((Classname(name), Light::read(point.entity), shine));
        let flicker = Flicker {
            level: shine.brightness,
            fire: true,
            ..Flicker::default()
        };
        match name {
            "light_night" => world.insert(light, (flicker, NightLamp)),
            "light_neon" => {
                let steady = Flicker { fire: false, ..flicker };
                world.insert(light, (steady, NightLamp))
            }
            "light_flicker" => world.insert_one(light, flicker),
            _ => Ok(()),
        }
        .expect("the light was just spawned");
        true
    }

    fn outfit(
        &mut self,
        world: &mut World,
        b: &mut Builder,
        models: &[PakModel],
        spawned: &Spawned,
    ) {
        // A body lights itself as it is posed.
        if !spawned.pose.card && world.get::<&Body>(spawned.prop).is_err() {
            let mut solid = (world.get::<&mut Solid>(spawned.prop)).expect("a prop is a solid");
            relight_smooth(&mut solid, b.light, CREASE);
        }
        let Some(def) = item(spawned.point.class.name) else {
            return;
        };
        let mut stack = Stack::new(def);
        if def.gun.is_some() && text_key(spawned.point.entity, &GUN, "empty") == "1" {
            stack.rounds = None;
        }
        let lying = lying(b, models, stack, spawned.pose);
        (world.insert(spawned.prop, (lying, Pickup(stack)))).expect("the prop was just spawned");
    }
}

/// Every catalogue item's picture, from its models and their skins; a blank
/// where the pak has none of them.
fn icons(models: &[PakModel], textures: &[(String, Texture)], palette: &Palette) -> Vec<Picture> {
    let shades = Shades::new(palette);
    (ITEMS.iter())
        .map(|def| {
            let size = (def.size.0 as usize * CELL, def.size.1 as usize * CELL);
            let parts: Vec<(&PakModel, &Texture)> = (def.parts(true))
                .filter_map(|part| {
                    let skin = format!("{SKIN_PREFIX}{part}");
                    let model = models.iter().find(|m| m.name == part)?;
                    Some((model, &textures.iter().find(|(name, _)| *name == skin)?.1))
                })
                .collect();
            match parts.is_empty() {
                false => icon(&parts, &shades, size, def.view),
                true => Picture {
                    w: size.0,
                    h: size.1,
                    indices: vec![0; size.0 * size.1],
                },
            }
        })
        .collect()
}

/// How the player moves: a walking pace that stops where it is told to, not
/// the engine's default run.
fn walk_params() -> MoveParams {
    let gravity: f32 = 900.0;
    MoveParams {
        gravity,
        stop_speed: 120.0,
        friction: 8.0,
        accelerate: 8.0,
        max_speed: 230.0,
        jump_speed: (2.0 * gravity * 45.0).sqrt(),
        ..MoveParams::default()
    }
}
