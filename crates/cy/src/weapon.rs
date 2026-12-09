//! Items lying about to be picked up, and how one is held in hand and fired.

use std::f32::consts::PI;
use std::ops::Range;

use pxl8::map::aabb_of;
use pxl8::math::{Vec2, Vec3, smoothstep};
use pxl8::pak::{MISSING_TEXTURE, ModelTri, PakModel, SKIN_PREFIX};
use pxl8_fps::arm::{Anatomy, Fist, Gesture};
use pxl8_world::brushwork::{Brushwork, Builder, Tri};
use pxl8_world::entity::Classname;
use pxl8_world::prop::{Pose, placeholder, stand};
use pxl8_world::solid::{Solid, ray_box};
use pxl8_world::{Entity, World};

use crate::inventory::Stack;

/// How a gun is held at the eye.
pub const AIMED: Gesture = pose(0.0, 0.0, Vec3::new(-3.7, 4.0, 0.56));

/// The seconds a gun takes to come up to the eye.
pub const AIM_SECS: f32 = 0.14;

const BELOW: Gesture = pose(0.0, 0.0, Vec3::new(-4.0, -1.0, -14.0));

/// The arm that holds a weapon.
pub const BODY: Anatomy = Anatomy {
    hold: Vec3::new(13.4, 4.5, 7.8),
    lean: 0.0,
    forearm: "forearm",
    forearm_long: 8.64,
    cuff: 1.92,
    bend: 3.0,
    wrist: Vec3::new(-1.77, -0.77, -1.38),
    way: Vec3::new(-0.9, -0.31, -0.31),
    back: Vec3::new(0.09, -0.83, 0.56),
    elbow: Vec3::new(3.4, 8.0, 9.1),
    stretch: 8.64,
    beyond: 8.64,
    crease: 40.0,
};

/// The shots' worth of recoil shaken off each second, besides as much again
/// as there is.
pub const CALM: f32 = 3.5;

/// How far a held weapon dips with the stride, at a full walk.
pub const DIP: f32 = 0.2;

/// The span of a change spent on the old clip.
pub const FETCH: (f32, f32) = (0.15, 0.5);

/// The hand of the arm that holds a weapon.
pub const FIST: Fist = Fist {
    model: "hand",
    reaches: true,
    off: Some("hand_fore"),
};

/// Half a shot's flash's size across.
pub const FLASH_HALF: f32 = 2.6;

/// The color of the light a shot's flash throws.
pub const FLASH_LIGHT: Vec3 = Vec3::new(1.6, 1.2, 0.7);

/// The reach of the light a shot's flash throws.
pub const FLASH_REACH: f32 = 320.0;

/// How long a shot's flash shows, in seconds.
pub const FLASH_SECS: f32 = 0.05;

/// How far from the middle a scope's glass reaches, in view heights.
pub const GLASS: f32 = 0.22;

/// How far off a pickup's box use still finds it.
const GRACE: f32 = 3.0;

/// The shots' worth of recoil a long burst builds.
pub const HEAT: f32 = 6.0;

/// How many of the marks shots leave are kept.
pub const HOLES: usize = 256;

/// Half a mark's size across.
const HOLE_HALF: f32 = 4.0;

/// How far a mark stands off its surface.
const HOLE_OFF: f32 = 0.1;

/// How far a shot throws the weapon back in the hand.
pub const KICK_BACK: Vec3 = Vec3::new(-2.5, 0.0, 0.6);

/// How long a shot's kick takes to settle, in seconds.
const KICK_SECS: f32 = 0.22;

/// How far a shot throws the weapon's muzzle up, in degrees.
pub const KICK_TIP: f32 = 7.0;

/// When the hand starts up the well onto the clip.
const ON: f32 = 0.235;

