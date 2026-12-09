//! The HUD, and the data screens behind it under a bar of tabs, drawn over
//! the scene on their own pixel grid (about 720 rows) in palette colours.

use pxl8::inventory::BAR;
use pxl8::palette::RAMP_STEPS;
use pxl8::raster::bayer;
use pxl8::shell::{Button, Key};
use pxl8::ui::{CHAR, Inks, LINE, Painter, Picture, Rect, scale_for, wrap};
use pxl8_world::door::Swing;
use pxl8_world::solid::Solid;

use crate::inventory::{COLS, Inventory, ROWS, Stack};
use crate::items::{ITEMS, ItemDef};
use crate::skills::{RANKS, SKILLS};
use crate::weapon::{GLASS, HEAT, Pickup};
use crate::{Game, Target};

const BLACK: u8 = ink(0, 1);
const BODY: (i32, i32) = (620, 296);

/// An icon's texels to an inventory cell, each way.
pub const CELL: usize = 40;

const DIM: u8 = ink(13, 7);

/// Seconds a note takes to fade, the last of those it stays up.
const FADE: f32 = 0.5;

const FAINT: u8 = ink(0, 4);

/// The ramp the fibre of a scope's housing is painted in.
const FIBRE: u8 = 9;

/// Health when unhurt; the meter is full at it.
pub const FULL_HEALTH: f32 = 100.0;

const GAP: i32 = 10;
const HOT: u8 = ink(12, 10);
const INK: u8 = ink(13, 13);

const INKS: Inks = Inks {
    text: INK,
    shadow: BLACK,
    plain: PLATE,
};

/// The light a scope's housing sits under: from above and a little to the
/// left.
const LIGHT: (f32, f32) = (-0.5, -0.87);

/// The red a scope's aiming mark is lit in.
const MARK: u8 = ink(FIBRE, 12);

/// The ramp the metal of a scope's housing is painted in.
const METAL: u8 = 2;

const METRE: f32 = 32.0;

/// The most notes kept at once.
const NOTES: usize = 5;

/// Seconds a note stays up.
const NOTE_SECS: f32 = 5.0;

const PLATE: u8 = ink(0, 2);
const RAISED: u8 = ink(0, 3);

/// The ramp the rubber of a scope's housing is painted in.
const RUBBER: u8 = 0;

const SEGMENTS: i32 = 10;
const STROKE: u8 = ink(0, 8);
const TAB: (i32, i32) = (140, 20);
const UI_ROWS: f32 = 720.0;
const WARN: u8 = ink(14, 10);

/// Characters to a line of an item's description.
const WRAP: usize = 25;

enum Hit {
    Belt(usize),
    Body,
    Cell(u8, u8),
    Off,
    Tab(Tab),
}

#[derive(Default)]
pub struct Hud {
    /// The screen that is up, if one is.
    pub tab: Option<Tab>,
    /// The pointer in UI pixels, and the window's pixels to one.
    pointer: (i32, i32),
    scale: usize,
    size: (i32, i32),
    /// The rows at the foot of the grid the dock covers.
    foot: i32,
    /// The item the pointer carries, and where on it the pointer holds.
    drag: Option<(u32, (i32, i32))>,
    /// The item the inventory tells about, and the skill the character
    /// screen does.
    picked: Option<u32>,
    skill: usize,
    /// What was lately said, each with its age in seconds.
    notes: Vec<(String, f32)>,
}

impl Hud {
    /// Put `line` up, unless it is up already.
    pub fn note(&mut self, line: String) {
        if self.notes.iter().any(|(up, _)| *up == line) {
            return;
        }
        self.notes.push((line, 0.0));
        if self.notes.len() > NOTES {
            self.notes.remove(0);
        }
    }

    pub fn tick(&mut self, dt: f32) {
        self.notes.iter_mut().for_each(|note| note.1 += dt);
        self.notes.retain(|note| note.1 < NOTE_SECS);
    }

    /// The pointer moved to `(x, y)` in window pixels.
    pub fn point(&mut self, x: f64, y: f64) {
        let scale = self.scale.max(1) as f64;
        self.pointer = ((x / scale) as i32, (y / scale) as i32);
    }
}

