//! Control Change numbers of the panel controls (SH-201 Owner's Manual,
//! "Control change message list", as transcribed in the research notes),
//! and how the SH-201 turns their values into raw parameter values.

use crate::map::{PatchBlock, Tone};
use crate::params::Param;

/// The patch parameter a Control Change number controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CcTarget {
    pub block: PatchBlock,
    /// Parameter id in the block's table.
    pub param: &'static str,
}

const fn upper(param: &'static str) -> CcTarget {
    CcTarget {
        block: PatchBlock::Tone(Tone::Upper),
        param,
    }
}

// The MIDI Implementation chart does not list CC 102–119, which the Owner's
// Manual uses for several lower-tone parameters. Hardware session 2 confirmed
// 102, 104, 106, 110 and 114; HW-UNVERIFIED for the others.
const fn lower(param: &'static str) -> CcTarget {
    CcTarget {
        block: PatchBlock::Tone(Tone::Lower),
        param,
    }
}

/// CC numbers of the panel controls. The Owner's Manual's "Pitch" and
/// "Detune" are read as coarse and fine tune.
///
/// Not here: CC 2 and 4 set the audio filter, which is not part of the
/// patch ([`crate::audio_filter`]).
pub const CC_MAP: &[(u8, CcTarget)] = &[
    // Oscillator 1
    (20, upper("osc1_coarse_tune")),
    (78, lower("osc1_coarse_tune")),
    (76, upper("osc1_fine_tune")),
    (79, lower("osc1_fine_tune")),
    (3, upper("osc1_pulse_width")),
    (80, lower("osc1_pulse_width")),
    (24, upper("osc1_pitch_env_depth")),
    (70, lower("osc1_pitch_env_depth")),
    // Oscillator 2
    (21, upper("osc2_coarse_tune")),
    (85, lower("osc2_coarse_tune")),
    (77, upper("osc2_fine_tune")),
    (86, lower("osc2_fine_tune")),
    (95, upper("osc2_pulse_width")),
    (87, lower("osc2_pulse_width")),
    (25, upper("osc2_pitch_env_depth")),
    (88, lower("osc2_pitch_env_depth")),
    // Pitch envelope
    (26, upper("pitch_env_attack")),
    (89, lower("pitch_env_attack")),
    (27, upper("pitch_env_decay")),
    (90, lower("pitch_env_decay")),
    // Mix/mod
    (8, upper("mix_mod_balance")),
    (9, lower("mix_mod_balance")),
    // Filter
    (74, upper("filter_cutoff")),
    (102, lower("filter_cutoff")),
    (30, upper("filter_keyfollow")),
    (103, lower("filter_keyfollow")),
    (71, upper("filter_resonance")),
    (104, lower("filter_resonance")),
    (82, upper("filter_env_attack")),
    (105, lower("filter_env_attack")),
    // The Owner's Manual prints 88, which it also uses for the lower OSC2 pitch
    // env depth. Hardware session 2 confirmed 83: the decay slider sends it alone.
    (83, upper("filter_env_decay")),
    (106, lower("filter_env_decay")),
    (28, upper("filter_env_sustain")),
    (107, lower("filter_env_sustain")),
    (29, upper("filter_env_release")),
    (108, lower("filter_env_release")),
    (81, upper("filter_env_depth")),
    (109, lower("filter_env_depth")),
    // Amp
    (14, upper("amp_level")),
    (15, lower("amp_level")),
    (73, upper("amp_env_attack")),
    (110, lower("amp_env_attack")),
    (75, upper("amp_env_decay")),
    (111, lower("amp_env_decay")),
    (31, upper("amp_env_sustain")),
    (112, lower("amp_env_sustain")),
    (72, upper("amp_env_release")),
    (113, lower("amp_env_release")),
    // Effect sends
    (93, upper("delay_depth")),
    (94, lower("delay_depth")),
    (91, upper("reverb_depth")),
    (92, lower("reverb_depth")),
    // LFOs
    (16, upper("lfo1_rate")),
    (114, lower("lfo1_rate")),
    (18, upper("lfo1_depth_1")),
    (115, lower("lfo1_depth_1")),
    (19, upper("lfo1_depth_2")),
    (116, lower("lfo1_depth_2")),
    (17, upper("lfo2_rate")),
    (117, lower("lfo2_rate")),
    (22, upper("lfo2_depth_1")),
    (118, lower("lfo2_depth_1")),
    (23, upper("lfo2_depth_2")),
    (119, lower("lfo2_depth_2")),
    // Effects, shared by both tones
    (
        12,
        CcTarget {
            block: PatchBlock::Delay,
            param: "time",
        },
    ),
    (
        13,
        CcTarget {
            block: PatchBlock::Reverb,
            param: "time",
        },
    ),
];

