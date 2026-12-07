use cy::Game;

const EMBEDDED_PAK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/game.pak"));

fn main() {
    pxl8_desktop::run::<Game>(EMBEDDED_PAK);
}

