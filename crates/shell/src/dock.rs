//! Where the pills that hold native windows ended up on the main screen.
use std::sync::Mutex;
use windows::Win32::Foundation::RECT;

static PLACES: Mutex<[Option<RECT>; 3]> = Mutex::new([None; 3]);

pub fn publish(places: [Option<RECT>; 3]) {
    *PLACES.lock().unwrap() = places;
}

/// 0 the prompt, 1 the files button, 2 the black hole.
pub fn get(i: usize) -> Option<RECT> {
    PLACES.lock().unwrap()[i]
}
