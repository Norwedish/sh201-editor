//! The randomizer (V2, `spec/SPEC-randomizer.md`): a seeded generator, the
//! panel's sections with their locks, the usable bounds, and a random patch.
//! Every function is pure: it takes a patch and returns a new one.

use std::collections::BTreeSet;

use crate::map::{PatchBlock, Tone};
use crate::params::{Param, find, table};
use crate::patch::Patch;

/// A small seeded generator (SplitMix64), so a test can repeat a result
/// from its seed. Not for anything that needs to be unpredictable.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A value in `min..=max`, each about equally likely. The bias of the
    /// modulo is below one in 10^14 for these small ranges.
    pub fn between(&mut self, min: u16, max: u16) -> u16 {
        if max <= min {
            return min;
        }
        let span = u64::from(max - min) + 1;
        // The remainder is below `span`, which fits in a u16.
        min + (self.next_u64() % span) as u16
    }
}

/// Where a section is on the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    Patch,
    Settings,
    Upper,
    Lower,
}

/// A section of the panel, which the randomizer can lock.
#[derive(Debug, Clone)]
pub struct Section {
    /// Stable identifier, such as `upper.filter`.
    pub id: String,
    /// The section's title on the panel, such as "Filter".
    pub title: &'static str,
    pub area: Area,
    /// Whether the section is locked when the window opens.
    pub locked_by_default: bool,
    /// The parameters the section shows.
    pub params: Vec<(PatchBlock, &'static Param)>,
}

/// The sections of the PATCH and PATCH SETTINGS areas, as (id, title,
/// locked by default, parameters as (block, id)). Keyboard, Arpeggio and
/// Controllers change how the patch is played rather than how it sounds,
/// so they are locked by default (the owner's choice, 2026-12-21).
const PATCH_SECTIONS: &[PatchSection] = &[
    (
        "patch.keyboard",
        "Keyboard",
        Area::Patch,
        true,
        &[
            (Part::Common, "keyboard_mode"),
            (Part::Common, "keyboard_part"),
            (Part::Common, "split_point"),
            (Part::Common, "tone_balance"),
            (Part::Common, "level"),
        ],
    ),
    (
        "settings.delay",
        "Delay",
        Area::Settings,
        false,
        &[
            (Part::Common, "delay_switch"),
            (Part::Delay, "time"),
            (Part::Delay, "feedback"),
            (Part::Delay, "hf_damp"),
            (Part::Delay, "modulation_rate"),
            (Part::Delay, "modulation_depth"),
            (Part::Upper, "delay_depth"),
            (Part::Lower, "delay_depth"),
        ],
    ),
    (
        "settings.reverb",
        "Reverb",
        Area::Settings,
        false,
        &[
            (Part::Common, "reverb_switch"),
            (Part::Reverb, "time"),
            (Part::Reverb, "pre_delay"),
            (Part::Reverb, "size"),
            (Part::Reverb, "high_cut"),
            (Part::Reverb, "density"),
            (Part::Reverb, "diffusion"),
            (Part::Reverb, "hf_damp_frequency"),
            (Part::Reverb, "hf_damp_gain"),
            (Part::Reverb, "lf_damp_frequency"),
            (Part::Reverb, "lf_damp_gain"),
            (Part::Upper, "reverb_depth"),
            (Part::Lower, "reverb_depth"),
        ],
    ),
    (
        "settings.arpeggio",
        "Arpeggio",
        Area::Settings,
        true,
        &[
            (Part::Common, "arpeggio_switch"),
            (Part::Common, "arpeggio_hold"),
            (Part::Common, "tempo"),
            (Part::Common, "split_arpeggio"),
            (Part::Arpeggio, "grid"),
            (Part::Arpeggio, "motif"),
            (Part::Arpeggio, "duration"),
            (Part::Arpeggio, "octave_range"),
            (Part::Arpeggio, "accent_rate"),
            (Part::Arpeggio, "velocity"),
            (Part::Arpeggio, "end_step"),
        ],
    ),
    (
        "settings.controllers",
        "Controllers",
        Area::Settings,
        true,
        &[
            (Part::Common, "modulation_destination"),
            (Part::Common, "pitch_bend_destination"),
            (Part::Common, "d_beam_destination"),
            (Part::Common, "expression_destination"),
            (Part::Common, "modulation_assign"),
            (Part::Common, "d_beam_assign"),
            (Part::Common, "d_beam_polarity"),
            (Part::Common, "active_expression"),
        ],
    ),
];

/// The sections of each tone, as (id, title, parameters), in the panel's
/// order. The send depths are in Delay and Reverb, as on the panel.
const TONE_SECTIONS: &[(&str, &str, &[&str])] = &[
    (
        "osc1",
        "OSC 1",
        &[
            "osc1_waveform",
            "osc1_pitch_wide",
            "osc1_coarse_tune",
            "osc1_fine_tune",
            "osc1_pulse_width",
        ],
    ),
    (
        "osc2",
        "OSC 2",
        &[
            "osc2_waveform",
            "osc2_pitch_wide",
            "osc2_coarse_tune",
            "osc2_fine_tune",
            "osc2_pulse_width",
        ],
    ),
    (
        "pitch_env",
        "Pitch env",
        &[
            "pitch_env_attack",
            "pitch_env_decay",
            "osc1_pitch_env_depth",
            "osc2_pitch_env_depth",
        ],
    ),
    (
        "mix_mod",
        "Mix/Mod",
        &["mix_mod_type", "mix_mod_balance", "mix_mod_low_freq"],
    ),
    (
        "filter",
        "Filter",
        &[
            "filter_type",
            "filter_slope",
            "filter_cutoff",
            "filter_resonance",
            "filter_keyfollow",
        ],
    ),
    (
        "filter_env",
        "Filter env",
        &[
            "filter_env_attack",
            "filter_env_decay",
            "filter_env_sustain",
            "filter_env_release",
            "filter_env_depth",
            "filter_velocity_sens",
        ],
    ),
    (
        "amp",
        "Amp",
        &[
            "amp_level",
            "amp_overdrive",
            "amp_overdrive_drive",
            "amp_pan",
        ],
    ),
    (
        "amp_env",
        "Amp env",
        &[
            "amp_env_attack",
            "amp_env_decay",
            "amp_env_sustain",
            "amp_env_release",
            "amp_velocity_sens",
        ],
    ),
    (
        "voice",
        "Voice",
        &[
            "octave_shift",
            "mono_solo",
            "portamento",
            "portamento_time",
            "pitch_bend_range",
        ],
    ),
    (
        "lfo1",
        "LFO 1",
        &[
            "lfo1_shape",
            "lfo1_tempo_sync",
            "lfo1_key_trigger",
            "lfo1_rate",
            "lfo1_sync_note",
            "lfo1_fade_time",
            "lfo1_destination_1",
            "lfo1_depth_1",
            "lfo1_destination_2",
            "lfo1_depth_2",
        ],
    ),
    (
        "lfo2",
        "LFO 2",
        &[
            "lfo2_shape",
            "lfo2_tempo_sync",
            "lfo2_key_trigger",
            "lfo2_rate",
            "lfo2_sync_note",
            "lfo2_fade_time",
            "lfo2_destination_1",
            "lfo2_depth_1",
            "lfo2_destination_2",
            "lfo2_depth_2",
        ],
    ),
];

/// A section of the PATCH or PATCH SETTINGS area: id, title, area, locked
/// by default, and its parameters.
type PatchSection = (
    &'static str,
    &'static str,
    Area,
    bool,
    &'static [(Part, &'static str)],
);

