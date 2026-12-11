use crate::spec::{Instrument, Key};

use super::bake::{inspect, rising_zero};
use super::*;
use std::path::Path;

fn wave_from(f: impl Fn(f32) -> f32, points: usize) -> Vec<f32> {
    (0..points)
        .map(|i| f(i as f32 / points as f32).clamp(-1.0, 1.0))
        .collect()
}

fn triangle(phase: f32) -> f32 {
    if phase < 0.25 {
        4.0 * phase
    } else if phase < 0.75 {
        2.0 - 4.0 * phase
    } else {
        4.0 * phase - 4.0
    }
}

/// A linear stage `ms` long; at the 1000 Hz rate `inspect` is given
/// below, one sample per ms.
fn segment(ms: f64) -> crate::spec::Segment {
    crate::spec::Segment {
        curve: vec![0.0, 1.0],
        ms,
    }
}

fn instrument_with(wave: Vec<f32>) -> Instrument {
    released_after(wave, 2.0)
}

fn released_after(wave: Vec<f32>, release_ms: f64) -> Instrument {
    Instrument::new(
        wave.into(),
        segment(2.0),
        segment(1.0),
        0.7,
        segment(release_ms),
        1,
    )
    .unwrap()
}

#[test]
fn clean_triangle_raises_nothing() {
    let report = inspect(&instrument_with(wave_from(triangle, 2048)), 1000, &[0], &[]);
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
    assert_eq!(report.peak, 1.0);
    assert!(report.dc.abs() < 1e-6);
}

#[test]
fn flags_clamping() {
    let report = inspect(
        &instrument_with(wave_from(triangle, 2048)),
        1000,
        &[17],
        &[],
    );
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.message.contains("17 points")));
}

#[test]
fn flags_dc_offset() {
    // a triangle lifted entirely above zero
    let report = inspect(
        &instrument_with(wave_from(|p| triangle(p) * 0.4 + 0.5, 2048)),
        1000,
        &[0],
        &[],
    );
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.message.contains("DC offset")));
}

#[test]
fn flags_wrap_discontinuity() {
    // a saw ends at +1 and restarts at -1: a step of 2.0 every cycle
    let report = inspect(
        &instrument_with(wave_from(|p| 2.0 * p - 1.0, 2048)),
        1000,
        &[0],
        &[],
    );
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.message.contains("wrap smoothly")));
}

#[test]
fn a_jump_the_shape_already_makes_is_not_flagged_at_the_wrap() {
    // a square jumps mid-cycle as well as at the wrap, so the wrap is no
    // rougher than the shape
    let report = inspect(
        &instrument_with(wave_from(|p| if p < 0.5 { 1.0 } else { -1.0 }, 2048)),
        1000,
        &[0],
        &[],
    );
    assert!(!report
        .diagnostics
        .iter()
        .any(|d| d.message.contains("wrap smoothly")));
}

#[test]
fn flags_a_wave_that_never_rises_through_zero() {
    let report = inspect(
        &instrument_with(wave_from(|p| triangle(p) * 0.4 + 0.5, 2048)),
        1000,
        &[0],
        &[],
    );
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.message.contains("never rises through 0")));
}

#[test]
fn a_cycle_starts_at_its_first_rise_through_zero() {
    // a saw reaches 0 exactly, halfway
    let saw = [-1.0, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75];
    assert_eq!(rising_zero(&saw), Some(4));
    // a square never touches 0, so the first positive point after the
    // crossing counts
    assert_eq!(rising_zero(&[-1.0, -1.0, 1.0, 1.0]), Some(2));
    // the point before the first is the last, since a cycle wraps
    assert_eq!(rising_zero(&[1.0, 1.0, -1.0, -1.0]), Some(0));
    assert_eq!(rising_zero(&[0.5, 0.25, 0.5, 0.75]), None);
}

#[test]
fn a_saw_bakes_starting_from_zero_rising() {
    let scene = load_source(
        &case("a_saw_bakes_starting_from_zero_rising"),
        "test",
        48000,
    )
    .unwrap();
    let wave = scene.timeline.instruments[0].wave().frame(0);
    assert_eq!(wave[0], 0.0);
    assert!(wave[1] > 0.0);
    assert!(wave[wave.len() - 1] < 0.0);
}

#[test]
fn flags_weak_peak() {
    let report = inspect(
        &instrument_with(wave_from(|p| triangle(p) * 0.2, 2048)),
        1000,
        &[0],
        &[],
    );
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.message.contains("peaks at only")));
}

#[test]
fn flags_zero_release() {
    // sustain outside 0..1 is no longer a warning here: schema::ENVELOPE
    // rejects it before anything is baked
    let instrument = released_after(wave_from(triangle, 2048), 0.0);
    let report = inspect(&instrument, 1000, &[0], &[]);
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.message.contains("release = 0")));
}

// 48000 Hz at 60 bpm makes one beat exactly 48000 samples
fn seq(steps: &str) -> Scene {
    let source = format!(
        r#"
        return synth.scene({{
            bpm = 60,
            play = {{ synth.sequence({{
                instruments = {{ a = synth.instrument({{}}), b = synth.instrument({{}}) }},
                steps = {steps},
            }}) }},
        }})
        "#
    );
    load_source(&source, "test", 48000).unwrap()
}

