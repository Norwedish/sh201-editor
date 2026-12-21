//! The randomizer (V2, `spec/SPEC-randomizer.md`): a seeded generator, the
//! panel's sections with their locks, the usable bounds, and a random patch.
//! Every function is pure: it takes a patch and returns a new one.

use std::collections::BTreeSet;

use crate::map::{PatchBlock, Tone};
use crate::params::{Display, Param, find, table};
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

/// Whether a parameter is a choice or a switch, which has no steps between
/// its values.
pub fn is_choice(param: &Param) -> bool {
    matches!(param.display, Display::Choice(_) | Display::Switch)
}

/// A variation: every parameter of an unlocked section moves from its
/// current value. `amount` (1–100 %) sets how far: a value with steps moves
/// by up to that share of its range, and a choice changes with a chance of
/// half of it. Results stay within the usable bounds. The name, the
/// arpeggio patterns and the locked sections keep `current`'s values.
pub fn vary(current: &Patch, locks: &Locks, amount: u8, rng: &mut Rng) -> Patch {
    let amount = u16::from(amount.clamp(1, 100));
    let mut patch = current.clone();
    for section in sections() {
        if locks.is_locked(&section.id) {
            continue;
        }
        for (block, param) in section.params {
            let Some(old) = current.get(block, param) else {
                continue;
            };
            let (min, max) = usable(block, param);
            let new = if is_choice(param) {
                vary_choice(old, min, max, amount, rng)
            } else {
                vary_steps(old, min, max, param.max - param.min, amount, rng)
            };
            // Within the parameter's range, so it always fits.
            let _fits = patch.set(block, param, new);
        }
    }
    patch
}

/// A value with steps, moved by up to `amount` % of `range`, at least one
/// step, and kept within `min..=max`.
fn vary_steps(old: u16, min: u16, max: u16, range: u16, amount: u16, rng: &mut Rng) -> u16 {
    let reach = (u32::from(range) * u32::from(amount) / 100).max(1);
    let reach = i32::try_from(reach).unwrap_or(i32::MAX);
    let step = rng.between(0, u16::try_from(2 * reach).unwrap_or(u16::MAX));
    let moved = i32::from(old) + i32::from(step) - reach;
    let kept = moved.clamp(i32::from(min), i32::from(max));
    // Within min..=max, which are u16 values.
    u16::try_from(kept).unwrap_or(min)
}

/// A choice that changes, with a chance of half of `amount` %, to another
/// value within `min..=max`.
fn vary_choice(old: u16, min: u16, max: u16, amount: u16, rng: &mut Rng) -> u16 {
    let inside = old.clamp(min, max);
    if max == min || rng.between(1, 200) > amount {
        return inside;
    }
    if inside != old {
        return rng.between(min, max);
    }
    // One of the other values, each equally likely.
    let other = rng.between(min, max - 1);
    if other >= old { other + 1 } else { other }
}