pub static PISTOL_SWAP: Swap = Swap {
    fist: Fist {
        model: "hand_mag",
        ..FIST
    },
    tipped: pose(25.0, -15.0, Vec3::new(-3.0, 2.5, 3.5)),
    free: (0.06, 0.92),
    under: 0.24,
    from: BELOW,
    away: BELOW,
    drawn: pose(25.0, -15.0, Vec3::new(-2.0, -3.76, -0.18)),
    seated: pose(25.0, -15.0, Vec3::new(-2.38, -5.23, 2.97)),
    short: 0.8,
};

/// How long a reload takes, in seconds.
pub const RELOAD_SECS: f32 = 3.0;

/// The shares of a reload at which the old clip is heard leaving and the new
/// one going home, each with its sound.
pub const RELOAD_SOUNDS: [(f32, &str); 2] = [(0.29, "mag_out"), (0.62, "mag_in")];

pub static RIFLE_SWAP: Swap = Swap {
    fist: Fist {
        model: "hand_box",
        ..FIST
    },
    tipped: pose(24.0, -16.0, Vec3::new(3.5, 1.0, 3.0)),
    free: (0.0, 1.0),
    under: 0.16,
    from: pose(0.0, 0.0, Vec3::new(0.87, -8.53, 1.34)),
    away: pose(24.0, -16.0, Vec3::new(-1.7, -3.15, -7.43)),
    drawn: pose(24.0, -16.0, Vec3::new(0.3, -5.15, -0.43)),
    seated: pose(24.0, -16.0, Vec3::new(-0.5, -6.46, 2.38)),
    short: 0.0,
};

/// A wall nearer ahead than this pushes the weapon back out of it.
pub const ROOM: f32 = 24.0;

/// How far a shot carries.
pub const SHOT_REACH: f32 = 4096.0;

/// How far a shot throws a gun's slide back.
const SLIDE: f32 = 1.2;

/// How long a gun's slide takes to get back and to come home, in seconds.
const SLIDE_SECS: (f32, f32) = (0.045, 0.11);

/// Half the size across of the sparks a shot strikes.
pub const SPARK_HALF: f32 = 6.0;

/// How long the sparks a shot strikes show, in seconds.
pub const SPARK_SECS: f32 = 0.06;

/// How far a held weapon swings across the view with the stride, at a full
/// walk.
pub const SWING: f32 = 0.3;

/// How long the aim takes to follow the recoil, in seconds.
pub const THROW_SECS: f32 = 0.05;

/// The mark a shot left on the level: where, the way the surface faces, its
/// turn, and the level triangle under it with its corners' shares of the
/// spot, for its light.
pub struct Hole {
    at: Vec3,
    normal: Vec3,
    roll: f32,
    tri: usize,
    shares: Vec3,
}

impl Hole {
    /// The mark of a shot stopped at `at` on a surface facing `normal`, if
    /// one of the level's own faces is under it.
    pub fn on(level: &Brushwork, at: Vec3, normal: Vec3, roll: f32) -> Option<Hole> {
        let area = |p: Vec3, q: Vec3, r: Vec3| (q - p).cross(r - p).dot(normal);
        (level.geometry.iter().enumerate()).find_map(|(tri, face)| {
            let [a, b, c] = face.v;
            let flush =
                level.tri_normals[tri].dot(normal) > 0.99 && (at - a).dot(normal).abs() < 0.25;
            let shares = Vec3::new(area(at, b, c), area(a, at, c), area(a, b, at)) / area(a, b, c);
            (flush && shares.min_element() >= 0.0).then_some(Hole {
                at,
                normal,
                roll,
                tri,
                shares,
            })
        })
    }

    /// The mark as a square of texture `tex`, `texels` across, in the light
    /// of the face under it.
    pub fn tris(&self, level: &Brushwork, tex: usize, texels: Vec2) -> [Tri; 2] {
        let n = self.normal;
        let right = n
            .cross(if n.z.abs() > 0.9 { Vec3::X } else { Vec3::Z })
            .normalize();
        let [a, b, c] = level.geometry[self.tri].light;
        let light = a * self.shares.x + b * self.shares.y + c * self.shares.z;
        let at = self.at + n * HOLE_OFF;
        square(
            at,
            (right, n.cross(right)),
            self.roll,
            HOLE_HALF,
            (tex, texels),
            light,
        )
    }
}