#[test]
fn steps_land_one_beat_apart() {
    let scene = seq(r#"{ { note = 69, instrument = "a" }, {}, { note = 69 } }"#);
    let ons: Vec<u64> = scene
        .timeline
        .events
        .iter()
        .filter(|(_, e)| matches!(e, crate::spec::Event::NoteOn { .. }))
        .map(|(at, _)| *at)
        .collect();

    // step 1 at sample 0, step 3 two beats later; the rest emits nothing
    assert_eq!(ons, vec![0, 96_000]);
}

#[test]
fn duration_sets_the_off_position() {
    let scene = seq(r#"{ { note = 69, instrument = "a", duration = 0.25 } }"#);
    let offs: Vec<u64> = scene
        .timeline
        .events
        .iter()
        .filter(|(_, e)| matches!(e, crate::spec::Event::NoteOff { .. }))
        .map(|(at, _)| *at)
        .collect();

    assert_eq!(offs, vec![12_000]); // a quarter of one beat
}

fn offs(scene: &Scene) -> Vec<u64> {
    scene
        .timeline
        .events
        .iter()
        .filter(|(_, e)| matches!(e, crate::spec::Event::NoteOff { .. }))
        .map(|(at, _)| *at)
        .collect()
}

#[test]
fn a_long_note_keeps_its_off_under_a_different_pitch() {
    // duration 3 ends at beat 3, past the note on beat 1. A different pitch
    // takes another voice, so the long note still needs its own release.
    let scene = seq(r#"{ { note = 69, instrument = "a", duration = 3 }, { note = 72 } }"#);
    assert_eq!(offs(&scene), vec![48_000 + 24_000, 3 * 48_000]);
}

#[test]
fn a_long_note_keeps_its_off_under_another_instrument() {
    let scene = seq(
        r#"{ { note = 69, instrument = "a", duration = 3 }, { note = 69, instrument = "b" } }"#,
    );
    assert_eq!(offs(&scene), vec![48_000 + 24_000, 3 * 48_000]);
}

#[test]
fn a_long_note_emits_no_off_when_its_pitch_retriggers() {
    // the retrigger takes this note's voice; left unclamped, the Off at
    // beat 3 would release the *second* note instead
    let scene = seq(r#"{ { note = 69, instrument = "a", duration = 3 }, { note = 69 } }"#);

    let offs = scene
        .timeline
        .events
        .iter()
        .filter(|(_, e)| matches!(e, crate::spec::Event::NoteOff { .. }))
        .count();
    assert_eq!(offs, 1, "only the final note should emit an off");

    let last = scene.timeline.events.last().unwrap();
    assert!(matches!(last.1, crate::spec::Event::NoteOff { .. }));
    assert_eq!(last.0, 48_000 + 24_000); // beat 1 plus half a beat
}

#[test]
fn an_off_landing_on_its_retrigger_is_dropped() {
    // duration 1 ends on the very sample the retrigger starts. The clamp
    // keeps only Offs strictly before it, so the retrigger's own Off is the
    // one that ends the voice
    let scene = seq(r#"{ { note = 69, instrument = "a", duration = 1 }, { note = 69 } }"#);
    assert_eq!(offs(&scene), vec![48_000 + 24_000]);
}

#[test]
fn an_off_landing_on_a_different_pitch_is_kept() {
    let scene = seq(r#"{ { note = 69, instrument = "a", duration = 1 }, { note = 72 } }"#);
    assert_eq!(offs(&scene), vec![48_000, 48_000 + 24_000]);
}

#[test]
fn a_rest_releases_every_note_on_its_instrument() {
    let scene =
        seq(r#"{ { note = 69, instrument = "a", duration = 3 }, { note = 72 }, { off = true } }"#);
    let events = &scene.timeline.events;
    let crate::spec::Event::NoteOn { instrument, .. } = events[0].1 else {
        panic!("first event should be a note-on");
    };
    let rests: Vec<_> = events
        .iter()
        .filter(|(_, e)| matches!(e, crate::spec::Event::AllNotesOff { .. }))
        .collect();
    assert_eq!(
        rests,
        vec![&(2 * 48_000, crate::spec::Event::AllNotesOff { instrument })]
    );
}

#[test]
fn instrument_sticks_until_a_step_changes_it() {
    let scene = seq(
        r#"{ { note = 69, instrument = "a" }, { note = 71 }, { note = 72, instrument = "b" } }"#,
    );
    let used: Vec<usize> = scene
        .timeline
        .events
        .iter()
        .filter_map(|(_, e)| match e {
            crate::spec::Event::NoteOn { instrument, .. } => Some(*instrument),
            crate::spec::Event::NoteOff { .. }
            | crate::spec::Event::AllNotesOff { .. }
            | crate::spec::Event::AllSoundOff { .. } => None,
        })
        .collect();

    assert_eq!(used[0], used[1], "step 2 inherits step 1's instrument");
    assert_ne!(used[1], used[2], "step 3 switches");
}

fn with_voices(voice_count: &str) -> anyhow::Result<Scene> {
    let source = format!(
        r#"
        return synth.scene({{
            bpm = 60,
            play = {{ synth.sequence({{
                instruments = {{ a = synth.instrument({{ {voice_count} }}) }},
                steps = {{ {{ note = 69, instrument = "a" }} }},
            }}) }},
        }})
        "#
    );
    load_source(&source, "test", 48000)
}

#[test]
fn voice_count_defaults_to_four() {
    let scene = with_voices("").unwrap();
    assert_eq!(scene.timeline.instruments[0].voice_count(), 4);
}

#[test]
fn voice_count_reaches_the_instrument() {
    let scene = with_voices("voice_count = 8").unwrap();
    assert_eq!(scene.timeline.instruments[0].voice_count(), 8);
}

#[test]
fn a_step_emits_its_midi_note() {
    let scene = seq(r#"{ { note = 69, instrument = "a" } }"#);
    match scene.timeline.events[0].1 {
        crate::spec::Event::NoteOn { note, .. } => assert_eq!(note, 69),
        _ => panic!("expected a note on first"),
    }
}

fn one_instrument(attack_ms: u32, rate: u32) -> Scene {
    let source = format!(
        r#"
        local a = synth.instrument({{
            oscillator = synth.osc({{ waveforms = {{ synth.wave.triangle }} }}),
            envelope = synth.envelope({{
                attack = {attack_ms}, decay = 120,
                sustain = 0.7, release = 250,
            }}),
        }})
        return synth.scene({{
            play = {{ synth.sequence({{ instruments = {{ a = a }} }}) }},
        }})
        "#
    );
    load_source(&source, "test", rate).unwrap()
}

fn arranged(body: &str) -> Scene {
    let source = format!(
        r#"
        return synth.scene({{
            bpm = 60,
            play = {{ synth.sequence({{
                instrument = "a",
                instruments = {{ a = synth.instrument({{}}), b = synth.instrument({{}}) }},
                {body}
            }}) }},
        }})
        "#
    );
    load_source(&source, "test", 48000).unwrap()
}

#[test]
fn the_anchor_key_lands_on_its_note() {
    let scene = one_instrument(10, 48000);
    let notes = &scene.keymap.notes;

    assert_eq!(notes.get(&'a'), Some(&69)); // concert A
    assert_eq!(notes.get(&'s'), Some(&70)); // chromatic along the row
    assert_eq!(notes.get(&'z'), Some(&64)); // one row down is a 4th below
    assert_eq!(notes.get(&'q'), Some(&74)); // one row up is a 4th above
    assert_eq!(notes.get(&'A'), Some(&81)); // shifted is an octave up
    assert_eq!(notes.get(&'!'), Some(&91)); // and works on the number row
}

#[test]
fn changing_offset_keeps_the_anchor_on_pitch() {
    // a mandolin layout: rows a 5th apart instead of a 4th
    let scene = load_source(
        &case("changing_offset_keeps_the_anchor_on_pitch"),
        "test",
        48000,
    )
    .unwrap();

    assert_eq!(scene.keymap.notes.get(&'a'), Some(&69), "anchor holds");
    assert_eq!(scene.keymap.notes.get(&'q'), Some(&76), "a 5th above");
}

/// Loads a scene whose keyboard is `keyboard`, a Lua expression.
pub(crate) fn with_keyboard(keyboard: &str) -> anyhow::Result<Scene> {
    let source = format!(
        r#"
        return synth.scene({{
            input = {{ keyboard = {keyboard} }},
        }})
        "#
    );
    load_source(&source, "test", 48000)
}

#[test]
fn a_scene_can_write_its_own_notes() {
    let scene = with_keyboard(
        r#"synth.input.keyboard({ layout = {
            notes = { a = 60, ["é"] = 62 }, octave_up = {}, octave_down = {}, help = {},
        } })"#,
    )
    .unwrap();

    assert_eq!(scene.keymap.notes.len(), 2);
    assert_eq!(scene.keymap.notes.get(&'a'), Some(&60));
    assert_eq!(scene.keymap.notes.get(&'é'), Some(&62));
    assert_eq!(scene.keymap.name, None, "unnamed notes read as custom");
}

#[test]
fn a_scene_with_no_play_has_no_sequences_or_events() {
    let scene = with_keyboard("synth.input.keyboard({})").unwrap();
    assert!(scene.timeline.instruments.is_empty());
    assert!(scene.timeline.events.is_empty());
    assert!(scene.sequences.is_empty());
}

#[test]
fn the_default_layout_is_named() {
    let scene = with_keyboard("synth.input.keyboard({})").unwrap();
    assert_eq!(scene.keymap.name.as_deref(), Some("qwerty"));
}

#[test]
fn the_grid_reads_keys_outside_ascii() {
    let scene = with_keyboard(
        r#"synth.input.keyboard({ layout = synth.input.keyboard.grid({
            note = 60,
            template = {
                anchor = "ö", rows = { "äöü" }, shifted = { "ÄÖÜ" },
                octave_up = {}, octave_down = {}, help = {},
            },
        }) })"#,
    )
    .unwrap();
    let notes = &scene.keymap.notes;

    assert_eq!(notes.get(&'ä'), Some(&59));
    assert_eq!(notes.get(&'ü'), Some(&61));
    assert_eq!(notes.get(&'Ö'), Some(&72));
}

#[test]
fn every_built_in_layout_loads_with_a4_on_its_anchor() {
    for (layout, anchor) in [
        ("qwerty", 'a'),
        ("qwertz", 'a'),
        ("azerty", 'q'),
        ("dvorak", 'a'),
        ("colemak", 'a'),
    ] {
        let scene = with_keyboard(&format!(
            "synth.input.keyboard({{ layout = synth.input.keyboard.{layout} }})"
        ))
        .unwrap_or_else(|error| panic!("{layout}: {error:#}"));
        let keymap = &scene.keymap;
        assert_eq!(keymap.name.as_deref(), Some(layout));
        assert_eq!(keymap.notes.get(&anchor), Some(&69), "{layout}");
    }
}

#[test]
fn a_position_plays_the_same_note_in_every_layout() {
    // the top row's fourth key: r on qwerty, p on dvorak, r on azerty
    for (layout, key) in [
        ("qwerty", 'r'),
        ("dvorak", 'p'),
        ("azerty", 'r'),
        ("colemak", 'p'),
    ] {
        let scene = with_keyboard(&format!(
            "synth.input.keyboard({{ layout = synth.input.keyboard.{layout} }})"
        ))
        .unwrap();
        assert_eq!(scene.keymap.notes.get(&key), Some(&77), "{layout}");
    }
}

#[test]
fn a_layout_brings_its_own_control_keys() {
    // qwerty's octave and help characters are notes on qwertz
    let scene =
        with_keyboard("synth.input.keyboard({ layout = synth.input.keyboard.qwertz })").unwrap();
    let keymap = &scene.keymap;

    assert!(keymap.notes.contains_key(&'='), "shift 0 plays");
    assert!(keymap.notes.contains_key(&'/'), "shift 7 plays");
    assert_eq!(keymap.octave_down, vec![Key::Char('ß'), Key::Char('?')]);
    assert_eq!(keymap.help, vec![Key::Char('-'), Key::Char('_')]);
}

#[test]
fn a_keyboard_control_replaces_the_layouts() {
    let keymap = load_source(
        &case("a_keyboard_control_replaces_the_layouts"),
        "test",
        48000,
    )
    .unwrap()
    .keymap;

    assert_eq!(keymap.octave_up, vec![Key::Char(']')]);
    assert_eq!(keymap.octave_down, vec![Key::Char('-'), Key::Char('_')]);
    assert_eq!(keymap.name.as_deref(), Some("qwerty"));
}

#[test]
fn the_keyboard_starts_an_octave_down_by_default() {
    let keymap = with_keyboard("synth.input.keyboard({})").unwrap().keymap;
    assert_eq!(
        (keymap.octave, keymap.octave_low, keymap.octave_high),
        (-1, 2, 3)
    );
}

#[test]
fn octave_limits_are_set_separately() {
    let keymap =
        with_keyboard("synth.input.keyboard({ octave = 0, octave_low = 3, octave_high = 4 })")
            .unwrap()
            .keymap;
    assert_eq!(
        (keymap.octave, keymap.octave_low, keymap.octave_high),
        (0, 3, 4)
    );
}

#[test]
fn an_octave_out_of_bounds_is_named() {
    for (field, expected) in [
        ("octave = 11", "`octave` is 11; must be -10 to 10"),
        ("octave_low = -1", "`octave_low` is -1; must be 0 to 10"),
        ("octave_high = 1.5", "`octave_high` must be a whole number"),
        ("octave_range = 4", "unknown field `octave_range`"),
    ] {
        let error = with_keyboard(&format!("synth.input.keyboard({{ {field} }})"))
            .err()
            .expect(field);
        assert!(
            format!("{error:#}").contains(expected),
            "{field}: {error:#}"
        );
    }
}

#[test]
fn a_note_outside_midi_is_named() {
    for (note, shown) in [("128", "128"), ("-1", "-1"), ("60.5", "60.5")] {
        let error = with_keyboard(&format!(
            "synth.input.keyboard({{ layout = {{
                notes = {{ a = {note} }}, octave_up = {{}}, octave_down = {{}}, help = {{}},
            }} }})"
        ))
        .err()
        .expect("not a MIDI note");
        assert!(
            format!("{error:#}").contains(&format!("keyboard.layout.notes['a'] is {shown}")),
            "unexpected: {error:#}"
        );
    }
}