/// The patch parameter a CC number controls, if any.
pub fn target(cc: u8) -> Option<CcTarget> {
    CC_MAP
        .iter()
        .find(|(number, _)| *number == cc)
        .map(|(_, target)| *target)
}

/// The CC number of a patch parameter, if it has one.
pub fn cc_for(block: PatchBlock, param: &str) -> Option<u8> {
    CC_MAP
        .iter()
        .find(|(_, target)| target.block == block && target.param == param)
        .map(|(number, _)| *number)
}

// The first CC value of each raw step, from the parameter's minimum up, for
// the ranges where the SH-201 does not take the CC value as the raw value.
// Measured in hardware session 2, part D (`midi_check ccmap`), on the upper
// tone's Filter Keyfollow, OSC1 Coarse Tune and OSC1 Fine Tune. The SH-201
// keeps a wide middle step around CC 64, so a centred knob reads 0.
// HW-UNVERIFIED: that the other parameters with the same range, such as
// OSC2's and the lower tone's, use the same steps.

/// Raw 44-84 (Filter Keyfollow): three CC values per step.
const KEYFOLLOW_STEPS: [u8; 41] = [
    0, 4, 7, 10, 13, 16, 19, 22, 25, 28, 31, 34, 37, 40, 43, 46, 49, 52, 55, 58, 61, 68, 71, 74,
    77, 80, 83, 86, 89, 92, 95, 98, 101, 104, 107, 110, 113, 116, 119, 122, 125,
];

/// Raw 28-100 (Coarse Tune).
const COARSE_TUNE_STEPS: [u8; 73] = [
    0, 2, 4, 6, 8, 10, 12, 14, 15, 17, 18, 20, 21, 23, 25, 27, 29, 31, 33, 35, 36, 38, 39, 41, 42,
    44, 46, 48, 50, 52, 54, 55, 57, 58, 60, 62, 63, 66, 67, 69, 71, 72, 74, 75, 77, 79, 81, 83, 85,
    87, 88, 90, 91, 93, 94, 96, 98, 100, 102, 104, 106, 108, 109, 111, 112, 114, 115, 117, 119,
    121, 123, 125, 127,
];

/// Raw 14-114 (Fine Tune).
const FINE_TUNE_STEPS: [u8; 101] = [
    0, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 15, 16, 17, 18, 19, 21, 22, 23, 24, 25, 27, 28, 29, 30,
    31, 33, 34, 35, 36, 37, 39, 40, 41, 42, 43, 45, 46, 47, 48, 49, 51, 52, 53, 54, 56, 57, 59, 60,
    62, 63, 66, 67, 69, 70, 72, 73, 75, 76, 77, 78, 80, 81, 82, 83, 84, 86, 87, 88, 89, 90, 92, 93,
    94, 95, 96, 98, 99, 100, 101, 102, 104, 105, 106, 107, 108, 110, 111, 112, 113, 114, 116, 117,
    118, 119, 120, 122, 123, 124, 125, 126,
];

/// The measured steps of a parameter's range, if the SH-201 does not take
/// the CC value as the raw value.
fn steps(param: &Param) -> Option<&'static [u8]> {
    match (param.min, param.max) {
        (44, 84) => Some(&KEYFOLLOW_STEPS),
        (28, 100) => Some(&COARSE_TUNE_STEPS),
        (14, 114) => Some(&FINE_TUNE_STEPS),
        _ => None,
    }
}

/// The raw value the SH-201 stores when a Control Change sets `param` to
/// `value`, and the raw value behind a CC that it sends. For raw 0–127 that
/// is the CC value, for raw 1–127 at least 1, and for the other ranges the
/// measured steps.
pub fn raw_value(param: &Param, value: u8) -> u16 {
    match steps(param) {
        Some(steps) => {
            // The first step starts at CC 0, so a step is always found; there
            // are at most 128.
            let step = steps.iter().rposition(|&first| first <= value).unwrap_or(0);
            param.min + step as u16
        }
        None => u16::from(value).clamp(param.min, param.max),
    }
}