/// A stack lying in the world, to be picked up with use.
pub struct Pickup(pub Stack);

/// How a gun throws the aim about as it fires, in degrees: how far up a
/// long burst carries it, how far to either side it wanders, and how far a
/// shot strays from the aim at the burst's worst.
pub struct Recoil {
    pub climb: f32,
    pub wander: f32,
    pub stray: f32,
}

impl Recoil {
    /// Where `heat` shots' worth of recoil throws the aim, right and up in
    /// radians, `shots` into a burst: up from the first, then from side to
    /// side as it builds.
    pub fn thrown(&self, heat: f32, shots: u32) -> Vec2 {
        let up = 1.0 - (-heat / 3.0).exp();
        let side = (shots as f32 * 0.7).sin() * (heat / HEAT).min(1.0);
        Vec2::new(self.wander * side, self.climb * up) * (PI / 180.0)
    }

    /// A shot fired along `ahead` at `heat`, strayed as `chance` has it: a
    /// turn round the aim and a share of the way out.
    pub fn strayed(&self, ahead: Vec3, heat: f32, chance: (f32, f32)) -> Vec3 {
        let right = ahead.cross(Vec3::Z).normalize_or(Vec3::Y);
        let (sin, cos) = (2.0 * PI * chance.0).sin_cos();
        let out = self.stray.to_radians() * (heat / HEAT).min(1.0) * chance.1.sqrt();
        (ahead + (right * cos + right.cross(ahead) * sin) * out.tan()).normalize()
    }
}

/// How a gun's clip is changed by the other hand: the fist that carries the
/// clip; the gun as it is brought up and tipped; the span of the change that
/// hand is off the gun for, and when it is under the well; that hand where
/// it starts and ends, out of sight below, with the clip drawn clear of the
/// well, and with it as far in as the hand can bring it; and how far short
/// of home that is.
pub struct Swap {
    pub fist: Fist,
    tipped: Gesture,
    free: (f32, f32),
    under: f32,
    from: Gesture,
    away: Gesture,
    drawn: Gesture,
    seated: Gesture,
    short: f32,
}

impl Swap {
    /// The span of the change passed over: the hand's wait under the well
    /// once it is there, or for a `bare` gun all that is done with the old
    /// clip.
    pub fn skips(&self, bare: bool) -> (f32, f32) {
        if bare { FETCH } else { (self.under, ON) }
    }