#[test]
fn the_frequency_table_covers_every_midi_note() {
    let scene = one_instrument(10, 48000);
    let hz = |note| scene.freqs.hz(note).unwrap();
    assert!(scene.freqs.hz(127).is_some());
    assert!((hz(69) - 440.0).abs() < 0.01);
    assert!((hz(81) - 880.0).abs() < 0.01);
    assert!((hz(57) - 220.0).abs() < 0.01);
}

#[test]
fn a_scene_tuning_replaces_equal_temperament() {
    let scene = load_source(
        &case("a_scene_tuning_replaces_equal_temperament"),
        "test",
        48000,
    )
    .unwrap();
    let hz = |note| scene.freqs.hz(note).unwrap();
    assert!((hz(69) - 432.0).abs() < 0.01);
    // 19 steps up is one octave in 19-EDO
    assert!((hz(88) - 864.0).abs() < 0.01);
}

#[test]
fn constructors_leave_the_callers_table_alone() {
    // a scene reusing one options table must not find defaults written into it
    load_source(
        &case("constructors_leave_the_callers_table_alone"),
        "test",
        48000,
    )
    .unwrap();
}

#[test]
fn list_builds_from_a_function_body() {
    // the point of seq.list: a loop inline where its result is used
    let scene = arranged(
        r#"
        patterns = {
            x = synth.sequence.list(function(add)
                for _ = 1, 3 do
                    add({ note = 60 })
                    add({}, {})
                end
            end),
        },
        chain = synth.sequence.list(function(add)
            for _ = 1, 2 do add("x") end
        end),
        "#,
    );

    // 3 iterations × 3 steps = 9 per pattern, chained twice
    assert_eq!(scene.sequences[0].steps, 18);
    assert_eq!(scene.sequences[0].chain, 2);
}

#[test]
fn a_chain_concatenates_patterns() {
    let scene = arranged(
        r#"
        patterns = {
            x = { { note = 60 }, { note = 61 } },
            y = { { note = 70 } },
        },
        chain = { "x", "y", "x" },
        "#,
    );
    assert_eq!(scene.sequences[0].steps, 5); // 2 + 1 + 2
}