/// A block of the patch, as the section tables name it.
#[derive(Debug, Clone, Copy)]
enum Part {
    Common,
    Upper,
    Lower,
    Delay,
    Reverb,
    Arpeggio,
}

impl Part {
    fn block(self) -> PatchBlock {
        match self {
            Self::Common => PatchBlock::Common,
            Self::Upper => PatchBlock::Tone(Tone::Upper),
            Self::Lower => PatchBlock::Tone(Tone::Lower),
            Self::Delay => PatchBlock::Delay,
            Self::Reverb => PatchBlock::Reverb,
            Self::Arpeggio => PatchBlock::ArpeggioCommon,
        }
    }
}

/// The parameters of `block` with these ids. An id that the table does not
/// have is left out, which the tests catch.
fn params(
    block: PatchBlock,
    ids: impl IntoIterator<Item = &'static str>,
) -> Vec<(PatchBlock, &'static Param)> {
    ids.into_iter()
        .filter_map(|id| find(table(block), id).map(|param| (block, param)))
        .collect()
}

/// All 27 sections, in the panel's order.
pub fn sections() -> Vec<Section> {
    let patch = PATCH_SECTIONS
        .iter()
        .map(|(id, title, area, locked, members)| Section {
            id: (*id).to_string(),
            title,
            area: *area,
            locked_by_default: *locked,
            params: members
                .iter()
                .flat_map(|(part, param)| params(part.block(), [*param]))
                .collect(),
        });
    let tones = [
        (Tone::Upper, "upper", Area::Upper),
        (Tone::Lower, "lower", Area::Lower),
    ]
    .into_iter()
    .flat_map(|(tone, prefix, area)| {
        TONE_SECTIONS.iter().map(move |(id, title, ids)| Section {
            id: format!("{prefix}.{id}"),
            title,
            area,
            locked_by_default: false,
            params: params(PatchBlock::Tone(tone), ids.iter().copied()),
        })
    });
    patch.chain(tones).collect()
}

