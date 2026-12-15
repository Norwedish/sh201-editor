//! The audio filter of EXT IN. Only Control Changes reach it: CC 2 sets its
//! cutoff and CC 4 its resonance, and the CC value is the setting (Owner's
//! Manual, "Control change message list"). It has no address in the synth's
//! memory and is not stored in the patch (Owner's Manual, "AUDIO FILTER"),
//! so it cannot be read. Its other controls, such as TYPE and FILTER ON,
//! cannot be reached from outside.

use crate::params::{Display, Param, byte};

/// The parameters that CC 2 and CC 4 set. Their offsets mean nothing: they
/// have no address.
pub const PARAMS: &[Param] = &[
    byte("cutoff", "Audio Filter Cutoff", 0, 0, 127, Display::Plain),
    byte(
        "resonance",
        "Audio Filter Resonance",
        1,
        0,
        127,
        Display::Plain,
    ),
];

/// The CC numbers of [`PARAMS`], in its order.
const CC_NUMBERS: [u8; PARAMS.len()] = [2, 4];

/// A Control Change on MIDI channel 1; the channel is added to it.
const CONTROL_CHANGE: u8 = 0xB0;

/// The parameter a CC number sets, if any.
pub fn target(cc: u8) -> Option<&'static Param> {
    PARAMS.get(CC_NUMBERS.iter().position(|&number| number == cc)?)
}

/// The CC number that sets one of [`PARAMS`].
pub fn cc_for(param: &Param) -> Option<u8> {
    CC_NUMBERS.get(index(param)?).copied()
}

/// The Control Change on MIDI channel `channel` (0 to 15 for channels 1 to
/// 16) that sets one of [`PARAMS`] to `value`. `None` for another parameter,
/// a value outside its range, or a channel above 15.
pub fn message(channel: u8, param: &Param, value: u16) -> Option<[u8; 3]> {
    let cc = cc_for(param)?;
    let value = u8::try_from(value)
        .ok()
        .filter(|_| (param.min..=param.max).contains(&value))?;
    (channel < 16).then_some([CONTROL_CHANGE | channel, cc, value])
}

fn index(param: &Param) -> Option<usize> {
    PARAMS.iter().position(|candidate| candidate == param)
}

/// The audio filter's settings. They start at 0, the minimum of each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AudioFilter {
    values: [u8; PARAMS.len()],
}

impl AudioFilter {
    /// The value of one of [`PARAMS`].
    pub fn get(&self, param: &Param) -> Option<u16> {
        self.values
            .get(index(param)?)
            .map(|&value| u16::from(value))
    }

    /// Sets one of [`PARAMS`]. Returns `false`, and changes nothing, for
    /// another parameter or a value outside its range.
    pub fn set(&mut self, param: &Param, value: u16) -> bool {
        let fits = (param.min..=param.max).contains(&value);
        let slot = index(param).and_then(|index| self.values.get_mut(index));
        match (slot, u8::try_from(value)) {
            (Some(slot), Ok(value)) if fits => {
                *slot = value;
                true
            }
            _ => false,
        }
    }

    /// Applies a Control Change, and returns the parameter it set if it is
    /// one of the audio filter's.
    pub fn control_change(&mut self, cc: u8, value: u8) -> Option<&'static Param> {
        let param = target(cc)?;
        self.set(param, u16::from(value)).then_some(param)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cc;
    use crate::params::{find, tone};

    fn cutoff() -> &'static Param {
        find(PARAMS, "cutoff").unwrap()
    }

    fn resonance() -> &'static Param {
        find(PARAMS, "resonance").unwrap()
    }

    #[test]
    fn cc_2_sets_the_cutoff_and_cc_4_the_resonance() {
        assert_eq!((cutoff().min, cutoff().max), (0, 127));
        assert_eq!(target(2), Some(cutoff()));
        assert_eq!(target(4), Some(resonance()));
        assert_eq!(target(74), None);
        assert_eq!((cc_for(cutoff()), cc_for(resonance())), (Some(2), Some(4)));
        // Neither CC sets a parameter of the patch.
        assert_eq!((cc::target(2), cc::target(4)), (None, None));
    }

    #[test]
    fn holds_what_its_control_changes_set() {
        let mut filter = AudioFilter::default();
        assert_eq!(filter.get(cutoff()), Some(0));
        assert_eq!(filter.control_change(2, 127), Some(cutoff()));
        assert_eq!(filter.control_change(4, 30), Some(resonance()));
        assert_eq!(filter.control_change(74, 99), None);
        assert_eq!(
            (filter.get(cutoff()), filter.get(resonance())),
            (Some(127), Some(30))
        );
    }

    #[test]
    fn takes_only_its_own_parameters_within_their_range() {
        let mut filter = AudioFilter::default();
        assert!(filter.set(resonance(), 64));
        assert!(!filter.set(resonance(), 128));
        let other = find(tone::PARAMS, "filter_cutoff").unwrap();
        assert!(!filter.set(other, 10));
        assert_eq!(filter.get(other), None);
        assert_eq!(filter.get(resonance()), Some(64));
    }

    #[test]
    fn a_setting_goes_out_as_its_control_change_on_a_channel() {
        assert_eq!(message(0, cutoff(), 127), Some([0xB0, 2, 127]));
        assert_eq!(message(15, resonance(), 5), Some([0xBF, 4, 5]));
        assert_eq!(message(16, resonance(), 5), None);
        assert_eq!(message(0, resonance(), 128), None);
        let other = find(tone::PARAMS, "filter_cutoff").unwrap();
        assert_eq!(message(0, other, 10), None);
    }
}