#[test]
fn loop_repeats_the_whole_chain() {
    let scene = arranged(
        r#"
        patterns = { x = { { note = 60 }, {} } },
        chain = { "x" },
        loop = 3,
        "#,
    );
    assert_eq!(scene.sequences[0].steps, 6); // 2 steps × 1 chain entry × 3 loops
}

#[test]
fn a_reused_pattern_resolves_to_the_same_instrument_each_time() {
    // `y` sets instrument "b"; `x` must still get the sequence default both
    // times it appears, not inherit "b" from the pass before it
    let scene = arranged(
        r#"
        patterns = {
            x = { { note = 60 } },
            y = { { note = 70, instrument = "b" } },
        },
        chain = { "x", "y", "x" },
        "#,
    );
    let used: Vec<usize> = scene
        .timeline
        .events
        .iter()
        .filter_map(|(_, e)| match e {
            crate::spec::Event::NoteOn { instrument, .. } => Some(*instrument),
            crate::spec::Event::NoteOff { .. }
            | crate::spec::Event::AllNotesOff { .. }
            | crate::spec::Event::AllSoundOff { .. } => None,
        })
        .collect();

    assert_eq!(used.len(), 3);
    assert_eq!(used[0], used[2], "both appearances of `x` use the default");
    assert_ne!(used[0], used[1], "`y` switches away");
}

// A stage's levels, sample by sample, as render reads them: stretched to
// its length at `rate` and scaled from `from` to `to`.
fn levels(stage: &crate::spec::Segment, rate: f64, from: f32, to: f32) -> Vec<f32> {
    let len = stage.samples(rate);
    (0..len)
        .map(|i| from + (to - from) * stage.along(i, len))
        .collect()
}

// The slopes are Lua, so they are exercised through a real bake. Rate
// 1000 makes milliseconds map 1:1 to samples, so `ms` is the step count.
// attack rises 0 -> 1, release falls sustain -> 0.
fn baked(ctor: &str, ms: u32) -> (Vec<f32>, Vec<f32>) {
    let source = format!(
        r#"
        local slope = synth.slope
        local a = synth.instrument({{
            oscillator = synth.osc({{ waveforms = {{ synth.wave.triangle }} }}),
            envelope = synth.envelope({{
                attack = {ms},
                attack_curve = {ctor},
                sustain = 1,
                release = {ms},
                release_curve = {ctor},
            }}),
        }})
        return synth.scene({{
            play = {{ synth.sequence({{ instruments = {{ a = a }} }}) }},
        }})
        "#
    );
    let scene = load_source(&source, "test", 1000).unwrap();
    let instrument = &scene.timeline.instruments[0];
    (
        levels(instrument.attack(), 1000.0, 0.0, 1.0),
        levels(instrument.release(), 1000.0, 1.0, 0.0),
    )
}

#[test]
fn an_exponential_slope_starts_at_initial_and_curves() {
    let (attack, _) = baked("slope.exponential(3)", 8);

    assert_eq!(attack.len(), 8);
    assert_eq!(attack[0], 0.0, "starts exactly at initial, like linear");

    // hand-checked against (1 - e^-3t) / (1 - e^-3)
    for (index, expected) in [(1, 0.329), (2, 0.555), (4, 0.818), (7, 0.976)] {
        assert!(
            (attack[index] - expected).abs() < 1e-3,
            "attack[{index}] = {} want {expected}",
            attack[index]
        );
    }

    // curved, not straight: linear puts the midpoint at 0.5
    let (linear, _) = baked("slope.linear()", 8);
    assert!(attack[4] > linear[4] + 0.2);
}

#[test]
fn an_exponential_slope_runs_in_both_directions() {
    let (_, release) = baked("slope.exponential(3)", 8);

    assert_eq!(release[0], 1.0);
    for pair in release.windows(2) {
        assert!(
            pair[1] < pair[0],
            "a falling segment must decrease: {release:?}"
        );
    }
    // the classic quick drop and long tail: past halfway in one eighth
    assert!(release[1] < 0.7);
}

#[test]
fn any_function_of_t_is_a_curve() {
    let (attack, release) = baked("function(t) return t * t end", 4);
    assert_eq!(attack, [0.0, 0.0625, 0.25, 0.5625]);
    // the same shape, scaled to fall from sustain (1) to 0
    assert_eq!(release, [1.0, 0.9375, 0.75, 0.4375]);
}

#[test]
fn a_curve_outside_0_to_1_is_clamped_and_named() {
    let scene = load_source(
        &case("a_curve_outside_0_to_1_is_clamped_and_named"),
        "test",
        1000,
    )
    .unwrap();
    let curve = &scene.timeline.instruments[0].attack().curve;
    assert!(curve.iter().all(|&along| along == 1.0), "{curve:?}");
    let report = &scene.reports[0].1;
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.message == "envelope.attack_curve left 0..1 at 1025 points and was clamped"),
        "{:?}",
        report.diagnostics
    );
    assert!(!scene.clean());
}

#[test]
fn a_zero_length_slope_is_empty() {
    assert!(baked("slope.exponential(3)", 0).0.is_empty());
    assert!(baked("slope.linear()", 0).0.is_empty());
}

#[test]
fn bakes_the_triangle_landmarks() {
    let scene = one_instrument(10, 48000);
    let table = &scene.timeline.instruments[0].wave();
    // one waveform is a table of one frame, until wavetables add more
    assert_eq!(table.frame_count(), 1);
    let wave = table.frame(0);
    assert_eq!(wave.len(), 2048);

    for (index, expected) in [(0, 0.0), (512, 1.0), (1024, 0.0), (1536, -1.0)] {
        assert!(
            (wave[index] - expected).abs() < 1e-4,
            "wave[{index}] = {} want {expected}",
            wave[index]
        );
    }
}

// stretching reads between baked points, so a long stage at a high rate
// must still match the curve itself, sample by sample
#[test]
fn a_stretched_curve_matches_the_curve() {
    let rate = 96000.0;
    let scene = load_source(
        &case("a_stretched_curve_matches_the_curve"),
        "test",
        rate as u32,
    )
    .unwrap();
    let attack = levels(scene.timeline.instruments[0].attack(), rate, 0.0, 1.0);
    assert_eq!(attack.len(), 192_000);
    let exact = |t: f64| (1.0 - (-3.0 * t).exp()) / (1.0 - (-3.0f64).exp());
    for (i, &level) in attack.iter().enumerate() {
        let want = exact(i as f64 / attack.len() as f64);
        assert!(
            (f64::from(level) - want).abs() < 1e-5,
            "attack[{i}] = {level} want {want}"
        );
    }
}

#[test]
fn a_curve_is_baked_once_whatever_its_length_or_rate() {
    let short = one_instrument(10, 48000);
    let long = one_instrument(2000, 96000);
    let (short, long) = (
        &short.timeline.instruments[0].attack(),
        &long.timeline.instruments[0].attack(),
    );
    assert_eq!(short.curve.len(), 1025);
    assert_eq!(short.curve, long.curve);

    // the length is stretched to at playback
    assert_eq!(short.samples(48000.0), 480);
    assert_eq!(short.samples(44100.0), 441);
    assert_eq!(long.samples(96000.0), 192_000);
}