    /// The change `t` of the way through: how the gun is held, how the other
    /// hand is once off the gun and whether the clip it carries shows, and
    /// where the clip in the gun stands from home. The gun comes up a little
    /// past its tipped hold and settles. The hand comes level with the foot
    /// of the well, then under it and up onto the clip, never through it;
    /// takes the old clip as it drops loose, draws it out along the well and
    /// down out of sight, brings the new one up, pushes it in and on home
    /// with the palm and goes back the way it came; the gun is tugged by the
    /// one and knocked by the other. A `bare` gun has no old clip: the hand
    /// goes straight for the new one.
    pub fn at(&self, t: f32, bare: bool) -> (Gesture, Option<(Gesture, bool)>, Vec3) {
        let span = |from: f32, to: f32| ((t - from) / (to - from)).clamp(0.0, 1.0);
        let settle = |s: f32| smoothstep(s) + 0.6 * s * (PI * s).sin().powi(2);
        let up = settle(span(0.0, 0.15)) - settle(span(0.85, 1.0));
        let mut gun = Gesture::default().mix(self.tipped, up);
        let on = span(ON, 0.285) - span(0.71, 0.76);
        let out = 1.0 - on + span(0.29, 0.36) - span(0.61, 0.66);
        let fetching = f32::from(bare && t < FETCH.1);
        let off = (span(0.33, 0.48) - span(0.52, 0.63)).max(fetching);
        let held = self.seated.toward(self.drawn, out).toward(self.away, off);
        let (leaves, back) = self.free;
        let part = |a: f32, b: f32, from: f32, to: f32| span(a + (b - a) * from, a + (b - a) * to);
        let level = part(leaves, self.under, 0.0, 0.6) - part(0.75, back, 0.4, 1.0);
        let under = part(leaves, self.under, 0.3, 1.0) - part(0.75, back, 0.0, 0.7);
        let along = (self.drawn.offset - self.seated.offset).normalize();
        let reach = held.offset - self.from.offset;
        let down = along * reach.dot(along);
        let (level, under) = (smoothstep(level), smoothstep(under));
        let mut hand = self.from.mix(held, under);
        hand.offset = self.from.offset + down * level + (reach - down) * under;
        let (tug, knock) = (span(0.29, 0.4), span(0.655, 0.76));
        let jolt = 0.5 * (PI * tug).sin() - 0.7 * (PI * knock.sqrt()).sin() * (1.0 - knock);
        gun.offset += along * jolt;
        hand.offset += along * (jolt - 0.4 * self.short * (PI * span(0.665, 0.72)).sin());
        let loose = self.short * (span(0.26, 0.29) - span(0.665, 0.7));
        let shows = (0.29..0.665).contains(&t);
        let hand = (leaves..back).contains(&t).then_some((hand, shows));
        (gun, hand, along * loose)
    }
}

const fn pose(roll: f32, pitch: f32, offset: Vec3) -> Gesture {
    Gesture {
        spin: 0.0,
        twist: 0.0,
        roll,
        pitch,
        yaw: 0.0,
        offset,
    }
}

/// The middle of a `w` by `h` picture and how far from it, in pixels, a
/// scope's glass reaches.
fn glass(w: usize, h: usize) -> (i32, i32, i32) {
    (w as i32 / 2, h as i32 / 2, (GLASS * h as f32) as i32 + 1)
}

/// The rows and the columns of a `w` by `h` picture that hold all of [`lens`].
pub fn lens_box(w: usize, h: usize) -> (Range<usize>, Range<usize>) {
    let (x, y, r) = glass(w, h);
    ((y - r) as usize..(y + r + 1) as usize, (x - r) as usize..(x + r) as usize)
}

/// The pixels of a `w` by `h` picture a scope's glass covers, a row at a time.
pub fn lens(w: usize, h: usize) -> impl Iterator<Item = Range<usize>> {
    let (x, y, r) = glass(w, h);
    (y - r..=y + r).map(move |row| {
        let half = ((r * r - (row - y).pow(2)) as f32).sqrt() as i32;
        let at = row * w as i32 + x;
        (at - half) as usize..(at + half) as usize
    })
}

/// How far back a gun's slide stands `since` seconds after a shot.
pub fn slid(since: f32) -> f32 {
    let (back, home) = SLIDE_SECS;
    let share = (since / back).min(1.0 - (since - back) / home);
    SLIDE * share.clamp(0.0, 1.0)
}

/// The share of a shot's kick still felt `since` seconds after it.
pub fn kick(since: f32) -> f32 {
    let left = (1.0 - since / KICK_SECS).max(0.0);
    left * left
}

/// A shot's flash at `at`, faced by an eye looking along `ahead`: a square
/// `half` its size from the middle, of texture `tex`, `texels` across,
/// turned `roll`.
pub fn flash(at: Vec3, ahead: Vec3, roll: f32, half: f32, tex: (usize, Vec2)) -> [Tri; 2] {
    let right = ahead.cross(Vec3::Z).normalize_or_zero();
    let across = (right, right.cross(ahead));
    square(at, across, roll, half, tex, Vec3::ONE)
}