/// The patch at `position` (0–100 %) between `a` and `b`. A value with steps
/// goes in a straight line from A's raw value to B's, rounded; a choice or
/// a switch takes A's value below 50 % and B's from 50 %. Locked sections
/// keep `current`'s values, and so do the arpeggio patterns. The result has
/// A's name. The usable bounds do not apply: a morph only blends two patches
/// the user chose.
pub fn morph(current: &Patch, a: &Patch, b: &Patch, locks: &Locks, position: u8) -> Patch {
    let position = i32::from(position.min(100));
    let mut patch = current.clone();
    // A's name is valid, as every name a patch holds is.
    let _named = patch.set_name(&a.name());
    for section in sections() {
        if locks.is_locked(&section.id) {
            continue;
        }
        for (block, param) in section.params {
            let (Some(from), Some(to)) = (a.get(block, param), b.get(block, param)) else {
                continue;
            };
            let value = if is_choice(param) {
                if position < 50 { from } else { to }
            } else {
                // Rounded to the nearest step; it lies between `from` and
                // `to`, so it is not negative.
                let scaled =
                    i32::from(from) * 100 + (i32::from(to) - i32::from(from)) * position + 50;
                u16::try_from(scaled / 100).unwrap_or(from)
            };
            // Between two values of the parameter, so it always fits.
            let _fits = patch.set(block, param, value);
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

    /// Every parameter the randomizer may change: all of the patch's, except
    /// the arpeggio patterns'.
    fn all_params() -> Vec<(PatchBlock, &'static str)> {
        PatchBlock::all()
            .filter(|block| !is_pattern(*block))
            .flat_map(|block| table(block).iter().map(move |param| (block, param.id)))
            .collect()
    }

    fn is_pattern(block: PatchBlock) -> bool {
        matches!(block, PatchBlock::ArpeggioPattern(_))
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
    fn no_section_holds_an_arpeggio_pattern_parameter() {
        for section in sections() {
            assert!(
                section.params.iter().all(|(block, _)| !is_pattern(*block)),
                "{}",
                section.id
            );
        }
    }

    #[test]
    fn every_parameter_but_the_name_and_the_patterns_belongs_to_exactly_one_section() {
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

    /// The parameters of every section, unlocked.
    fn all_section_params() -> Vec<(PatchBlock, &'static Param)> {
        sections()
            .into_iter()
            .flat_map(|section| section.params)
            .collect()
    }

    /// `sample()` with every value moved into its usable bounds.
    fn inside() -> Patch {
        let mut patch = sample();
        for (block, param) in all_section_params() {
            let (min, max) = usable(block, param);
            let value = patch.get(block, param).expect("fits").clamp(min, max);
            patch.set(block, param, value).expect("in range");
        }
        patch
    }

    fn moved(before: &Patch, after: &Patch, block: PatchBlock, param: &Param) -> u16 {
        let old = before.get(block, param).expect("fits");
        let new = after.get(block, param).expect("fits");
        old.abs_diff(new)
    }

    #[test]
    fn a_variation_stays_within_the_bounds_and_keeps_the_locked_parts() {
        let current = sample();
        let locks = Locks::defaults();
        let locked: Vec<_> = sections()
            .into_iter()
            .filter(|section| locks.is_locked(&section.id))
            .flat_map(|section| section.params)
            .collect();
        for amount in [1, 50, 100] {
            for seed in 0..2000 {
                let patch = vary(&current, &locks, amount, &mut Rng::new(seed));
                assert!(patch.out_of_range().is_empty());
                assert_eq!(patch.name(), "Demo Lead");
                assert_eq!(pattern_bytes(&patch), pattern_bytes(&current));
                for (block, param) in &locked {
                    assert_eq!(patch.get(*block, param), current.get(*block, param));
                }
                for (block, param) in all_section_params() {
                    if locked.iter().any(|(b, p)| *b == block && p.id == param.id) {
                        continue;
                    }
                    let (min, max) = usable(block, param);
                    let value = patch.get(block, param).expect("fits");
                    assert!(
                        (min..=max).contains(&value),
                        "{amount}% seed {seed}: {}",
                        param.id
                    );
                }
            }
        }
    }

    #[test]
    fn at_one_percent_a_value_with_steps_hardly_moves() {
        let current = inside();
        for seed in 0..2000 {
            let patch = vary(&current, &Locks::new([]), 1, &mut Rng::new(seed));
            for (block, param) in all_section_params() {
                if !is_choice(param) {
                    let reach = ((param.max - param.min) / 100).max(1);
                    assert!(
                        moved(&current, &patch, block, param) <= reach,
                        "{}",
                        param.id
                    );
                }
            }
        }
    }

    #[test]
    fn a_larger_amount_moves_values_further() {
        let current = inside();
        let average = |amount| {
            let mut total = 0_u64;
            for seed in 0..300 {
                let patch = vary(&current, &Locks::new([]), amount, &mut Rng::new(seed));
                for (block, param) in all_section_params() {
                    if !is_choice(param) {
                        total += u64::from(moved(&current, &patch, block, param));
                    }
                }
            }
            total
        };
        let (small, middle, large) = (average(10), average(50), average(100));
        assert!(small < middle && middle < large, "{small} {middle} {large}");
    }

    #[test]
    fn a_choice_changes_with_a_chance_of_half_the_amount() {
        let current = inside();
        let choices: Vec<_> = all_section_params()
            .into_iter()
            .filter(|(block, param)| {
                let (min, max) = usable(*block, param);
                is_choice(param) && max > min
            })
            .collect();
        assert!(!choices.is_empty());
        let mut changed = 0;
        let seeds = 1000;
        for seed in 0..seeds {
            let patch = vary(&current, &Locks::new([]), 40, &mut Rng::new(seed));
            changed += choices
                .iter()
                .filter(|(block, param)| moved(&current, &patch, *block, param) > 0)
                .count();
        }
        let share = changed as f64 / (seeds as usize * choices.len()) as f64;
        assert!((0.17..0.23).contains(&share), "{share}");
    }

    /// Two different patches for a morph, made with fixed seeds.
    fn a_and_b() -> (Patch, Patch) {
        let none = Locks::new([]);
        let mut a = random_patch(&sample(), &none, &mut Rng::new(1));
        let mut b = random_patch(&sample(), &none, &mut Rng::new(2));
        a.set_name("Patch A").expect("valid name");
        b.set_name("Patch B").expect("valid name");
        (a, b)
    }

    fn section_values(patch: &Patch) -> Vec<Option<u16>> {
        all_section_params()
            .into_iter()
            .map(|(block, param)| patch.get(block, param))
            .collect()
    }

    #[test]
    fn a_morph_is_a_at_0_and_b_at_100() {
        let (a, b) = a_and_b();
        let current = sample();
        let none = Locks::new([]);
        let start = morph(&current, &a, &b, &none, 0);
        assert_eq!(section_values(&start), section_values(&a));
        let end = morph(&current, &a, &b, &none, 100);
        assert_eq!(section_values(&end), section_values(&b));
        assert_eq!(start.name(), "Patch A");
        assert_eq!(end.name(), "Patch A", "the result keeps A's name");
        assert_eq!(pattern_bytes(&end), pattern_bytes(&current));
    }

    #[test]
    fn a_value_with_steps_goes_in_a_line_and_a_choice_jumps_halfway() {
        let (a, b) = a_and_b();
        let none = Locks::new([]);
        for position in 0..=100_u8 {
            let patch = morph(&sample(), &a, &b, &none, position);
            for (block, param) in all_section_params() {
                let from = a.get(block, param).expect("fits");
                let to = b.get(block, param).expect("fits");
                let value = patch.get(block, param).expect("fits");
                if is_choice(param) {
                    let wanted = if position < 50 { from } else { to };
                    assert_eq!(value, wanted, "{} at {position}", param.id);
                } else {
                    let exact = f64::from(from)
                        + (f64::from(to) - f64::from(from)) * f64::from(position) / 100.0;
                    assert!(
                        (f64::from(value) - exact).abs() <= 0.5,
                        "{} at {position}: {value}, not {exact}",
                        param.id
                    );
                }
            }
        }
    }

    #[test]
    fn a_morph_keeps_the_current_values_of_locked_sections() {
        let (a, b) = a_and_b();
        let current = sample();
        let locks = Locks::new(["upper.filter".to_string(), "settings.delay".to_string()]);
        let patch = morph(&current, &a, &b, &locks, 70);
        for section in sections() {
            for (block, param) in section.params {
                let wanted = if locks.is_locked(&section.id) {
                    current.get(block, param)
                } else {
                    morph(&current, &a, &b, &Locks::new([]), 70).get(block, param)
                };
                assert_eq!(patch.get(block, param), wanted, "{}", param.id);
            }
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_variation() {
        let current = sample();
        let locks = Locks::defaults();
        assert_eq!(
            vary(&current, &locks, 30, &mut Rng::new(5)),
            vary(&current, &locks, 30, &mut Rng::new(5))
        );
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
