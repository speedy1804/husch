//! Bildlaufleiste: wo der Griff steht und wohin ihn die Maus zieht.
//! Laengen in DIP, die Position im Inhalt in der Einheit des Aufrufers (DIP oder Zeilen).

pub struct Bar {
    top: f32,
    room: f32,
    pub len: f32,
    /// Weiteste Position im Inhalt
    max: f32,
}

impl Bar {
    /// Nichts, wenn alles auf einmal zu sehen ist.
    pub fn new(top: f32, room: f32, shown: f32, total: f32) -> Option<Bar> {
        (total > shown).then(|| Bar {
            top,
            room,
            len: (room * shown / total).max(24.0),
            max: total - shown,
        })
    }

    /// Oberkante des Griffs
    pub fn y(&self, at: f32) -> f32 {
        self.top + (self.room - self.len) * (at / self.max).clamp(0.0, 1.0)
    }

    /// Wo im Griff die Maus anfasst. Neben dem Griff springt er mit der Mitte unter die Maus.
    pub fn grab(&self, at: f32, y: f32) -> f32 {
        let inside = y - self.y(at);
        if (0.0..=self.len).contains(&inside) {
            inside
        } else {
            self.len / 2.0
        }
    }

    /// Position im Inhalt, wenn die Maus bei `y` steht und den Griff bei `grab` haelt
    pub fn pull(&self, grab: f32, y: f32) -> f32 {
        ((y - grab - self.top) / (self.room - self.len)).clamp(0.0, 1.0) * self.max
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drags() {
        assert!(Bar::new(0.0, 100.0, 10.0, 10.0).is_none());
        let b = Bar::new(50.0, 100.0, 10.0, 20.0).unwrap();
        assert_eq!((b.len, b.y(0.0), b.y(10.0)), (50.0, 50.0, 100.0));
        // Anfassen allein bewegt nichts.
        let g = b.grab(4.0, 80.0);
        assert!((b.pull(g, 80.0) - 4.0).abs() < 0.001);
        assert_eq!((b.pull(g, -500.0), b.pull(g, 900.0)), (0.0, 10.0));
        // Klick neben den Griff
        assert_eq!(b.pull(b.grab(0.0, 125.0), 125.0), 10.0);
        // Sehr lange Listen behalten einen greifbaren Griff.
        assert_eq!(Bar::new(0.0, 100.0, 1.0, 1000.0).unwrap().len, 24.0);
    }
}