/// A square about `at`, `half` its size from the middle along `right` and
/// `up` turned `roll`, facing the way `right` crossed with `up` does: texture
/// `tex`, `texels` across, lit `light`.
fn square(
    at: Vec3,
    (right, up): (Vec3, Vec3),
    roll: f32,
    half: f32,
    (tex, texels): (usize, Vec2),
    light: Vec3,
) -> [Tri; 2] {
    let (s, c) = roll.sin_cos();
    let (x, y) = ((right * c + up * s) * half, (up * c - right * s) * half);
    let corners = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
    [[0, 2, 1], [0, 3, 2]].map(|tri| {
        let corner = tri.map(|k: usize| corners[k]);
        Tri {
            v: corner.map(|(u, v)| at + x * u + y * v),
            uv: corner.map(|(u, v)| Vec2::new(u + 1.0, 1.0 - v) * 0.5 * texels),
            light: [light; 3],
            tex,
        }
    })
}

/// `tris` laid on their side: tipped a quarter turn about their longer level
/// axis, resting on the floor with their middle over the origin.
fn laid(tris: &[ModelTri]) -> Vec<ModelTri> {
    let (lo, hi) = aabb_of(tris.iter().flatten().map(|(p, _)| *p));
    let (size, mid) = (hi - lo, (lo + hi) * 0.5);
    let tip = |p: Vec3| match size.x > size.y {
        true => Vec3::new(p.x - mid.x, mid.z - p.z, p.y - lo.y),
        false => Vec3::new(p.z - mid.z, p.y - mid.y, hi.x - p.x),
    };
    (tris.iter())
        .map(|tri| tri.map(|(p, uv)| (tip(p), uv)))
        .collect()
}

/// The pickup the ray from `eye` to `end` finds first: how far along, and
/// what it is.
pub fn aimed(world: &World, eye: Vec3, end: Vec3) -> Option<(f32, Entity, Stack)> {
    (world.query::<(Entity, &Solid, &Pickup)>().iter())
        .filter_map(|(pickup, solid, is)| {
            let (lo, hi) = (solid.shut_min - GRACE, solid.shut_max + GRACE);
            Some((ray_box(eye, end, lo, hi)?, pickup, is.0))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// `stack` lying in `pose`: its models on their side, as one.
pub fn lying(b: &mut Builder, models: &[PakModel], stack: Stack, pose: &Pose) -> Solid {
    let def = stack.def;
    let parts: Vec<&PakModel> = (def.parts(stack.rounds.is_some()))
        .filter_map(|part| models.iter().find(|m| m.name == part))
        .collect();
    let whole: Vec<ModelTri> = parts.iter().flat_map(|m| m.tris.clone()).collect();
    let mut lying = laid(&whole).into_iter();
    let missing = b.tex(MISSING_TEXTURE);
    let stood = parts.iter().map(|part| {
        let tris: Vec<ModelTri> = lying.by_ref().take(part.tris.len()).collect();
        let tex = b.tex(&format!("{SKIN_PREFIX}{}", part.name));
        stand(b, &part.name, &tris, tex, pose).0
    });
    let solid = stood.reduce(|mut whole, part| {
        whole.tris.extend(part.tris);
        whole.normals.extend(part.normals);
        whole.shut_min = whole.shut_min.min(part.shut_min);
        whole.shut_max = whole.shut_max.max(part.shut_max);
        whole
    });
    solid.unwrap_or_else(|| stand(b, def.model, &placeholder(), missing, pose).0)
}

/// `stack` lying in `world` at `origin`, turned `yaw`, to be picked up.
pub fn lay(
    world: &mut World,
    b: &mut Builder,
    models: &[PakModel],
    stack: Stack,
    origin: Vec3,
    yaw: f32,
) -> Entity {
    let pose = Pose {
        origin,
        yaw,
        scale: 1.0,
        trunk: 0.0,
        boxed: false,
        card: false,
    };
    let solid = lying(b, models, stack, &pose);
    world.spawn((Classname(stack.def.class), solid, Pickup(stack)))
}