/// The ids of the locked sections.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locks(BTreeSet<String>);

impl Locks {
    /// The sections locked when the window opens.
    pub fn defaults() -> Self {
        Self::new(
            sections()
                .into_iter()
                .filter(|section| section.locked_by_default)
                .map(|section| section.id),
        )
    }

    pub fn new(locked: impl IntoIterator<Item = String>) -> Self {
        Self(locked.into_iter().collect())
    }

    pub fn is_locked(&self, section: &str) -> bool {
        self.0.contains(section)
    }
}

/// Which parameter table a bound belongs to. A tone's bound applies to both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Table {
    Common,
    Tone,
    Delay,
    Reverb,
    Arpeggio,
}

impl Table {
    fn of(block: PatchBlock) -> Option<Self> {
        match block {
            PatchBlock::Common => Some(Self::Common),
            PatchBlock::Tone(_) => Some(Self::Tone),
            PatchBlock::Delay => Some(Self::Delay),
            PatchBlock::Reverb => Some(Self::Reverb),
            PatchBlock::ArpeggioCommon => Some(Self::Arpeggio),
            PatchBlock::ArpeggioPattern(_) => None,
        }
    }

    /// The parameter table that the bounds of this kind name.
    pub fn params(self) -> &'static [Param] {
        match self {
            Self::Common => table(PatchBlock::Common),
            Self::Tone => table(PatchBlock::Tone(Tone::Upper)),
            Self::Delay => table(PatchBlock::Delay),
            Self::Reverb => table(PatchBlock::Reverb),
            Self::Arpeggio => table(PatchBlock::ArpeggioCommon),
        }
    }
}

/// A random value of `param` stays within these raw values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bound {
    pub table: Table,
    pub param: &'static str,
    pub min: u16,
    pub max: u16,
}

const fn bound(table: Table, param: &'static str, min: u16, max: u16) -> Bound {
    Bound {
        table,
        param,
        min,
        max,
    }
}

/// The usable bounds, so that a random patch almost always makes a sound.
/// A first proposal, which the owner tries and adjusts (Task 35). A
/// parameter without a bound may take its whole range.
pub const BOUNDS: &[Bound] = &[
    // Loud enough to hear.
    bound(Table::Common, "level", 80, 127),
    bound(Table::Tone, "amp_level", 80, 127),
    // A held note keeps sounding.
    bound(Table::Tone, "amp_env_sustain", 40, 127),
    bound(Table::Tone, "amp_env_decay", 30, 127),
    // A note starts and stops within a few seconds.
    bound(Table::Tone, "amp_env_attack", 0, 70),
    bound(Table::Tone, "amp_env_release", 0, 90),
    bound(Table::Tone, "filter_env_attack", 0, 90),
    bound(Table::Tone, "filter_env_release", 0, 100),
    bound(Table::Tone, "pitch_env_attack", 0, 90),
    // The filter neither closes nor whistles.
    bound(Table::Tone, "filter_cutoff", 35, 115),
    bound(Table::Tone, "filter_resonance", 0, 100),
    // Not the external input (8), which is silent without a signal.
    bound(Table::Tone, "osc1_waveform", 0, 7),
    bound(Table::Tone, "osc2_waveform", 0, 7),
    // Within an octave, and pitch sweeps of at most ±20.
    bound(Table::Tone, "osc1_coarse_tune", 52, 76),
    bound(Table::Tone, "osc2_coarse_tune", 52, 76),
    bound(Table::Tone, "osc1_pitch_env_depth", 44, 84),
    bound(Table::Tone, "osc2_pitch_env_depth", 44, 84),
    bound(Table::Tone, "octave_shift", 63, 65),
    // Not harsh, and not hard to one side.
    bound(Table::Tone, "amp_overdrive_drive", 0, 80),
    bound(Table::Tone, "amp_pan", 32, 96),
    // A delay that dies away, from 0 to about +80 %.
    bound(Table::Delay, "feedback", 49, 90),
];