/// Where a screen's parts stand on a UI `w` by `h`.
struct Layout {
    bar: Rect,
    body: Rect,
    /// Inside the body, under its title.
    inner: Rect,
    grid: Rect,
    belt: Rect,
}

impl Layout {
    /// The layout of a `w` by `h` grid whose lowest `foot` rows are covered.
    fn new((w, h): (i32, i32), foot: i32) -> Self {
        let cell = CELL as i32;
        let body = Rect::new((w - BODY.0) / 2, 52, BODY.0, BODY.1);
        let grid = Rect::new(
            body.x + 20,
            body.y + 50,
            COLS as i32 * cell,
            ROWS as i32 * cell,
        );
        Layout {
            bar: Rect::new(body.x, 12, body.w, 28),
            body,
            inner: Rect::new(body.x + 20, body.y + 50, body.w - 40, body.h - 70),
            grid,
            belt: Rect::new(
                (w - BAR as i32 * cell) / 2,
                h - foot - GAP - cell,
                BAR as i32 * cell,
                cell,
            ),
        }
    }

    fn tab(&self, i: usize) -> Rect {
        let across = Tab::ALL.len() as i32 * (TAB.0 + 8) - 8;
        let x = self.bar.x + (self.bar.w - across) / 2 + i as i32 * (TAB.0 + 8);
        Rect::new(x, self.bar.y + (self.bar.h - TAB.1) / 2, TAB.0, TAB.1)
    }

    /// Skill `k`'s row on the character screen, and the plate that raises
    /// the picked one.
    fn skill(&self, k: usize) -> Rect {
        Rect::new(self.inner.x, self.inner.y + k as i32 * 30, 300, 24)
    }

    fn raise(&self) -> Rect {
        let at = self.inner;
        Rect::new(at.x + 320, at.y + at.h - 24, 160, 24)
    }

    fn hit(&self, x: i32, y: i32) -> Hit {
        let cell = CELL as i32;
        if let Some(i) = (0..Tab::ALL.len()).find(|&i| self.tab(i).contains(x, y)) {
            Hit::Tab(Tab::ALL[i])
        } else if self.grid.contains(x, y) {
            Hit::Cell(
                ((x - self.grid.x) / cell) as u8,
                ((y - self.grid.y) / cell) as u8,
            )
        } else if self.belt.contains(x, y) {
            Hit::Belt(((x - self.belt.x) / cell) as usize)
        } else if self.body.contains(x, y) {
            Hit::Body
        } else {
            Hit::Off
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Inventory,
    Character,
    Map,
    Messages,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Inventory, Tab::Character, Tab::Map, Tab::Messages];

    fn key(self) -> (Key, &'static str) {
        match self {
            Tab::Inventory => (Key::I, "I INVENTORY"),
            Tab::Character => (Key::P, "P CHARACTER"),
            Tab::Map => (Key::M, "M MAP"),
            Tab::Messages => (Key::T, "T MESSAGES"),
        }
    }

    /// The tab `key` brings up.
    pub fn of(key: Key) -> Option<Tab> {
        Tab::ALL.into_iter().find(|tab| tab.key().0 == key)
    }

    /// The tab called `name`, as the console says it.
    pub fn named(name: &str) -> Option<Tab> {
        (Tab::ALL.into_iter()).find(|tab| tab.key().1[2..].eq_ignore_ascii_case(name))
    }
}

impl Game {
    /// Put screen `tab` up, or with `None` take the screen away; the pointer
    /// goes free while one is up.
    pub(crate) fn show(&mut self, tab: Option<Tab>) {
        self.hud.tab = tab;
        self.hud.drag = None;
        let in_hand = self.hand.as_ref().map(|(held, _)| *held);
        self.hud.picked = (self
            .hud
            .picked
            .filter(|&id| self.inventory.get(id).is_some()))
        .or(in_hand);
        self.locked = tab.is_none();
        self.held = Default::default();
    }

