//! What the inventory holds: stacks of the catalogue's items.

use crate::items::ItemDef;

use pxl8::inventory::Stackable;

use std::convert::Infallible;

pub const COLS: u8 = 8;
pub const ROWS: u8 = 5;

#[derive(Clone, Copy)]
pub struct Stack {
    pub def: &'static ItemDef,
    pub count: u16,
    /// The rounds in the clip in it, if it is a gun with one in.
    pub rounds: Option<u16>,
}

impl Stack {
    /// One of `def`, a gun loaded.
    pub fn new(def: &'static ItemDef) -> Stack {
        Stack {
            def,
            count: 1,
            rounds: def.gun.as_ref().map(|gun| gun.rounds),
        }
    }
}

impl Stackable for Stack {
    /// Nothing is worn.
    type Slot = Infallible;
    type Order = &'static str;
    const GRID: (u8, u8) = (COLS, ROWS);

    fn size(&self) -> (u8, u8) {
        self.def.size
    }

    fn count(&self) -> u16 {
        self.count
    }

    fn count_mut(&mut self) -> &mut u16 {
        &mut self.count
    }

    fn most(&self) -> u16 {
        self.def.most
    }

    fn same_kind(&self, other: &Stack) -> bool {
        self.def.class == other.def.class
    }

    fn order(&self) -> &'static str {
        self.def.name
    }

    /// Only what can be held in hand.
    fn on_bar(&self) -> bool {
        self.def.gun.is_some()
    }
}

pub type Inventory = pxl8::inventory::Inventory<Stack>;
