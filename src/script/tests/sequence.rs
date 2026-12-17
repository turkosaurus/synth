use super::*;

// 48000 Hz at 60 bpm makes one beat exactly 48000 samples.
// `steps` may play the instruments `a` and `b`.
fn seq(steps: &str) -> Scene {
    let source = format!(
        r#"
        local a, b = synth.instrument({{}}), synth.instrument({{}})
        return synth.scene({{
            bpm = 60,
            play = {{ synth.sequence({{ steps = {steps} }}) }},
        }})
        "#
    );
    load_source(&source, "test", 48000).unwrap()
}

#[test]
fn steps_land_one_beat_apart() {
    let scene = seq("{ a:note(69), synth.rest, a:note(69) }");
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
    let scene = seq("{ a:note(69, { duration = 0.25 }) }");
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
    let scene = seq("{ a:note(69, { duration = 3 }), a:note(72) }");
    assert_eq!(offs(&scene), vec![48_000 + 24_000, 3 * 48_000]);
}

#[test]
fn a_long_note_keeps_its_off_under_another_instrument() {
    let scene = seq("{ a:note(69, { duration = 3 }), b:note(69) }");
    assert_eq!(offs(&scene), vec![48_000 + 24_000, 3 * 48_000]);
}

#[test]
fn a_long_note_emits_no_off_when_its_pitch_retriggers() {
    // the retrigger takes this note's voice; left unclamped, the Off at
    // beat 3 would release the *second* note instead
    let scene = seq("{ a:note(69, { duration = 3 }), a:note(69) }");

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
    let scene = seq("{ a:note(69, { duration = 1 }), a:note(69) }");
    assert_eq!(offs(&scene), vec![48_000 + 24_000]);
}

#[test]
fn an_off_landing_on_a_different_pitch_is_kept() {
    let scene = seq("{ a:note(69, { duration = 1 }), a:note(72) }");
    assert_eq!(offs(&scene), vec![48_000, 48_000 + 24_000]);
}

fn note_ons(scene: &Scene) -> Vec<(u64, usize, u8)> {
    scene
        .timeline
        .events
        .iter()
        .filter_map(|(at, e)| match e {
            crate::spec::Event::NoteOn {
                instrument, note, ..
            } => Some((*at, *instrument, *note)),
            crate::spec::Event::NoteOff { .. }
            | crate::spec::Event::AllNotesOff { .. }
            | crate::spec::Event::AllSoundOff { .. } => None,
        })
        .collect()
}

#[test]
fn each_note_plays_on_its_own_instrument() {
    let scene = seq("{ a:note(69), a:note(71), b:note(72) }");
    let used: Vec<usize> = note_ons(&scene).iter().map(|on| on.1).collect();
    assert_eq!(used[0], used[1]);
    assert_ne!(used[1], used[2]);
}

#[test]
fn an_instrument_bakes_once_however_many_notes_it_plays() {
    let scene = seq("{ a:note(60), a:note(62), a:note(64) }");
    assert_eq!(scene.timeline.instruments.len(), 1);
    assert_eq!(scene.reports.len(), 1);
}

#[test]
fn two_calls_with_the_same_options_are_two_instruments() {
    let scene = seq("{ synth.instrument({}):note(60), synth.instrument({}):note(60) }");
    assert_eq!(scene.timeline.instruments.len(), 2);
}

#[test]
fn instruments_are_numbered_in_the_order_the_notes_reach_them() {
    let scene = seq("{ b:note(60), a:note(62), b:note(64) }");
    let used: Vec<usize> = note_ons(&scene).iter().map(|on| on.1).collect();
    assert_eq!(used, vec![0, 1, 0]);
}

#[test]
fn a_chord_and_a_list_start_together_on_one_step() {
    let scene = seq("{ { a:notes({ 60, 64 }), b:note(36) }, synth.rest, a:note(67) }");
    assert_eq!(
        note_ons(&scene),
        vec![(0, 0, 60), (0, 0, 64), (0, 1, 36), (96_000, 0, 67)]
    );
    assert_eq!(scene.sequences[0].steps, 3);
}

#[test]
fn a_name_labels_the_report() {
    let scene = seq(r#"{ synth.instrument({ name = "kit" }):note(36) }"#);
    assert_eq!(scene.reports[0].0, "kit");
}

#[test]
fn an_unnamed_instrument_is_labelled_by_its_line() {
    let scene = seq("{ a:note(60) }");
    assert_eq!(scene.reports[0].0, "test:2");
}

#[test]
fn two_instruments_with_one_name_show_their_lines() {
    let scene = seq(r#"{
            synth.instrument({ name = "kit" }):note(36),
            synth.instrument({ name = "kit" }):note(38),
        }"#);
    let labels: Vec<&str> = scene
        .reports
        .iter()
        .map(|(label, _)| label.as_str())
        .collect();
    assert_eq!(labels, vec!["kit (test:6)", "kit (test:7)"]);
}

#[test]
fn an_instrument_from_the_home_folder_is_labelled_by_its_file() {
    let custom = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lua/loader/home");
    let scene = load(&fixture("from_home"), 48000, Some(&custom), warn()).unwrap();
    assert_eq!(scene.reports[0].0, "lead");
}

#[test]
fn a_scene_playing_many_instruments_warns() {
    let source = case("a_scene_playing_many_instruments_warns");
    let load = |most| load_in(&source, "test", 48000, None, None, most, false).unwrap();
    assert!(load(3).clean());
    let scene = load(2);
    assert_eq!(scene.diagnostics.len(), 1);
    assert_eq!(
        scene.diagnostics[0].kind,
        DiagnosticKind::Instruments { built: 3, most: 2 }
    );
    assert!(!scene.clean());
}

fn with_voices(voice_count: &str) -> Result<Scene, Error> {
    let source = format!(
        r#"
        return synth.scene({{
            bpm = 60,
            play = {{ synth.sequence({{
                steps = {{ synth.instrument({{ {voice_count} }}):note(69) }},
            }}) }},
        }})
        "#
    );
    load_source(&source, "test", 48000)
}

#[test]
fn voice_count_defaults_to_32() {
    let scene = with_voices("").unwrap();
    assert_eq!(scene.timeline.instruments[0].voice_count(), 32);
}

#[test]
fn voice_count_reaches_the_instrument() {
    let scene = with_voices("voice_count = 8").unwrap();
    assert_eq!(scene.timeline.instruments[0].voice_count(), 8);
}

#[test]
fn a_step_emits_its_midi_note() {
    let scene = seq("{ a:note(69) }");
    match scene.timeline.events[0].1 {
        crate::spec::Event::NoteOn { note, .. } => assert_eq!(note, 69),
        _ => panic!("expected a note on first"),
    }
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
    let source = case("list_builds_from_a_function_body");
    let scene = load_source(&source, "test", 48000).unwrap();

    // 3 iterations × 3 steps = 9 per pattern, chained twice
    assert_eq!(scene.sequences[0].steps, 18);
    assert_eq!(scene.sequences[0].chain, 2);
}

#[test]
fn a_chain_concatenates_patterns() {
    let scene = arranged(
        r#"
        chain = { { a:note(60), a:note(61) }, { a:note(70) }, { a:note(60), a:note(61) } },
        "#,
    );
    assert_eq!(scene.sequences[0].steps, 5); // 2 + 1 + 2
}

#[test]
fn loop_repeats_the_whole_chain() {
    let scene = arranged(
        r#"
        chain = { { a:note(60), synth.rest } },
        loop = 3,
        "#,
    );
    assert_eq!(scene.sequences[0].steps, 6); // 2 steps × 1 chain entry × 3 loops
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