    /// A mouse button pressed or let go over a screen.
    pub(crate) fn hud_button(&mut self, button: Button, down: bool) {
        let layout = Layout::new(self.hud.size, self.hud.foot);
        let (x, y) = self.hud.pointer;
        let hit = layout.hit(x, y);
        if let (Button::Left, true, Hit::Tab(tab)) = (button, down, &hit) {
            return self.show(Some(*tab));
        }
        if (self.hud.tab, button, down) == (Some(Tab::Character), Button::Left, true) {
            if let Some(k) = (0..SKILLS.len()).find(|&k| layout.skill(k).contains(x, y)) {
                self.hud.skill = k;
            } else if layout.raise().contains(x, y) {
                self.training.raise(self.hud.skill);
            }
        }
        if self.hud.tab != Some(Tab::Inventory) {
            return;
        }
        let cell = CELL as i32;
        match (button, down, hit) {
            (Button::Left, true, Hit::Cell(col, row)) => {
                let found = (self.inventory.at(col, row)).and_then(|e| Some((e.id, e.cell()?)));
                self.hud.picked = found.map(|(id, _)| id);
                self.hud.drag = found.map(|(id, (col, row))| {
                    let from = layout.grid.cells(cell, (col as i32, row as i32), (1, 1));
                    (id, (x - from.x, y - from.y))
                });
            }
            (Button::Left, true, Hit::Belt(slot)) => self.hud.picked = self.inventory.bar()[slot],
            (Button::Left, false, hit) => {
                let Some((id, grip)) = self.hud.drag.take() else {
                    return;
                };
                let landing = (layout.grid).landing(cell, (COLS, ROWS), x - grip.0, y - grip.1);
                match (hit, landing) {
                    (Hit::Belt(slot), _) => self.inventory.bind(slot, id),
                    (Hit::Off, _) => {
                        self.hud.picked = None;
                        self.drop_item(id);
                    }
                    (_, Some((col, row))) => {
                        self.inventory.move_to(id, col, row);
                    }
                    _ => {}
                }
            }
            (Button::Right, true, Hit::Cell(col, row)) => {
                if let Some(id) = self.inventory.at(col, row).map(|e| e.id) {
                    self.wield(id);
                }
            }
            (Button::Right, true, Hit::Belt(slot)) => self.inventory.unbind(slot),
            _ => {}
        }
    }

    /// Draw the HUD, or the screen that is up, over a window `w` by `h` whose
    /// top `rows` rows the dock leaves showing: the belt, shown only with a
    /// screen, stands clear of the dock, and the rest keeps its place over
    /// the scene.
    pub(crate) fn draw_hud(&mut self, dst: &mut [u32], w: usize, h: usize, rows: usize) {
        let scale = scale_for(h, UI_ROWS);
        let palette = &self.assets.palette;
        let mut p = Painter::new(dst, (w, h), scale, palette, INKS, None);
        let size = (p.w as i32, p.h as i32);
        let foot = (h - rows).div_ceil(scale) as i32;
        (self.hud.scale, self.hud.size, self.hud.foot) = (scale, size, foot);
        let layout = Layout::new(size, foot);
        let in_hand = self.hand.as_ref().map(|(held, _)| *held);
        let Some(tab) = self.hud.tab else {
            vitals(&mut p, self.health);
            compass(&mut p, self.player.yaw);
            for (k, (line, age)) in self.hud.notes.iter().enumerate() {
                let left = ((NOTE_SECS - age) / FADE).min(1.0);
                p.words_fading(GAP + 4, 80 + k as i32 * LINE, line, INK, left);
            }
            let shut = |door| (self.level.world.get::<&Swing>(door)).is_ok_and(|s| s.target == 0.0);
            let prompt = self.target.map(|target| match target {
                Target::Item(_, stack) => (stack.def.name, "Take"),
                Target::Door(door) if shut(door) => ("", "Open"),
                Target::Door(_) => ("", "Close"),
            });
            if self.zoom().is_some() {
                return scope(&mut p, self.range().map(|far| far / METRE));
            }
            let open = (4.0 * self.heat.min(HEAT) / HEAT) as i32;
            return sight(&mut p, open, prompt);
        };

        belt(&mut p, layout.belt, &self.inventory, &self.icons, in_hand);
        plate(&mut p, layout.bar, 10, PLATE, false, STROKE);
        for (i, each) in Tab::ALL.into_iter().enumerate() {
            let (r, lit) = (layout.tab(i), each == tab);
            slant(&mut p, r, if lit { FAINT } else { BLACK });
            label(&mut p, r, each.key().1, if lit { INK } else { DIM });
            if lit {
                slant(&mut p, Rect::new(r.x, r.y + r.h - 2, r.w, 2), HOT);
            }
        }
        let body = layout.body;
        plate(&mut p, body, 14, PLATE, false, STROKE);
        let title = &tab.key().1[2..];
        p.words_fine(2 * (body.x + 20), 2 * (body.y + 10), title, INK, 3.0);
        slant(&mut p, Rect::new(body.x + 20, body.y + 38, 56, 3), HOT);
        fill(
            &mut p,
            Rect::new(body.x + 82, body.y + 40, body.w - 102, 1),
            STROKE,
        );
        match tab {
            Tab::Inventory => self.inventory(&mut p, &layout, in_hand),
            Tab::Character => self.skills(&mut p, &layout),
            Tab::Map => self.plan(&mut p, layout.inner),
            Tab::Messages => p.words(layout.inner.x, layout.inner.y + 4, "No messages.", DIM),
        }
        p.pointer(self.hud.pointer);
    }

