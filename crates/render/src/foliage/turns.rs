//! Which of the near plants are drawn whole and which by their pictures. A
//! plant turns from one to the other where it crosses into the other's
//! ground, in a moment and by the clock: never by how far it stands alone,
//! which would hold it half turned for as long as the eye stood there.

use std::collections::HashMap;

use scene::PlantRecord;

/// How long a plant takes to turn, seconds.
const TURNS_S: f32 = 0.25;
/// Between its mesh's ground, 0 and under, and its picture's, 1 and over, a
/// plant stays as it is; one so far past either is as that ground has it.
const PAST: f32 = 0.5;
/// How far past, a plant no longer turns: it has.
pub const FAR: f32 = 2.2;
/// How finely a turn is kept: what a plot carries of each plant.
pub const WHOLE_TURN: u32 = 15;

#[derive(Clone, Copy)]
struct Turn {
    /// 0 drawn whole, 1 by its picture.
    at: f32,
    to: f32,
}

/// The plants between the two, as one sight draws them.
#[derive(Default)]
pub struct Turns {
    kept: HashMap<u64, Turn>,
    next: HashMap<u64, Turn>,
    clock_s: f64,
    step: f32,
}

/// What tells a plant from every other, on whichever patch it stands.
fn key(plant: &PlantRecord) -> u64 {
    let [x, y, z, tone] = plant.forward.map(|v| u64::from(v as u16));
    let turned = x | y << 16 | z << 32 | tone << 48;
    turned.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ u64::from(plant.scale.to_bits())
}

impl Turns {
    /// Begins a frame at a time of the world's clock.
    pub fn begin(&mut self, clock_s: f64) {
        self.step = ((clock_s - self.clock_s).max(0.0) as f32 / TURNS_S).min(1.0);
        self.clock_s = clock_s;
        self.kept = core::mem::replace(&mut self.next, core::mem::take(&mut self.kept));
        self.next.clear();
    }

    /// How far a plant has turned to its picture this frame, of
    /// [`WHOLE_TURN`]: `away` is where it stands between the mesh's ground
    /// and the picture's. One first seen has turned already.
    pub fn turn(&mut self, plant: &PlantRecord, away: f32) -> u32 {
        if away >= FAR {
            return WHOLE_TURN;
        }
        let near = away > -PAST && away < 1.0 + PAST;
        if !near && self.kept.is_empty() {
            return if away < 0.5 { 0 } else { WHOLE_TURN };
        }
        let key = key(plant);
        let own = f32::from(u8::from(away >= 0.5));
        let mut turn = (self.kept.get(&key).copied()).unwrap_or(Turn { at: own, to: own });
        if away <= 0.0 || away >= 1.0 {
            turn.to = own;
        }
        turn.at += (turn.to - turn.at).clamp(-self.step, self.step);
        if near || turn.at != turn.to {
            self.next.insert(key, turn);
        }
        (turn.at * WHOLE_TURN as f32).round() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plant(scale: f32) -> PlantRecord {
        PlantRecord {
            scale,
            ..bytemuck::Zeroable::zeroed()
        }
    }

    /// An eye that stops anywhere finds every plant turned one way or the
    /// other a moment later, and as it was where it stopped between the two.
    #[test]
    fn no_plant_stays_half_turned() {
        for stop in [-0.3, 0.01, 0.3, 0.7, 0.99, 1.4] {
            for (from, was) in [(-1.0, 0), (2.0, WHOLE_TURN)] {
                let (mut turns, tree) = (Turns::default(), plant(1.0));
                let mut clock_s = 5.0;
                let mut frame = |away: f32| {
                    clock_s += 1.0 / 60.0;
                    turns.begin(clock_s);
                    turns.turn(&tree, away)
                };
                for k in 0..=60 {
                    frame(from + (stop - from) * k as f32 / 60.0);
                }
                let last = (0..20).map(|_| frame(stop)).last().unwrap();
                let own = match stop {
                    s if s <= 0.0 => 0,
                    s if s >= 1.0 => WHOLE_TURN,
                    _ => was,
                };
                assert_eq!(last, own, "from {from} to {stop}");
            }
        }
    }

    /// A plant turns over some frames, never at once.
    #[test]
    fn a_plant_turns_in_a_moment() {
        let (mut turns, tree) = (Turns::default(), plant(1.0));
        let seen: Vec<u32> = (0..40)
            .map(|k| {
                turns.begin(f64::from(k) / 60.0);
                turns.turn(&tree, if k < 10 { -0.1 } else { 1.1 })
            })
            .collect();
        assert_eq!((seen[9], seen[39]), (0, WHOLE_TURN));
        assert!(seen.windows(2).all(|pair| pair[1].abs_diff(pair[0]) <= 2));
    }

    /// One first seen, as in a picture drawn alone, is one or the other.
    #[test]
    fn a_plant_first_seen_has_turned() {
        for (away, turned) in [(-3.0, 0), (0.4, 0), (0.6, WHOLE_TURN), (9.0, WHOLE_TURN)] {
            let mut turns = Turns::default();
            turns.begin(100.0);
            assert_eq!(turns.turn(&plant(0.7), away), turned);
        }
    }
}
