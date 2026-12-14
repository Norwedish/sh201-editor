//! Control Change numbers of the panel controls (SH-201 Owner's Manual,
//! "Control change message list", as transcribed in the research notes).

use crate::map::{PatchBlock, Tone};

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
/// Not mapped: CC 2 and 4 (audio filter cutoff and resonance) have no
/// address in the patch map.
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
}