    /// The skills and the rank held in each, what the picked one is, and
    /// what its next rank costs.
    fn skills(&self, p: &mut Painter, layout: &Layout) {
        let (at, training) = (layout.inner, &self.training);
        for (k, skill) in SKILLS.iter().enumerate() {
            let (r, rank) = (layout.skill(k), training.ranks[k] as usize);
            let edge = if k == self.hud.skill { HOT } else { STROKE };
            plate(p, r, 6, RAISED, false, edge);
            p.words(r.x + 12, r.y + 4, &skill.name.to_uppercase(), INK);
            for step in 1..RANKS.len() {
                let pip = Rect::new(r.x + 100 + step as i32 * 14, r.y + 8, 10, 8);
                slant(p, pip, if step <= rank { INK } else { FAINT });
            }
            p.words(r.x + 180, r.y + 4, &RANKS[rank].to_uppercase(), DIM);
        }
        let (told, skill) = (at.x + 320, &SKILLS[self.hud.skill]);
        p.words(told, at.y, &skill.name.to_uppercase(), INK);
        for (k, line) in wrap(skill.about, WRAP).iter().enumerate() {
            p.words(told, at.y + LINE + 8 + k as i32 * LINE, line, DIM);
        }
        let points = format!("SKILL POINTS {}", training.points);
        p.words(at.x, at.y + at.h - 20, &points, INK);
        match training.cost(self.hud.skill) {
            Some(cost) => {
                let (r, afford) = (layout.raise(), cost <= training.points);
                plate(p, r, 6, RAISED, false, if afford { HOT } else { STROKE });
                let name = format!("TRAIN  {cost} PT");
                label(p, r, &name, if afford { INK } else { DIM });
            }
            None => p.words(told, at.y + at.h - 20, "MASTERED", DIM),
        }
    }

