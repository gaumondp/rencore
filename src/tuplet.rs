// Port of Enc2MusicXML, copyright (C) 2018 Leon Vinken, which builds on enc2ly by
// Felipe E. F. de Castro. GNU General Public License, version 3 or (at your option)
// any later version.

//! Decides where tuplet brackets start and stop within a voice.

use crate::duration::bracket_values;
use crate::mxml::TupletState;

/// Follows the notes of one voice in one measure.
///
/// Encore stores a ratio per note, not per bracket (see the format notes on
/// tuplets), so the groups are rebuilt: a bracket holds `normal` plain
/// values and is full when its members add up to that.
#[derive(Debug, Default)]
pub(crate) struct TupletHandler {
    in_tuplet: bool,
    /// Ratio of the open bracket.
    ratio: (i32, i32),
    /// Ticks of the members of the open bracket so far.
    sum: i32,
}

impl TupletHandler {
    /// Takes the next note or rest of the voice and says what to write for it.
    ///
    /// A 3:2 bracket of sixteenths is 2 x 60 = 120 ticks, so notes of 80 and
    /// 40 ticks fill it; three eighth triplets of 80 fill 2 x 120 = 240.
    pub(crate) fn new_note(&mut self, actual: i32, normal: i32, duration: i32) -> TupletState {
        if actual <= 0 || normal <= 0 {
            if self.in_tuplet {
                self.close();
                return TupletState::Stop;
            }
            return TupletState::None;
        }
        let mut state = TupletState::None;
        if !self.in_tuplet {
            state = TupletState::Start;
        } else if self.ratio != (actual, normal) || self.sum > normal * bracket_values()[0] {
            // Another ratio, or a bracket that never filled: start afresh.
            state = TupletState::StopStart;
            self.sum = 0;
        }
        self.in_tuplet = true;
        self.ratio = (actual, normal);
        self.sum += duration;
        if bracket_values().iter().any(|&v| self.sum == normal * v) {
            let was_start = state == TupletState::Start;
            self.close();
            // A one-note bracket would be left open: write none.
            return if was_start {
                TupletState::None
            } else {
                TupletState::Stop
            };
        }
        state
    }

    /// True while a bracket is open.
    pub(crate) fn needs_close(&self) -> bool {
        self.in_tuplet
    }

    pub(crate) fn close(&mut self) {
        self.in_tuplet = false;
        self.sum = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_eighth_triplets_make_one_bracket() {
        let mut th = TupletHandler::default();
        let states: Vec<_> = [80, 80, 80].iter().map(|&d| th.new_note(3, 2, d)).collect();
        assert_eq!(states, [TupletState::Start, TupletState::None, TupletState::Stop]);
        assert!(!th.needs_close());
    }

    #[test]
    fn a_long_and_a_short_sixteenth_triplet_make_one_bracket() {
        // 80 + 40 ticks fill 3:2 of sixteenths (2 x 60): the swing shape that
        // made the original tool write unbalanced brackets.
        let mut th = TupletHandler::default();
        let states: Vec<_> = [80, 40, 80, 40].iter().map(|&d| th.new_note(3, 2, d)).collect();
        assert_eq!(
            states,
            [
                TupletState::Start,
                TupletState::Stop,
                TupletState::Start,
                TupletState::Stop
            ]
        );
    }

    #[test]
    fn a_plain_note_closes_an_open_bracket() {
        let mut th = TupletHandler::default();
        assert_eq!(th.new_note(3, 2, 80), TupletState::Start);
        assert_eq!(th.new_note(0, 0, 240), TupletState::Stop);
        assert!(!th.needs_close());
    }

    #[test]
    fn a_new_ratio_restarts_the_bracket() {
        let mut th = TupletHandler::default();
        assert_eq!(th.new_note(3, 2, 80), TupletState::Start);
        assert_eq!(th.new_note(5, 4, 48), TupletState::StopStart);
    }
}