/// A CC value that sets `param` to the raw value `raw`: the first CC value
/// of its step. `None` outside the parameter's range.
pub fn cc_value(param: &Param, raw: u16) -> Option<u8> {
    if !(param.min..=param.max).contains(&raw) {
        return None;
    }
    match steps(param) {
        Some(steps) => steps.get(usize::from(raw - param.min)).copied(),
        None => u8::try_from(raw).ok().filter(|&value| value <= 0x7F),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{PatchBlock, Tone};
    use crate::params::{find, table};

    const UPPER: PatchBlock = PatchBlock::Tone(Tone::Upper);

    #[test]
    fn cc_numbers_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for (cc, _) in CC_MAP {
            assert!(seen.insert(cc), "CC {cc} appears twice");
        }
    }

    #[test]
    fn every_target_exists_in_its_parameter_table() {
        for (cc, target) in CC_MAP {
            assert!(
                find(table(target.block), target.param).is_some(),
                "CC {cc}: no parameter {} in {:?}",
                target.param,
                target.block
            );
        }
    }

    #[test]
    fn knobs_seen_in_hardware_session_1_map_to_upper_tone_parameters() {
        for (cc, param) in [
            (74, "filter_cutoff"),
            (71, "filter_resonance"),
            (82, "filter_env_attack"),
            (83, "filter_env_decay"),
            (19, "lfo1_depth_2"),
        ] {
            assert_eq!(
                target(cc),
                Some(CcTarget {
                    block: UPPER,
                    param
                }),
                "CC {cc}"
            );
        }
    }

    #[test]
    fn delay_and_reverb_time_are_global_controls() {
        assert_eq!(
            target(12),
            Some(CcTarget {
                block: PatchBlock::Delay,
                param: "time"
            })
        );
        assert_eq!(
            target(13),
            Some(CcTarget {
                block: PatchBlock::Reverb,
                param: "time"
            })
        );
    }

    #[test]
    fn finds_the_cc_of_a_lower_tone_parameter() {
        assert_eq!(
            cc_for(PatchBlock::Tone(Tone::Lower), "filter_cutoff"),
            Some(102)
        );
    }

    #[test]
    fn controllers_without_a_patch_parameter_are_not_mapped() {
        assert_eq!(target(1), None); // modulation wheel
        assert_eq!(target(120), None);
    }

    fn tone_param(id: &str) -> &'static crate::params::Param {
        find(crate::params::tone::PARAMS, id).unwrap()
    }

    #[test]
    fn takes_most_cc_values_as_they_are() {
        let cutoff = tone_param("filter_cutoff");
        assert_eq!(raw_value(cutoff, 0), 0);
        assert_eq!(raw_value(cutoff, 127), 127);
        assert_eq!(cc_value(cutoff, 77), Some(77));
        // Raw 1-127: CC 0 and 1 both give 1 (hardware session 2, part D).
        let depth = tone_param("filter_env_depth");
        assert_eq!(raw_value(depth, 0), 1);
        assert_eq!(raw_value(depth, 1), 1);
        assert_eq!(raw_value(depth, 2), 2);
    }

    /// Pairs of CC value and raw value from `midi_check ccmap` (hardware
    /// session 2, part D).
    fn assert_measured(param: &'static crate::params::Param, pairs: &[(u8, u16)]) {
        for &(cc, raw) in pairs {
            assert_eq!(raw_value(param, cc), raw, "{} at CC value {cc}", param.id);
        }
    }

    #[test]
    fn maps_keyfollow_as_measured() {
        assert_measured(
            tone_param("filter_keyfollow"),
            &[
                (0, 44),
                (3, 44),
                (4, 45),
                (60, 63),
                (61, 64),
                (67, 64),
                (68, 65),
                (124, 83),
                (125, 84),
                (127, 84),
            ],
        );
    }

    #[test]
    fn maps_coarse_and_fine_tune_as_measured() {
        assert_measured(
            tone_param("osc1_coarse_tune"),
            &[
                (0, 28),
                (1, 28),
                (14, 35),
                (15, 36),
                (16, 36),
                (17, 37),
                (63, 64),
                (65, 64),
                (66, 65),
                (126, 99),
                (127, 100),
            ],
        );
        assert_measured(
            tone_param("osc1_fine_tune"),
            &[
                (0, 14),
                (2, 14),
                (3, 15),
                (63, 64),
                (65, 64),
                (66, 65),
                (125, 113),
                (126, 114),
                (127, 114),
            ],
        );
    }

    #[test]
    fn every_raw_value_has_a_cc_value_that_gives_it_back() {
        for (number, target) in CC_MAP {
            let param = find(table(target.block), target.param).unwrap();
            for raw in param.min..=param.max {
                let cc = cc_value(param, raw).unwrap();
                assert_eq!(raw_value(param, cc), raw, "CC {number}, raw {raw}");
            }
        }
    }

    #[test]
    fn a_raw_value_outside_the_range_has_no_cc_value() {
        assert_eq!(cc_value(tone_param("filter_keyfollow"), 43), None);
        assert_eq!(cc_value(tone_param("filter_cutoff"), 128), None);
    }
}