    /// The inventory: its grid, what the picked item is, and the item
    /// the pointer carries.
    fn inventory(&self, p: &mut Painter, layout: &Layout, in_hand: Option<u32>) {
        let (cell, grid) = (CELL as i32, layout.grid);
        fill(p, grid, BLACK);
        for col in 0..=COLS as i32 {
            fill(
                p,
                Rect::new(grid.x + col * cell, grid.y, 1, grid.h + 1),
                FAINT,
            );
        }
        for row in 0..=ROWS as i32 {
            fill(
                p,
                Rect::new(grid.x, grid.y + row * cell, grid.w + 1, 1),
                FAINT,
            );
        }
        let dragged = self.hud.drag.map(|(id, _)| id);
        for entry in self
            .inventory
            .entries()
            .iter()
            .filter(|e| Some(e.id) != dragged)
        {
            let Some((col, row)) = entry.cell() else {
                continue;
            };
            let r = grid.cells(cell, (col as i32, row as i32), entry.stack.def.size);
            let edge = if Some(entry.id) == self.hud.picked {
                HOT
            } else {
                STROKE
            };
            plate(p, r.inset(2), 6, RAISED, false, edge);
            p.picture(icon(&self.icons, entry.stack.def), r);
            tally(p, r, &entry.stack);
            if Some(entry.id) == in_hand {
                slant(p, Rect::new(r.x + 7, r.y + r.h - 8, 12, 3), HOT);
            }
        }

        let told = grid.x + grid.w + 20;
        match self.hud.picked.and_then(|id| self.inventory.get(id)) {
            Some(entry) => {
                p.words(told, grid.y, &entry.stack.def.name.to_uppercase(), INK);
                for (k, line) in wrap(entry.stack.def.about, WRAP).iter().enumerate() {
                    p.words(told, grid.y + LINE + 8 + k as i32 * LINE, line, DIM);
                }
            }
            None => p.words(told, grid.y, "NOTHING PICKED", DIM),
        }

        let Some((entry, grip)) =
            (self.hud.drag).and_then(|(id, grip)| Some((self.inventory.get(id)?, grip)))
        else {
            return;
        };
        let (x, y) = (self.hud.pointer.0 - grip.0, self.hud.pointer.1 - grip.1);
        let size = entry.stack.def.size;
        if let Some((col, row)) = grid.landing(cell, (COLS, ROWS), x, y) {
            let fits = self.inventory.fits(size, col, row, Some(entry.id));
            let onto = grid.cells(cell, (col as i32, row as i32), size);
            p.outline(onto, if fits { INK } else { WARN });
        }
        let carried = Rect::new(x, y, size.0 as i32 * cell, size.1 as i32 * cell);
        p.picture(icon(&self.icons, entry.stack.def), carried);
    }

    /// The level from above, north up: every brush's outline, what lies
    /// about to be picked up, and the player.
    fn plan(&self, p: &mut Painter, at: Rect) {
        fill(p, at, BLACK);
        let boxes = &self.level.brushwork.solid_aabbs;
        let Some(first) = boxes.first() else {
            return;
        };
        let (lo, hi) = (boxes.iter()).fold(*first, |(lo, hi), b| (lo.min(b.0), hi.max(b.1)));
        let span = (hi - lo).max(pxl8::math::Vec3::ONE);
        let k = ((at.w - 8) as f32 / span.x).min((at.h - 8) as f32 / span.y);
        let (ox, oy) = (
            at.x as f32 + (at.w as f32 - span.x * k) / 2.0,
            at.y as f32 + (at.h as f32 + span.y * k) / 2.0,
        );
        let spot = |x: f32, y: f32| ((ox + (x - lo.x) * k) as i32, (oy - (y - lo.y) * k) as i32);
        for (b_lo, b_hi) in boxes {
            let ((x0, y1), (x1, y0)) = (spot(b_lo.x, b_lo.y), spot(b_hi.x, b_hi.y));
            p.outline(Rect::new(x0, y0, x1 - x0 + 1, y1 - y0 + 1), STROKE);
        }
        for (solid, _) in self.level.world.query::<(&Solid, &Pickup)>().iter() {
            let (x, y) = spot(solid.hinge.x, solid.hinge.y);
            fill(p, Rect::new(x - 1, y - 1, 3, 3), WARN);
        }
        let (here, (sin, cos)) = (self.player.origin, self.player.yaw.sin_cos());
        let (x, y) = spot(here.x, here.y);
        for step in 0..9 {
            let (dx, dy) = (cos * step as f32, -sin * step as f32);
            p.put(x + dx.round() as i32, y + dy.round() as i32, INK);
        }
        fill(p, Rect::new(x - 2, y - 2, 5, 5), HOT);
    }
}

const fn ink(ramp: u8, step: u8) -> u8 {
    ramp * RAMP_STEPS as u8 + step
}

/// The picture of `def`, from the catalogue's icons.
fn icon<'a>(icons: &'a [Picture], def: &ItemDef) -> &'a Picture {
    &icons[ITEMS.iter().position(|d| d.class == def.class).unwrap_or(0)]
}

