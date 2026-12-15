//! Patch Tone: 64 bytes, the same layout for the upper and the lower tone.

use super::Display::{Choice, Offset, Pan, Plain, Stepped, Switch};
use super::{Param, byte};

const WAVEFORMS: &[&str] = &[
    "SAW",
    "SQU",
    "PW-SQU",
    "TRI",
    "SINE",
    "NOISE",
    "FB-OSC",
    "SUPER-SAW",
    "EXT-IN",
];
const LFO_SHAPES: &[&str] = &["TRI", "SIN", "SAW", "SQR", "TRP", "S&H", "RND"];
const SYNC_NOTES: &[&str] = &[
    "16", "12", "8", "4", "2", "1", "3/4", "2/3", "1/2", "3/8", "1/3", "1/4", "3/16", "1/6", "1/8",
    "3/32", "1/12", "1/16", "1/24", "1/32",
];
// As the panel prints them.
const LFO_DESTINATIONS_1: &[&str] = &["PITCH 1", "PW 1", "FILTER", "AUDIO FILTER"];
const LFO_DESTINATIONS_2: &[&str] = &["PITCH 2", "PW 2", "AMP"];
const SIGNED: super::Display = Offset(64);

/// Patch Tone parameters (offsets 00–3F).
pub const PARAMS: &[Param] = &[
    // Oscillator 1
    byte(
        "osc1_waveform",
        "OSC1 Waveform",
        0x00,
        0,
        8,
        Choice(WAVEFORMS),
    ),
    byte("osc1_pitch_wide", "OSC1 Pitch Wide", 0x01, 0, 1, Switch),
    byte(
        "osc1_coarse_tune",
        "OSC1 Coarse Tune",
        0x02,
        28,
        100,
        SIGNED,
    ),
    byte("osc1_fine_tune", "OSC1 Fine Tune", 0x03, 14, 114, SIGNED),
    byte("osc1_pulse_width", "OSC1 Pulse Width", 0x04, 0, 127, Plain),
    byte(
        "osc1_pitch_env_depth",
        "OSC1 Pitch Env Depth",
        0x05,
        1,
        127,
        SIGNED,
    ),
    // Oscillator 2
    byte(
        "osc2_waveform",
        "OSC2 Waveform",
        0x06,
        0,
        8,
        Choice(WAVEFORMS),
    ),
    byte("osc2_pitch_wide", "OSC2 Pitch Wide", 0x07, 0, 1, Switch),
    byte(
        "osc2_coarse_tune",
        "OSC2 Coarse Tune",
        0x08,
        28,
        100,
        SIGNED,
    ),
    byte("osc2_fine_tune", "OSC2 Fine Tune", 0x09, 14, 114, SIGNED),
    byte("osc2_pulse_width", "OSC2 Pulse Width", 0x0A, 0, 127, Plain),
    byte(
        "osc2_pitch_env_depth",
        "OSC2 Pitch Env Depth",
        0x0B,
        1,
        127,
        SIGNED,
    ),
    // Pitch envelope
    byte("pitch_env_attack", "Pitch Env Attack", 0x0C, 0, 127, Plain),
    byte("pitch_env_decay", "Pitch Env Decay", 0x0D, 0, 127, Plain),
    // Mix/mod
    byte(
        "mix_mod_type",
        "MIX/MOD Type",
        0x0E,
        0,
        2,
        Choice(&["MIX", "SYNC", "RING"]),
    ),
    byte("mix_mod_balance", "MIX/MOD Balance", 0x0F, 1, 127, SIGNED),
    byte(
        "mix_mod_low_freq",
        "MIX/MOD Low Freq",
        0x10,
        0,
        2,
        Choice(&["FLAT", "BOOST", "CUT"]),
    ),
    // Filter
    byte(
        "filter_type",
        "Filter Type",
        0x11,
        0,
        3,
        Choice(&["BYPASS", "LPF", "HPF", "BPF"]),
    ),
    byte(
        "filter_slope",
        "Filter Slope",
        0x12,
        0,
        1,
        Choice(&["-12 dB", "-24 dB"]),
    ),
    byte("filter_cutoff", "Filter Cutoff", 0x13, 0, 127, Plain),
    byte(
        "filter_keyfollow",
        "Filter Keyfollow",
        0x14,
        44,
        84,
        Stepped {
            offset: 64,
            step: 10,
        },
    ),
    byte(
        "filter_velocity_sens",
        "Filter Velocity Sens",
        0x15,
        1,
        127,
        SIGNED,
    ),
    byte("filter_resonance", "Filter Resonance", 0x16, 0, 127, Plain),
    byte(
        "filter_env_attack",
        "Filter Env Attack",
        0x17,
        0,
        127,
        Plain,
    ),
    byte("filter_env_decay", "Filter Env Decay", 0x18, 0, 127, Plain),
    byte(
        "filter_env_sustain",
        "Filter Env Sustain",
        0x19,
        0,
        127,
        Plain,
    ),
    byte(
        "filter_env_release",
        "Filter Env Release",
        0x1A,
        0,
        127,
        Plain,
    ),
    byte("filter_env_depth", "Filter Env Depth", 0x1B, 1, 127, SIGNED),
    // Amp
    byte("amp_overdrive", "AMP Overdrive", 0x1C, 0, 1, Switch),
    byte(
        "amp_overdrive_drive",
        "AMP Overdrive Drive",
        0x1D,
        0,
        127,
        Plain,
    ),
    byte("amp_level", "AMP Level", 0x1E, 0, 127, Plain),
    byte(
        "amp_velocity_sens",
        "AMP Velocity Sens",
        0x1F,
        1,
        127,
        SIGNED,
    ),
    byte("amp_pan", "AMP Pan", 0x20, 0, 127, Pan),
    byte("amp_env_attack", "AMP Env Attack", 0x21, 0, 127, Plain),
    byte("amp_env_decay", "AMP Env Decay", 0x22, 0, 127, Plain),
    byte("amp_env_sustain", "AMP Env Sustain", 0x23, 0, 127, Plain),
    byte("amp_env_release", "AMP Env Release", 0x24, 0, 127, Plain),
    // Effect sends
    byte("delay_depth", "Delay Depth", 0x25, 0, 127, Plain),
    byte("reverb_depth", "Reverb Depth", 0x26, 0, 127, Plain),
    // LFO 1
    byte("lfo1_shape", "LFO1 Shape", 0x27, 0, 6, Choice(LFO_SHAPES)),
    byte("lfo1_rate", "LFO1 Rate", 0x28, 0, 127, Plain),
    // The MIDI Implementation prints this switch as "ON, OFF" (0 = ON), but the
    // panel sends 1 when TEMPO SYNC lights up and 0 when it goes off (hardware
    // session 2), so 0 = OFF.
    byte("lfo1_tempo_sync", "LFO1 Tempo Sync", 0x29, 0, 1, Switch),
    byte(
        "lfo1_sync_note",
        "LFO1 Sync Note",
        0x2A,
        0,
        19,
        Choice(SYNC_NOTES),
    ),
    byte("lfo1_fade_time", "LFO1 Fade Time", 0x2B, 0, 127, Plain),
    byte("lfo1_key_trigger", "LFO1 Key Trigger", 0x2C, 0, 1, Switch),
    byte(
        "lfo1_destination_1",
        "LFO1 Destination 1",
        0x2D,
        0,
        3,
        Choice(LFO_DESTINATIONS_1),
    ),
    byte("lfo1_depth_1", "LFO1 Depth 1", 0x2E, 1, 127, SIGNED),
    byte(
        "lfo1_destination_2",
        "LFO1 Destination 2",
        0x2F,
        0,
        2,
        Choice(LFO_DESTINATIONS_2),
    ),
    byte("lfo1_depth_2", "LFO1 Depth 2", 0x30, 1, 127, SIGNED),
    // LFO 2
    byte("lfo2_shape", "LFO2 Shape", 0x31, 0, 6, Choice(LFO_SHAPES)),
    byte("lfo2_rate", "LFO2 Rate", 0x32, 0, 127, Plain),
    // 0 = OFF, as for lfo1_tempo_sync. Session 2 tested LFO 1 only.
    byte("lfo2_tempo_sync", "LFO2 Tempo Sync", 0x33, 0, 1, Switch),
    byte(
        "lfo2_sync_note",
        "LFO2 Sync Note",
        0x34,
        0,
        19,
        Choice(SYNC_NOTES),
    ),
    byte("lfo2_fade_time", "LFO2 Fade Time", 0x35, 0, 127, Plain),
    byte("lfo2_key_trigger", "LFO2 Key Trigger", 0x36, 0, 1, Switch),
    byte(
        "lfo2_destination_1",
        "LFO2 Destination 1",
        0x37,
        0,
        3,
        Choice(LFO_DESTINATIONS_1),
    ),
    byte("lfo2_depth_1", "LFO2 Depth 1", 0x38, 1, 127, SIGNED),
    byte(
        "lfo2_destination_2",
        "LFO2 Destination 2",
        0x39,
        0,
        2,
        Choice(LFO_DESTINATIONS_2),
    ),
    byte("lfo2_depth_2", "LFO2 Depth 2", 0x3A, 1, 127, SIGNED),
    // Controllers and voicing
    byte("pitch_bend_range", "Pitch Bend Range", 0x3B, 0, 24, Plain),
    byte("octave_shift", "Octave Shift", 0x3C, 61, 67, SIGNED),
    byte("portamento", "Portamento", 0x3D, 0, 1, Switch),
    byte("portamento_time", "Portamento Time", 0x3E, 0, 127, Plain),
    byte(
        "mono_solo",
        "Mono/Solo",
        0x3F,
        0,
        2,
        Choice(&["POLY", "SOLO+LEGATO", "SOLO"]),
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{PatchBlock, PatchSlot, Tone, UserPatch};
    use crate::params::{address, check_table, find};

    fn param(id: &str) -> &'static Param {
        find(PARAMS, id).unwrap()
    }

    #[test]
    fn table_covers_a_tone_exactly() {
        check_table(PARAMS, 0x40, 0..0);
        assert_eq!(PARAMS.len(), 64);
    }

    #[test]
    fn upper_osc1_waveform_is_at_10_00_01_00() {
        // A DT1 to this address sets the upper tone's OSC1 waveform.
        let address = address(
            PatchSlot::Temporary,
            PatchBlock::Tone(Tone::Upper),
            param("osc1_waveform"),
        );
        assert_eq!(address.bytes(), [0x10, 0x00, 0x01, 0x00]);
    }

    #[test]
    fn lower_tone_parameters_live_in_the_second_tone_block() {
        let user_1 = PatchSlot::User(UserPatch::new(1).unwrap());
        let address = address(
            user_1,
            PatchBlock::Tone(Tone::Lower),
            param("filter_cutoff"),
        );
        assert_eq!(address.bytes(), [0x20, 0x00, 0x02, 0x13]);
    }

    #[test]
    fn oscillators_can_use_the_external_input() {
        assert_eq!(param("osc1_waveform").format(8), "EXT-IN");
        assert_eq!(param("osc2_waveform").format(8), "EXT-IN");
    }

    #[test]
    fn tuning_ranges_match_the_panel() {
        let coarse = param("osc1_coarse_tune");
        assert_eq!(
            (coarse.format(28), coarse.format(100)),
            ("-36".into(), "+36".into())
        );
        let fine = param("osc1_fine_tune");
        assert_eq!(
            (fine.format(14), fine.format(114)),
            ("-50".into(), "+50".into())
        );
    }

    #[test]
    fn keyfollow_runs_from_minus_200_to_plus_200() {
        let keyfollow = param("filter_keyfollow");
        assert_eq!(keyfollow.format(44), "-200");
        assert_eq!(keyfollow.format(64), "0");
        assert_eq!(keyfollow.format(84), "+200");
    }

    #[test]
    fn pan_and_lfo_destinations_read_as_on_the_panel() {
        let pan = param("amp_pan");
        assert_eq!(
            (pan.format(0), pan.format(64), pan.format(127)),
            ("L64".into(), "C".into(), "R63".into())
        );
        assert_eq!(param("lfo1_destination_1").format(3), "AUDIO FILTER");
        assert_eq!(param("lfo2_destination_2").format(0), "PITCH 2");
    }

    #[test]
    fn lfo_tempo_sync_reads_0_as_off() {
        assert_eq!(param("lfo1_tempo_sync").format(0), "OFF");
        assert_eq!(param("lfo2_tempo_sync").format(1), "ON");
    }

    #[test]
    fn osc2_mirrors_osc1_six_bytes_later() {
        assert_mirrored("osc1_", "osc2_", 6);
    }

    #[test]
    fn lfo2_mirrors_lfo1_ten_bytes_later() {
        assert_mirrored("lfo1_", "lfo2_", 10);
    }

    fn assert_mirrored(first: &str, second: &str, distance: u8) {
        let firsts: Vec<_> = PARAMS.iter().filter(|p| p.id.starts_with(first)).collect();
        assert!(!firsts.is_empty());
        for original in firsts {
            let twin = param(&original.id.replacen(first, second, 1));
            assert_eq!(twin.offset, original.offset + distance, "{}", twin.id);
            assert_eq!(
                (twin.encoding, twin.min, twin.max, twin.display),
                (
                    original.encoding,
                    original.min,
                    original.max,
                    original.display
                ),
                "{}",
                twin.id
            );
        }
    }
}