// the only thing worth asserting about a file the author tunes by ear is
// that it still loads without warnings
#[test]
fn the_shipped_example_loads_clean() {
    let scene = load(Path::new("lua/example.lua"), 48000, None).unwrap();

    assert!(scene.bpm > 0.0, "example should be a sequence");
    assert!(!scene.reports.is_empty());
    assert!(!scene.timeline.events.is_empty());
    for (name, report) in &scene.reports {
        assert!(
            report.diagnostics.is_empty(),
            "instrument {name}: {:?}",
            report.diagnostics
        );
    }
}

/// A scene whose tuning is `tuning`, a Lua function expression.
fn with_tuning(tuning: &str, rate: u32) -> anyhow::Result<Scene> {
    let source = format!(
        r#"
        return synth.scene({{ tuning = {tuning} }})
        "#
    );
    load_source(&source, "test", rate)
}

#[test]
fn equal_temperament_is_clean_at_48k() {
    let scene = with_tuning("synth.tuning.equal({})", 48000).unwrap();
    assert!(
        scene.tuning_diagnostics.is_empty(),
        "{:?}",
        scene.tuning_diagnostics
    );
    assert!(scene.clean());
}

#[test]
fn a_tuning_that_is_not_a_positive_finite_hz_is_named() {
    for (body, shown) in [
        ("math.huge", "inf"),
        ("0/0", "NaN"),
        ("0", "0"),
        ("-440", "-440"),
        // finite as a Lua number, but too large for the f32 table
        ("1e300", "1e300"),
    ] {
        let tuning = format!("function(note) if note == 69 then return {body} end return 440 end");
        let error = with_tuning(&tuning, 48000).err().expect(body);
        let message = format!("{error:#}");
        let expected =
            format!("tuning returned {shown} Hz for note 69; must be positive and finite");
        assert!(message.contains(&expected), "{body}: {message}");
    }
}

#[test]
fn notes_above_nyquist_warn_with_their_range() {
    // equal temperament reaches 12.5 kHz at note 127, over 8 kHz's Nyquist
    let scene = with_tuning("synth.tuning.equal({})", 16000).unwrap();
    assert!(!scene.clean());
    let message = scene.tuning_diagnostics[0].to_string();
    assert!(
        message.contains("notes from 120 to 127 are above Nyquist (8000 Hz at 16000 Hz)"),
        "{message}"
    );
}

#[test]
fn a_single_note_above_nyquist_is_named_alone() {
    let scene = with_tuning(
        "function(note) if note == 0 then return 30000 end return 440 end",
        48000,
    )
    .unwrap();
    let message = scene.tuning_diagnostics[0].to_string();
    assert!(
        message.contains("tuning: note 0 is above Nyquist"),
        "{message}"
    );
}

// a scene with `filter = <expr>`, or no filter for ""
fn with_filter(filter: &str) -> anyhow::Result<Scene> {
    let field = if filter.is_empty() {
        String::new()
    } else {
        format!("filter = {filter},")
    };
    let source = format!(
        r#"
        local filter = synth.filter
        return synth.scene({{ {field} }})
        "#
    );
    load_source(&source, "test", 48000)
}

#[test]
fn no_filter_means_none() {
    assert_eq!(with_filter("").unwrap().filter, None);
}

#[test]
fn lowpass_reads_into_filter() {
    let scene = with_filter("filter.lowpass({ cutoff = 800 })").unwrap();
    assert_eq!(
        scene.filter,
        Some(crate::spec::Filter {
            kind: crate::spec::Kind::Lowpass,
            cutoff: 800.0,
            damping: std::f32::consts::SQRT_2,
            root: 1.0,
            cutoff_mod: None,
        })
    );
}

#[test]
fn cutoff_mod_bakes_an_lfo_in_its_unit() {
    for (depth, unit) in [
        ("depth_hz = 300", crate::spec::Unit::Hz),
        ("depth_octaves = 1.5", crate::spec::Unit::Octaves),
    ] {
        let lfo = format!("synth.lfo({{ rate = 0.5, {depth} }})");
        let scene = with_filter(&format!(
            "filter.lowpass({{ cutoff = 800, cutoff_mod = {lfo} }})"
        ))
        .unwrap();
        assert!(scene.clean());
        let sweep = scene.filter.unwrap().cutoff_mod.unwrap();
        assert_eq!(sweep.unit, unit);
        assert_eq!(sweep.lfo.rate, 0.5);
        assert!(
            [300.0, 1.5].contains(&sweep.lfo.depth),
            "{}",
            sweep.lfo.depth
        );
        assert_eq!(rising_zero(&sweep.lfo.cycle), Some(0));
    }
}

#[test]
fn bell_gain_converts_from_db() {
    let scene = with_filter("filter.bell({ cutoff = 1000, gain = 6 })").unwrap();
    let root = scene.filter.unwrap().root;
    assert!((root - 10f32.powf(6.0 / 80.0)).abs() < 1e-4, "root {root}");
}

#[test]
fn full_resonance_reaches_min_damping() {
    let scene = with_filter("filter.lowpass({ cutoff = 800, resonance = 1 })").unwrap();
    assert_eq!(scene.filter.unwrap().damping, crate::spec::MIN_DAMPING);
}

#[test]
fn filter_in_sequence_file() {
    let scene = load_source(&case("filter_in_sequence_file"), "test", 48000).unwrap();
    assert_eq!(scene.filter.unwrap().kind, crate::spec::Kind::Highpass);
}

#[test]
fn filter_report_keeps_written_values() {
    let scene = with_filter("filter.bell({ cutoff = 1000, resonance = 0.5, gain = 6 })").unwrap();
    let report = scene.filter_report.as_ref().unwrap();
    assert_eq!(report.kind, "bell");
    assert_eq!(report.cutoff, 1000.0);
    assert_eq!(report.resonance, Some(0.5));
    assert_eq!(report.gain, Some(6.0));
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
    assert!(scene.clean());
}

#[test]
fn shelf_report_has_no_resonance() {
    let scene = with_filter("filter.low_shelf({ cutoff = 200, gain = -3 })").unwrap();
    let report = scene.filter_report.unwrap();
    assert_eq!(report.resonance, None);
    assert_eq!(report.gain, Some(-3.0));
}

#[test]
fn cutoff_above_ceiling_warns() {
    // the ceiling at 48 kHz is 0.49 × 48000 = 23520 Hz
    let scene = with_filter("filter.lowpass({ cutoff = 30000 })").unwrap();
    let warnings = &scene.filter_report.as_ref().unwrap().diagnostics;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].message.contains("23520"), "{}", warnings[0]);
    assert!(!scene.clean());
}

#[test]
fn cutoff_below_floor_warns() {
    let scene = with_filter("filter.highpass({ cutoff = 5 })").unwrap();
    let warnings = &scene.filter_report.as_ref().unwrap().diagnostics;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(!scene.clean());
}

#[test]
fn the_root_reexports_every_module() {
    let lua = mlua::Lua::new();
    lua_register(&lua, None, None).unwrap();

    // the constructors' helper is theirs, not a scene's
    for (name, _) in MODULES
        .iter()
        .filter(|(name, _)| *name != module::CONSTRUCT)
    {
        let Some(short) = name.strip_prefix("synth.") else {
            continue;
        };
        // the same table, not a copy: a module is loaded once per state
        let same: bool = lua
            .load(format!(
                r#"return rawequal(require("synth").{short}, require("{name}"))"#
            ))
            .eval()
            .unwrap();
        assert!(same, "synth.{short} is not re-exported by the root");
    }
}