/// Degrees east of north the player faces at `yaw`.
fn bearing(yaw: f32) -> f32 {
    (90.0 - yaw.to_degrees()).rem_euclid(360.0)
}

/// Whether `(x, y)` is on `r` with its top-left and bottom-right corners cut
/// `cut` pixels.
fn within(r: Rect, cut: i32, x: i32, y: i32) -> bool {
    let (dx, dy) = (x - r.x, y - r.y);
    r.contains(x, y) && dx + dy >= cut && r.w + r.h - 2 - dx - dy >= cut
}

/// A plate with two corners cut: `edge` round it and `fill` inside, the
/// scene showing through a stipple when `veiled`.
fn plate(p: &mut Painter, r: Rect, cut: i32, fill: u8, veiled: bool, edge: u8) {
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            if !within(r, cut, x, y) {
                continue;
            }
            let inside = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .all(|(dx, dy)| within(r, cut, x + dx, y + dy));
            match (inside, veiled) {
                (false, _) => p.put(x, y, edge),
                (true, false) => p.put(x, y, fill),
                (true, true) => {
                    p.put_fine(2 * x, 2 * y, fill);
                    p.put_fine(2 * x + 1, 2 * y + 1, fill);
                }
            }
        }
    }
}

fn fill(p: &mut Painter, r: Rect, index: u8) {
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            p.put(x, y, index);
        }
    }
}

/// `r` leaning to the right: each two rows up start a pixel further along.
fn slant(p: &mut Painter, r: Rect, index: u8) {
    for dy in 0..r.h {
        let lean = (r.h - 1 - dy) / 2;
        fill(p, Rect::new(r.x + lean, r.y + dy, r.w, 1), index);
    }
}

/// `s` in the middle of `r`.
fn label(p: &mut Painter, r: Rect, s: &str, index: u8) {
    let x = r.x + (r.w - s.len() as i32 * CHAR) / 2;
    p.words(x, r.y + (r.h - 16) / 2, s, index);
}

/// A row of leaning segments, `share` of them lit: amber when low, magenta
/// when nearly out.
fn meter(p: &mut Painter, x: i32, y: i32, share: f32) {
    let lit = (share.clamp(0.0, 1.0) * SEGMENTS as f32).ceil() as i32;
    let colour = match lit {
        0..=2 => WARN,
        3..=5 => HOT,
        _ => INK,
    };
    for i in 0..SEGMENTS {
        slant(
            p,
            Rect::new(x + i * 11, y, 9, 10),
            if i < lit { colour } else { FAINT },
        );
    }
}

/// Health, top left.
fn vitals(p: &mut Painter, health: f32) {
    let r = Rect::new(GAP, GAP, 240, 30);
    plate(p, r, 8, PLATE, true, STROKE);
    p.words(r.x + 12, r.y + 7, "Health", DIM);
    meter(p, r.x + 74, r.y + 10, health / FULL_HEALTH);
    p.words(
        r.x + 196,
        r.y + 7,
        &format!("{:>3.0}", health.max(0.0)),
        INK,
    );
}

/// A tape of bearings sliding under a mark, below the health.
fn compass(p: &mut Painter, yaw: f32) {
    let r = Rect::new(GAP, GAP + 34, 112, 20);
    plate(p, r, 8, PLATE, true, STROKE);
    let (mid, facing) = (r.x + r.w / 2, bearing(yaw));
    for k in 0..24usize {
        let off = (k as f32 * 15.0 - facing + 180.0).rem_euclid(360.0) - 180.0;
        if off.abs() > 46.0 {
            continue;
        }
        let x = mid + off.round() as i32;
        if k % 6 == 0 {
            let (letter, colour) = (["N", "E", "S", "W"][k / 6], if k == 0 { HOT } else { INK });
            p.words(x - 4, r.y, letter, colour);
        } else {
            let tall = if k % 3 == 0 { 6 } else { 3 };
            fill(p, Rect::new(x, r.y + (r.h - tall) / 2, 1, tall), STROKE);
        }
    }
    for d in 0..3 {
        fill(p, Rect::new(mid - d, r.y + r.h - 3 + d, 2 * d + 1, 1), HOT);
    }
}

