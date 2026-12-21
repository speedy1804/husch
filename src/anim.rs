//! Kleine Zahlenwerte, die sanft von A nach B laufen. Gezeichnet wird nur,
//! solange etwas laeuft; im Ruhezustand kostet das nichts.
use crate::gfx::ease_at;
use std::time::Instant;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

#[derive(Clone, Copy)]
pub struct Anim {
    from: f32,
    to: f32,
    at: Instant,
    secs: f32,
}

impl Anim {
    pub fn new(v: f32) -> Self {
        Self { from: v, to: v, at: Instant::now(), secs: 0.0 }
    }
    pub fn get(&self) -> f32 {
        if self.active() { ease_at(self.from, self.to, self.secs, self.at.elapsed().as_secs_f32()) } else { self.to }
    }
    pub fn target(&self) -> f32 {
        self.to
    }
    pub fn active(&self) -> bool {
        self.secs > 0.0 && self.at.elapsed().as_secs_f32() < self.secs
    }
    /// Startet vom aktuellen Zwischenwert aus. `secs` = 0 springt sofort.
    pub fn go(&mut self, to: f32, secs: f32) {
        if to != self.to {
            *self = Self { from: self.get(), to, at: Instant::now(), secs };
        }
    }
    /// Laeuft von `from` neu los, auch wenn das Ziel gleich bleibt.
    pub fn restart(&mut self, from: f32, to: f32, secs: f32) {
        *self = Self { from, to, at: Instant::now(), secs };
    }
}

pub fn mix(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f32) -> D2D1_COLOR_F {
    let m = |a: f32, b: f32| a + (b - a) * t;
    D2D1_COLOR_F { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: m(a.a, b.a) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runs_and_settles() {
        let mut a = Anim::new(0.0);
        assert!(!a.active());
        a.go(1.0, 0.0);
        assert_eq!((a.get(), a.active()), (1.0, false));
        a.go(0.0, 0.05);
        assert!(a.active() && a.get() > 0.0);
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert_eq!((a.get(), a.active()), (0.0, false));
    }
}