/// The raw values a random `param` of `block` may take: its bound, or its
/// whole range.
pub fn usable(block: PatchBlock, param: &Param) -> (u16, u16) {
    Table::of(block)
        .and_then(|table| {
            BOUNDS
                .iter()
                .find(|bound| bound.table == table && bound.param == param.id)
        })
        .map_or((param.min, param.max), |bound| (bound.min, bound.max))
}

/// A random patch: every parameter of an unlocked section gets a random
/// value within its usable bounds. The name, the arpeggio patterns and the
/// locked sections keep `current`'s values.
pub fn random_patch(current: &Patch, locks: &Locks, rng: &mut Rng) -> Patch {
    let mut patch = current.clone();
    for section in sections() {
        if locks.is_locked(&section.id) {
            continue;
        }
        for (block, param) in section.params {
            let (min, max) = usable(block, param);
            // Within the parameter's range, so it always fits.
            let _fits = patch.set(block, param, rng.between(min, max));
        }
    }
    patch
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::map::PatternNote;

    const SEEDS: u64 = 10_000;

    fn all_params() -> Vec<(PatchBlock, &'static str)> {
        PatchBlock::all()
            .flat_map(|block| table(block).iter().map(move |param| (block, param.id)))
            .collect()
    }

    /// A patch with every parameter in the middle of its range, a name and
    /// a pattern that is not blank.
    fn sample() -> Patch {
        let mut patch = Patch::new();
        for block in PatchBlock::all() {
            for param in table(block) {
                patch
                    .set(block, param, (param.min + param.max) / 2)
                    .expect("in range");
            }
        }
        patch.set_name("Demo Lead").expect("valid name");
        patch
    }

    fn pattern_bytes(patch: &Patch) -> Vec<u8> {
        (1..=16)
            .filter_map(PatternNote::new)
            .flat_map(|note| patch.block(PatchBlock::ArpeggioPattern(note)).to_vec())
            .collect()
    }

    #[test]
    fn the_generator_repeats_from_its_seed_and_spreads_its_values() {
        let first: Vec<_> = (0..5)
            .map({
                let mut rng = Rng::new(7);
                move |_| rng.next_u64()
            })
            .collect();
        let again: Vec<_> = (0..5)
            .map({
                let mut rng = Rng::new(7);
                move |_| rng.next_u64()
            })
            .collect();
        assert_eq!(first, again);
        let mut rng = Rng::new(1);
        let mut counts = [0; 4];
        for _ in 0..4000 {
            counts[usize::from(rng.between(10, 13) - 10)] += 1;
        }
        assert!(
            counts.iter().all(|&count| (800..1200).contains(&count)),
            "{counts:?}"
        );
    }

    #[test]
    fn there_are_27_sections_as_on_the_panel() {
        let sections = sections();
        assert_eq!(sections.len(), 27);
        let ids: BTreeSet<_> = sections.iter().map(|section| section.id.as_str()).collect();
        assert_eq!(ids.len(), 27, "ids are unique");
        for id in [
            "patch.keyboard",
            "settings.delay",
            "upper.filter",
            "lower.lfo2",
        ] {
            assert!(ids.contains(id), "{id}");
        }
    }

    #[test]
    fn every_parameter_but_the_name_belongs_to_exactly_one_section() {
        let mut owners: BTreeMap<(PatchBlock, &str), Vec<String>> = BTreeMap::new();
        for section in sections() {
            for (block, param) in &section.params {
                owners
                    .entry((*block, param.id))
                    .or_default()
                    .push(section.id.clone());
            }
        }
        for key in all_params() {
            assert_eq!(
                owners.get(&key).map(Vec::len),
                Some(1),
                "{key:?}: {:?}",
                owners.get(&key)
            );
        }
        assert_eq!(
            owners.len(),
            all_params().len(),
            "no section names a parameter twice"
        );
    }

    #[test]
    fn keyboard_arpeggio_and_controllers_are_locked_by_default() {
        let locked: Vec<_> = sections()
            .into_iter()
            .filter(|section| section.locked_by_default)
            .map(|section| section.id)
            .collect();
        assert_eq!(
            locked,
            [
                "patch.keyboard",
                "settings.arpeggio",
                "settings.controllers"
            ]
        );
        let defaults = Locks::defaults();
        assert!(defaults.is_locked("settings.arpeggio"));
        assert!(!defaults.is_locked("upper.filter"));
    }

    #[test]
    fn every_bound_names_a_parameter_and_lies_within_its_range() {
        assert!(!BOUNDS.is_empty());
        for bound in BOUNDS {
            let param = find(bound.table.params(), bound.param)
                .unwrap_or_else(|| panic!("{:?} {} does not exist", bound.table, bound.param));
            assert!(
                param.min <= bound.min && bound.min <= bound.max && bound.max <= param.max,
                "{}: {}..={} outside {}..={}",
                bound.param,
                bound.min,
                bound.max,
                param.min,
                param.max
            );
        }
    }

    #[test]
    fn an_oscillator_never_gets_the_external_input_which_is_silent() {
        let waveform = find(table(PatchBlock::Tone(Tone::Upper)), "osc1_waveform").expect("exists");
        let (_, max) = usable(PatchBlock::Tone(Tone::Lower), waveform);
        assert!(max < 8, "EXT-IN is 8");
    }

    #[test]
    fn a_random_patch_keeps_every_value_in_range_and_within_its_bounds() {
        let current = sample();
        let none = Locks::new([]);
        for seed in 0..SEEDS {
            let patch = random_patch(&current, &none, &mut Rng::new(seed));
            assert!(patch.out_of_range().is_empty(), "seed {seed}");
            for (block, id) in all_params() {
                let param = find(table(block), id).expect("exists");
                let value = patch.get(block, param).expect("fits");
                let (min, max) = usable(block, param);
                assert!(
                    (min..=max).contains(&value),
                    "seed {seed}: {block:?} {id} = {value}"
                );
            }
        }
    }

    #[test]
    fn a_random_patch_changes_the_unlocked_sections() {
        let current = sample();
        let patch = random_patch(&current, &Locks::new([]), &mut Rng::new(3));
        let changed = all_params()
            .into_iter()
            .filter(|(block, id)| {
                let param = find(table(*block), id).expect("exists");
                patch.get(*block, param) != current.get(*block, param)
            })
            .count();
        assert!(changed > all_params().len() / 2, "only {changed} changed");
    }

    #[test]
    fn locked_sections_the_name_and_the_patterns_never_change() {
        let current = sample();
        let locks = Locks::defaults();
        let locked: Vec<_> = sections()
            .into_iter()
            .filter(|section| locks.is_locked(&section.id))
            .flat_map(|section| section.params)
            .collect();
        for seed in 0..SEEDS {
            let patch = random_patch(&current, &locks, &mut Rng::new(seed));
            assert_eq!(patch.name(), "Demo Lead");
            assert_eq!(pattern_bytes(&patch), pattern_bytes(&current));
            for (block, param) in &locked {
                assert_eq!(
                    patch.get(*block, param),
                    current.get(*block, param),
                    "{}",
                    param.id
                );
            }
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_patch() {
        let current = sample();
        let locks = Locks::defaults();
        assert_eq!(
            random_patch(&current, &locks, &mut Rng::new(42)),
            random_patch(&current, &locks, &mut Rng::new(42))
        );
        assert_ne!(
            random_patch(&current, &locks, &mut Rng::new(42)),
            random_patch(&current, &locks, &mut Rng::new(43))
        );
    }
}