/// The belt along the bottom: a cell to a number key, lit round the item in
/// hand.
fn belt(p: &mut Painter, belt: Rect, held: &Inventory, icons: &[Picture], in_hand: Option<u32>) {
    for (slot, bound) in held.bar().iter().enumerate() {
        let r = belt.cells(CELL as i32, (slot as i32, 0), (1, 1)).inset(1);
        let edge = if bound.is_some() && *bound == in_hand {
            HOT
        } else {
            STROKE
        };
        plate(p, r, 7, PLATE, true, edge);
        if let Some(entry) = bound.and_then(|id| held.get(id)) {
            p.picture(icon(icons, entry.stack.def), r.inset(2));
            tally(p, r, &entry.stack);
        }
        let digit = ((slot + 1) % 10).to_string();
        p.words_fine(2 * (r.x + 4), 2 * (r.y + r.h - 14), &digit, DIM, 1.5);
    }
}

/// In the top right of `r`, the rounds in a gun, or how many a stack of
/// more than one holds.
fn tally(p: &mut Painter, r: Rect, stack: &Stack) {
    let n = match stack.def.gun {
        Some(_) => stack.rounds.unwrap_or(0),
        None if stack.count > 1 => stack.count,
        None => return,
    };
    let n = n.to_string();
    let x = 2 * (r.x + r.w - 5) - (n.len() as f32 * CHAR as f32 * 1.5) as i32;
    p.words_fine(x, 2 * (r.y + 3), &n, INK, 1.5);
}

/// The step of `ramp` nearest tone `t` at `(x, y)`, dithered between the two
/// steps `t` lies between.
fn toned(p: &mut Painter, x: i32, y: i32, ramp: u8, t: f32) {
    let step = t + bayer(x as usize & 3, y as usize & 3);
    p.put(x, y, ink(ramp, step.clamp(1.0, 15.0) as u8));
}

/// One of a scope's adjuster caps, seen from behind as a knurled block:
/// lit along its upper and left edges, its grooves across `r` or down it.
fn cap(p: &mut Painter, r: Rect, upright: bool) {
    for dy in 0..r.h {
        for dx in 0..r.w {
            let groove = if upright { dy } else { dx } / 2 % 2 == 0;
            let lit = match (dx, dy) {
                (0, _) | (_, 0) => 2.0,
                _ if dx == r.w - 1 || dy == r.h - 1 => -1.4,
                _ => 0.0,
            };
            let t = 2.6 + lit + if groove { 0.7 } else { -0.5 };
            toned(p, r.x + dx, r.y + dy, METAL, t);
        }
    }
}