#[test]
fn structure_records_every_constructed_table_by_path() {
    let scene = load_source(
        &case("structure_records_every_constructed_table_by_path"),
        "song.lua",
        48000,
    )
    .unwrap();
    let found: Vec<(&str, &str, &str)> = scene
        .structure
        .iter()
        .map(|node| (node.path.as_str(), node.kind.as_str(), node.at.as_str()))
        .collect();
    assert_eq!(
        found,
        vec![
            // the root is a tail call, so it is named by its file
            ("", "scene", "song.lua"),
            ("play[1]", "sequence", "song.lua:5"),
            ("play[1].instruments.tri", "instrument", "song.lua:1"),
            ("play[1].instruments.tri.envelope", "envelope", "song.lua:3"),
            ("play[1].instruments.tri.oscillator", "osc", "song.lua:2"),
        ]
    );
}

#[test]
fn the_default_scene_loads_clean() {
    // what `synth tui` plays with no file; nothing else exercises it
    let scene = load_default(48000, None).unwrap();
    assert!(scene.clean(), "default.lua raised warnings");
    assert_eq!(scene.structure[0].kind, "scene");
}

/// Calls a constructor module, which is a table with `__call`, as Lua would.
fn construct(lua: &mlua::Lua, module: &str, opts: mlua::Table) -> mlua::Table {
    let require: mlua::Function = lua.globals().get("require").unwrap();
    let table: mlua::Table = require.call(module).unwrap();
    let call: mlua::Function = table.metatable().unwrap().get("__call").unwrap();
    call.call((table, opts)).unwrap()
}

#[test]
fn every_lua_default_passes_rust_validation() {
    // Lua owns the defaults and Rust owns what is valid; this keeps the two
    // from drifting apart
    let lua = mlua::Lua::new();
    lua_register(&lua, None, None).unwrap();
    let empty = || lua.create_table().unwrap();

    let envelope = construct(&lua, "synth.envelope", empty());
    super::schema::ENVELOPE.check(&envelope, None).unwrap();
    let instrument = construct(&lua, "synth.instrument", empty());
    super::schema::INSTRUMENT.check(&instrument, None).unwrap();
    let keyboard = construct(&lua, "synth.input.keyboard", empty());
    super::schema::KEYBOARD.check(&keyboard, None).unwrap();

    // a sequence needs one step to resolve, which takes every step default
    let opts: mlua::Table = lua
        .load(case("every_lua_default_passes_rust_validation"))
        .eval()
        .unwrap();
    let sequence = construct(&lua, "synth.sequence", opts);
    super::schema::SEQUENCE.check(&sequence, None).unwrap();
    let steps: mlua::Table = sequence.get("steps").unwrap();
    for step in steps.sequence_values::<mlua::Table>() {
        super::schema::STEP.check(&step.unwrap(), None).unwrap();
    }
}

/// A scene in `tests/lua/loader/{case}/`, the folder its modules sit in.
fn fixture(case: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/lua/loader")
        .join(case)
        .join("song.lua")
}

#[test]
fn a_scene_requires_modules_beside_it() {
    load(&fixture("beside"), 48000, None).unwrap();
}

#[test]
fn a_scene_requires_from_the_custom_folder_after_its_own() {
    let custom = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lua/loader/custom");
    load(&fixture("from_custom"), 48000, Some(&custom)).unwrap();
}

#[test]
fn a_file_beside_the_scene_replaces_a_built_in() {
    load(&fixture("shadow"), 48000, None).unwrap();
}

#[test]
fn a_missing_module_lists_only_the_scene_folder() {
    let song = fixture("missing");
    let error = load(&song, 48000, None).err().expect("nowhere.lua");
    let message = format!("{error:#}");
    let looked = song.with_file_name("nowhere.lua");
    assert!(
        message.contains(&format!("no file '{}'", looked.display())),
        "{message}"
    );
    // neither the cwd nor the system's Lua folders are searched
    assert!(!message.contains("'./nowhere.lua'"), "{message}");
    assert!(!message.contains("/usr/"), "{message}");
}

#[test]
fn a_module_name_cannot_leave_its_folder() {
    for name in ["..secret", "a..b", "a/b", ""] {
        let error = load_source(&format!("return require('{name}')"), "test", 48000)
            .err()
            .expect(name);
        assert!(
            format!("{error:#}").contains("is not a module name"),
            "{name}: {error:#}"
        );
    }
}

/// The `.lua` files in `tests/lua/{folder}/`, sorted.
fn lua_files(folder: &str) -> Vec<std::path::PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/lua")
        .join(folder);
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "lua"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no cases in {}", dir.display());
    files
}

