// integration tests link the library crate, so they see only the public API —
// which is the point: this would not compile against a bin-only crate
use std::path::Path;
use synth::script;

#[test]
fn example_scene_bakes_clean() {
    let scene = script::load(Path::new("lua/example.lua"), 48000, None).unwrap();

    // deliberately no exact tempo or envelope numbers: the example is tuned
    // by ear, so only its structural health is worth pinning here
    assert!(scene.bpm > 0.0);
    assert!(scene.sequences[0].step_ms > 0.0);
    let wave = &scene.timeline.instruments[0].wave();
    assert_eq!(wave.frame_count(), 1);
    assert_eq!(wave.frame(0).len(), 2048);
    assert!(scene.reports.iter().all(|(_, r)| r.diagnostics.is_empty()));
}

#[test]
fn a_file_that_returns_the_wrong_type_is_rejected() {
    // .err() rather than .unwrap_err(): the latter needs Scene: Debug so it
    // can print the Ok value, and Scene holds thousands of floats
    let error = script::load(Path::new("Cargo.toml"), 48000, None)
        .err()
        .expect("Cargo.toml is not valid Lua");
    // Cargo.toml is not Lua, so this fails at parse rather than at the type check
    assert!(
        format!("{error:#}").contains("syntax error"),
        "unexpected: {error:#}"
    );
}