/// A compact prism scope about its glass, seen from behind: the rubber of
/// its eyepiece and the barrel round that, an adjuster cap above with the
/// lit end of its fibre over it and another cap to the right, and the shade
/// the eyepiece casts in the glass; in the glass the mark it is aimed by,
/// rungs below that for a shot's drop, and the metres to what it is on.
fn scope(p: &mut Painter, range: Option<f32>) {
    let (x, y) = (p.w as i32 / 2, p.h as i32 / 2);
    let glass = (GLASS * p.h as f32) as i32;
    let (u, wall) = (glass / 12, glass / 4);
    let rim = glass + wall;
    let housing = Rect::new(x - u, y - rim - 3 * u, 2 * u, 2 * u);
    for dy in 0..housing.h {
        for dx in 0..housing.w {
            let (at, edge) = ((housing.x + dx, housing.y + dy), dx == 0 || dx == housing.w - 1);
            match dy {
                _ if edge || dy == 0 => toned(p, at.0, at.1, METAL, 1.6 + f32::from(dy == 0)),
                _ => toned(p, at.0, at.1, FIBRE, 12.5 - dy as f32 * 3.0 / housing.h as f32),
            }
        }
    }
    cap(p, Rect::new(x - 3 * u, y - rim - 2 * u, 6 * u, 3 * u), false);
    cap(p, Rect::new(x + rim - u, y - 3 * u, 3 * u, 6 * u), true);
    for dy in -rim..=rim {
        for dx in -rim..=rim {
            let r = ((dx * dx + dy * dy) as f32).sqrt();
            let (off, part) = (r as i32 - glass, (r - glass as f32) / wall as f32);
            let (at, fine) = ((x + dx, y + dy), (2 * (x + dx), 2 * (y + dy)));
            // How squarely this part of the ring faces the light.
            let lit = (dx as f32 * LIGHT.0 + dy as f32 * LIGHT.1) / r.max(1.0);
            match off {
                _ if off < -2 * u || off > wall => {}
                _ if off < -u => p.put_fine(fine.0, fine.1, BLACK),
                _ if off < 0 => {
                    p.put_fine(fine.0, fine.1, BLACK);
                    p.put_fine(fine.0 + 1, fine.1 + 1, BLACK);
                }
                // The lip of the eyepiece, and the rubber falling away from
                // it toward the glass: ribbed, and lit from underneath.
                _ if part < 0.06 => toned(p, at.0, at.1, RUBBER, 4.4 + 2.2 * lit),
                _ if part < 0.42 => {
                    let rib = if off % 3 == 0 { 0.7 } else { 0.0 };
                    toned(p, at.0, at.1, RUBBER, 2.1 - 1.1 * lit + rib);
                }
                _ if part < 0.5 => p.put(at.0, at.1, BLACK),
                _ if part < 0.94 => {
                    let round = 1.0 - ((part - 0.72) / 0.22).powi(2);
                    toned(p, at.0, at.1, METAL, 1.8 + 2.4 * lit + 1.2 * round);
                }
                _ => toned(p, at.0, at.1, METAL, 1.2 + 0.8 * lit),
            }
        }
    }
    for side in [-1, 1] {
        fill(p, Rect::new(x + side * 5 * u - 2 * u, y, 4 * u, 1), DIM);
    }
    fill(p, Rect::new(x, y + 2 * u, 1, 6 * u), DIM);
    for rung in 1..4 {
        let (half, down) = ((5 - rung) * u / 3, 2 * (1 + rung) * u);
        fill(p, Rect::new(x - half, y + down, 2 * half + 1, 1), INK);
    }
    for d in 0..=u / 2 + 3 {
        for across in [x - d, x + d] {
            fill(p, Rect::new(across, y + d, 1, 2), MARK);
        }
    }
    let far = range.map_or("---".to_string(), |far| format!("{far:.0}m"));
    p.words(x + 3 * u, y + 4 * u, &far, DIM);
}

/// The mark the player aims by, standing `open` wider as recoil builds, and
/// what use would work: its name, if it has one, and what use does to it.
fn sight(p: &mut Painter, open: i32, prompt: Option<(&str, &str)>) {
    let (x, y) = (p.w as i32 / 2, p.h as i32 / 2);
    for d in 4 + open..8 + open {
        for (dx, dy) in [(d, 0), (-d, 0), (0, d), (0, -d)] {
            p.put(x + dx, y + dy, INK);
        }
    }
    let Some((name, does)) = prompt else {
        return;
    };
    for (sx, sy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
        for d in 0..6 {
            p.put(x + sx * (16 - d), y + sy * 16, HOT);
            p.put(x + sx * 16, y + sy * (16 - d), HOT);
        }
    }
    let lines = [(name.to_string(), INK), (format!("E  {does}"), DIM)];
    let said = lines.iter().filter(|(line, _)| !line.is_empty());
    for (k, (line, ink)) in said.enumerate() {
        label(
            p,
            Rect::new(x - 100, y + 24 + k as i32 * LINE, 200, 16),
            line,
            *ink,
        );
    }
}