/// The Lua in `tests/lua/cases/{name}.lua`.
fn case(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/lua/cases")
        .join(format!("{name}.lua"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// A Debug form, `Name { a: 1, b: "x" }`, as its name and its top-level
/// `field: value` entries.
fn debug_parts(debug: &str) -> (&str, Vec<&str>) {
    let end = debug
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(debug.len());
    let (name, rest) = debug.split_at(end);
    let Some(body) = rest
        .trim()
        .strip_prefix('{')
        .and_then(|body| body.strip_suffix('}'))
    else {
        return (name, Vec::new());
    };
    let mut parts = Vec::new();
    let (mut depth, mut quote, mut escaped, mut start) = (0, None, false, 0);
    for (i, c) in body.char_indices() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == open {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '{' | '[' | '(' => depth += 1,
            '}' | ']' | ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(body[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(body[start..].trim());
    parts.retain(|part| !part.is_empty());
    (name, parts)
}

/// Whether `error` matches `pattern`, `Error::Variant { field: value, .. }`:
/// each listed field equals that field's Debug text, and without `..` the
/// listed fields are all of them.
fn matches_variant(error: &Error, pattern: &str) -> bool {
    let Some(pattern) = pattern.strip_prefix("Error::") else {
        return false;
    };
    let debug = format!("{error:?}");
    let (name, fields) = debug_parts(&debug);
    let (want, mut wanted) = debug_parts(pattern);
    let open = wanted.contains(&"..");
    wanted.retain(|field| *field != "..");
    name == want
        && wanted.iter().all(|field| fields.contains(field))
        && (open || wanted.len() == fields.len())
}

/// Every scene in `tests/lua/reject/` fails to load with the error on its
/// first line, `-- expect: …`, where `{file}` stands for the file's name.
/// A second line, `-- expect-variant: Error::Variant { field: value, .. }`,
/// also matches the typed error it downcasts to, field by field in Debug
/// form; see [`matches_variant`]. Each file is loaded under its bare name, so an
/// expected error never holds a path that differs between machines.
#[test]
fn every_rejected_scene_fails_with_its_expected_error() {
    let mut failures = Vec::new();
    for path in &lua_files("reject") {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let source = std::fs::read_to_string(path).unwrap();
        let mut lines = source.lines();
        let Some(expected) = lines
            .next()
            .and_then(|line| line.strip_prefix("-- expect: "))
        else {
            failures.push(format!("{name}: the first line must be `-- expect: …`"));
            continue;
        };
        let expected = expected.replace("{file}", &name);
        let want = lines
            .next()
            .and_then(|line| line.strip_prefix("-- expect-variant: "));
        let error = match load_source(&source, &name, 48000) {
            Ok(_) => {
                failures.push(format!("{name}: loaded, expected `{expected}`"));
                continue;
            }
            Err(error) => error,
        };
        let message = format!("{error:#}");
        if !message.contains(&expected) {
            failures.push(format!("{name}: expected `{expected}`\n    got {message}"));
        }
        if let Some(want) = want {
            match error.downcast_ref::<Error>() {
                Some(typed) if matches_variant(typed, want) => {}
                Some(typed) => {
                    failures.push(format!("{name}: expected {want}\n    got Error::{typed:?}"));
                }
                None => failures.push(format!("{name}: expected {want}, got no typed error")),
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Every scene in `tests/lua/warn/` loads with exactly the diagnostics its
/// first lines list, one `-- expect: <kind> <line> <message>` each. `<line>`
/// is `-` for a diagnostic with no line, and `\t` in a message is a tab.
#[test]
fn every_warned_scene_raises_exactly_its_expected_diagnostics() {
    let mut failures = Vec::new();
    for path in &lua_files("warn") {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let source = std::fs::read_to_string(path).unwrap();
        let mut expected: Vec<String> = source
            .lines()
            .map_while(|line| line.strip_prefix("-- expect: "))
            .map(|line| line.replace("\\t", "\t"))
            .collect();
        if expected.is_empty() {
            failures.push(format!("{name}: the first line must be `-- expect: …`"));
            continue;
        }
        let scene = match load_source(&source, &name, 48000) {
            Ok(scene) => scene,
            Err(error) => {
                failures.push(format!("{name}: did not load: {error:#}"));
                continue;
            }
        };
        let reports = scene
            .reports
            .iter()
            .flat_map(|(_, report)| &report.diagnostics);
        let filter = scene
            .filter_report
            .iter()
            .flat_map(|report| &report.diagnostics);
        let found: Vec<_> = scene
            .tuning_diagnostics
            .iter()
            .chain(reports)
            .chain(filter)
            .chain(&scene.printed)
            .collect();
        let prefix = format!("{name}:");
        let mut got: Vec<String> = found
            .iter()
            .map(|d| {
                let line =
                    d.at.as_deref()
                        .and_then(|at| at.strip_prefix(&prefix))
                        .unwrap_or("-");
                format!(
                    "{} {line} {}",
                    format!("{:?}", d.kind).to_lowercase(),
                    d.message
                )
            })
            .collect();
        expected.sort();
        got.sort();
        if got != expected {
            failures.push(format!("{name}: expected {expected:#?}\n    got {got:#?}"));
        }
        let warned = found
            .iter()
            .any(|d| d.severity() >= crate::spec::Severity::Warn);
        if scene.clean() == warned {
            failures.push(format!("{name}: clean() disagrees with its diagnostics"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn an_edited_built_in_copy_loads_in_place_of_the_built_in() {
    let custom = std::env::temp_dir().join(format!("synth-edited-load-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&custom);
    builtins::write(&custom).unwrap();
    let wave = custom.join("synth/wave.lua");
    let source = std::fs::read_to_string(&wave).unwrap();
    std::fs::write(
        &wave,
        source.replace("return wave", "wave.edited = true\nreturn wave"),
    )
    .unwrap();

    let scene = case("an_edited_built_in_copy_loads_in_place_of_the_built_in");
    load_in(&scene, "test", 48000, None, Some(&custom)).unwrap();
    // without the custom folder, the built-in loads and has no mark
    assert!(load_in(&scene, "test", 48000, None, None).is_err());
}

#[test]
fn every_starter_loads_in_one_scene() {
    let custom = std::env::temp_dir().join(format!("synth-starters-load-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&custom);
    starters::write(&custom).unwrap();
    let scene = load(&fixture("starters"), 48000, Some(&custom)).unwrap();
    assert!(scene.clean(), "{:?}", scene.reports);
}

#[test]
fn constructed_values_share_no_default() {
    load_source(&case("constructed_values_share_no_default"), "test", 48000).unwrap();
}

#[test]
fn an_osc_table_bakes_one_frame_per_wave_each_rising_from_zero() {
    let scene = load_source(
        &case("an_osc_table_bakes_one_frame_per_wave_each_rising_from_zero"),
        "scene.lua",
        48000,
    )
    .unwrap();
    let wave = &scene.timeline.instruments[0].wave();
    assert_eq!(wave.frame_count(), 3);
    assert_eq!(scene.reports[0].1.frames, 3);
    for k in 0..3 {
        assert_eq!(rising_zero(wave.frame(k)), Some(0), "frame {k}");
    }
    assert!(scene.clean(), "{:?}", scene.reports[0].1.diagnostics);
}

#[test]
fn a_missing_scene_file_is_matched_by_variant() {
    let path = std::env::temp_dir().join("synth-no-such-scene.lua");
    let error = load(&path, 48000, None).err().expect("no file");
    assert!(
        matches!(
            error.downcast_ref::<Error>(),
            Some(Error::Io { action: "reading", path: at, .. }) if *at == path
        ),
        "{error:#}"
    );
}

#[test]
fn one_waveform_warns_that_slopes_and_position_do_nothing() {
    let scene = load_source(
        &case("one_waveform_warns_that_slopes_and_position_do_nothing"),
        "scene.lua",
        48000,
    )
    .unwrap();
    let wave = &scene.timeline.instruments[0].wave();
    assert_eq!(wave.frame_count(), 1);
    assert_eq!(wave.blend(), (0, 0, 0.0));
    let unused: Vec<&str> = scene.reports[0]
        .1
        .diagnostics
        .iter()
        .filter(|d| d.kind == crate::spec::DiagnosticKind::Unused)
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        unused,
        [
            "osc has one waveform, so `slopes` does nothing",
            "osc has one waveform, so `position` does nothing",
        ]
    );
}

#[test]
fn a_position_mod_bakes_an_lfo_that_starts_from_rest() {
    let scene = load_source(
        &case("a_position_mod_bakes_an_lfo_that_starts_from_rest"),
        "scene.lua",
        48000,
    )
    .unwrap();
    let lfo = scene.timeline.instruments[0]
        .wave()
        .position_mod
        .as_ref()
        .unwrap();
    assert_eq!((lfo.rate, lfo.depth), (0.5, 0.3));
    assert_eq!(rising_zero(&lfo.cycle), Some(0));
    assert!(scene.clean(), "{:?}", scene.reports[0].1.diagnostics);
}

#[test]
fn one_waveform_bakes_no_lfo_and_warns_about_position_mod() {
    let scene = load_source(
        &case("one_waveform_bakes_no_lfo_and_warns_about_position_mod"),
        "scene.lua",
        48000,
    )
    .unwrap();
    assert!(scene.timeline.instruments[0].wave().position_mod.is_none());
    assert!(scene.reports[0]
        .1
        .diagnostics
        .iter()
        .any(|d| d.message == "osc has one waveform, so `position_mod` does nothing"));
}

#[test]
fn osc_fills_position_mod_depth_on_a_copy() {
    let scene = load_source(
        &case("osc_fills_position_mod_depth_on_a_copy"),
        "scene.lua",
        48000,
    )
    .unwrap();
    let lfo = scene.timeline.instruments[0]
        .wave()
        .position_mod
        .as_ref()
        .unwrap();
    assert_eq!(lfo.depth, 0.25);
}

#[test]
fn the_sweep_scene_loads_clean() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("lua/sweep.lua");
    let scene = load(&path, 48000, None).unwrap();
    assert!(scene.clean(), "{:?}", scene.reports[0].1.diagnostics);
}

/// What `chunk` returns inside the sandbox of a state with the modules
/// registered, as a scene would see it.
fn sandboxed<T: mlua::FromLuaMulti>(chunk: &str) -> T {
    let lua = mlua::Lua::new();
    lua_register(&lua, None, None).unwrap();
    sandbox::chunk(&lua, chunk, "test").unwrap().eval().unwrap()
}

#[test]
fn package_cpath_is_not_searched() {
    let lua = mlua::Lua::new();
    lua_register(&lua, None, None).unwrap();
    let cpath: String = lua
        .load(case("package_cpath_is_not_searched"))
        .eval()
        .unwrap();
    assert_eq!(cpath, "");
}

#[test]
fn the_globals_table_is_the_sandbox() {
    let (same, io, package, version): (bool, mlua::Value, mlua::Value, mlua::Value) =
        sandboxed(&case("the_globals_table_is_the_sandbox"));
    assert!(same, "_G is not its own _G");
    assert!(io.is_nil(), "_G.io is reachable");
    assert!(package.is_nil(), "_G.package is reachable");
    assert!(version.is_nil(), "_VERSION is reachable");
}

#[test]
fn the_kept_globals_are_there() {
    for name in [
        "string.rep",
        "table.insert",
        "math.sin",
        "bit.band",
        "coroutine.wrap",
        "pairs",
        "pcall",
        "setmetatable",
        "unpack",
        "require",
        "load",
        "loadstring",
    ] {
        let found: mlua::Value = sandboxed(&format!("return {name}"));
        assert!(!found.is_nil(), "{name} is missing");
    }
}

#[test]
fn a_loaded_chunk_runs_in_the_sandbox() {
    let (io, os, pieces): (mlua::Value, mlua::Value, i64) =
        sandboxed(&case("a_loaded_chunk_runs_in_the_sandbox"));
    assert!(io.is_nil(), "load reached io");
    assert!(os.is_nil(), "loadstring reached os");
    assert_eq!(pieces, 2);
}

#[test]
fn load_rejects_a_binary_chunk() {
    let lua = mlua::Lua::new();
    lua_register(&lua, None, None).unwrap();
    let compiled = lua
        .load(case("load_rejects_a_binary_chunk"))
        .into_function()
        .unwrap()
        .dump(true);
    let load: mlua::Function = sandbox::environment(&lua).unwrap().get("load").unwrap();
    let (chunk, message): (mlua::Value, Option<String>) =
        load.call(lua.create_string(&compiled).unwrap()).unwrap();
    assert!(chunk.is_nil());
    assert!(
        message.as_deref().is_some_and(|m| m.contains("binary")),
        "{message:?}"
    );
}

#[test]
fn a_module_from_disk_runs_in_the_sandbox() {
    load(&fixture("sandboxed"), 48000, None).unwrap();
}

/// A custom folder whose `synth/wave.lua` is marked but still matches its
/// recorded base, as an untouched copy from an older built-in does.
fn custom_with_a_stale_copy(case: &str) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let custom = std::env::temp_dir().join(format!("synth-{case}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&custom);
    builtins::write(&custom).unwrap();
    let dir = custom.join("synth");
    let copy = "return { stale = true }\n";
    std::fs::write(dir.join("wave.lua"), copy).unwrap();
    let hash = format!("{:x}", Sha256::digest(copy.as_bytes()));
    std::fs::write(dir.join(".base.sha256"), format!("{hash}  wave.lua\n")).unwrap();
    custom
}

#[test]
fn a_copy_matching_its_base_does_not_replace_the_built_in() {
    let custom = custom_with_a_stale_copy("stale-copy");
    load_in(
        &case("a_copy_matching_its_base_is_skipped"),
        "test",
        48000,
        None,
        Some(&custom),
    )
    .unwrap();
}

#[test]
fn a_scene_in_the_custom_folder_skips_a_copy_matching_its_base() {
    let custom = custom_with_a_stale_copy("stale-in-folder");
    load_in(
        &case("a_copy_matching_its_base_is_skipped"),
        "test",
        48000,
        Some(&custom),
        Some(&custom),
    )
    .unwrap();
}

#[test]
fn a_synth_name_with_no_built_in_loads_from_the_custom_folder() {
    let custom = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lua/loader/custom");
    load(&fixture("synth_extra"), 48000, Some(&custom)).unwrap();
}

#[test]
fn a_scene_error_names_its_file_without_internal_frames() {
    let source = case("a_scene_error_names_its_file_without_internal_frames");
    let error = load_source(&source, "e.lua", 48000).err().expect("error()");
    let message = format!("{error:#}");
    assert!(
        message.contains("e.lua:2: no tuning for this key"),
        "{message}"
    );
    assert!(!message.contains("[string"), "{message}");
    assert!(!message.contains("[C]"), "{message}");
    assert!(message.contains("e.lua:2: in main chunk"), "{message}");
}

#[test]
fn an_error_from_an_embedded_module_keeps_only_the_scene_frames() {
    let error = load_source(
        &case("an_error_from_an_embedded_module_keeps_only_the_scene_frames"),
        "g.lua",
        48000,
    )
    .err()
    .expect("offest");
    let message = format!("{error:#}");
    let frames: Vec<&str> = message
        .lines()
        .skip_while(|line| !line.starts_with("stack traceback:"))
        .skip(1)
        .collect();
    assert_eq!(frames, ["\tg.lua:2: in main chunk"], "{message}");
}

#[test]
fn a_traceback_of_only_internal_frames_is_dropped() {
    let error = mlua::Error::RuntimeError(
        "boom\nstack traceback:\n\t[C]: in ?\n\t[string \"synth.osc\"]:9: in function 'osc'"
            .to_string(),
    );
    assert_eq!(error::trimmed(error).to_string(), "runtime error: boom");
}

#[test]
fn a_required_module_is_named_by_its_path() {
    let error = load(&fixture("bad_module"), 48000, None)
        .err()
        .expect("inner");
    let message = format!("{error:#}");
    // Lua cuts a long path to `...tail`, so only the file name is fixed
    assert!(message.contains("bad.lua:1: inner"), "{message}");
    assert!(!message.contains("[string"), "{message}");
}

#[test]
fn play_starts_every_sequence_together() {
    let scene = load_source(&case("play_starts_every_sequence_together"), "test", 48000).unwrap();
    assert_eq!(scene.timeline.instruments.len(), 2);
    assert_eq!(scene.sequences.len(), 2);
    assert_eq!(scene.sequences[1].step_ms, 500.0, "bpm is the scene's");
    let ons: Vec<(u64, usize, u8)> = scene
        .timeline
        .events
        .iter()
        .filter_map(|(at, event)| match event {
            crate::spec::Event::NoteOn {
                instrument, note, ..
            } => Some((*at, *instrument, *note)),
            _ => None,
        })
        .collect();
    assert_eq!(ons, [(0, 0, 60), (0, 1, 48), (48000, 0, 62)]);
}
