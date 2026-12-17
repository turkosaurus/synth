use super::*;

#[test]
fn live_bakes_every_folder_instrument_after_the_scenes_own_once_each() {
    let home = TempDir::new("live-candidates");
    home::ready(&home).unwrap();
    let instruments = home.join("instrument");
    std::fs::write(instruments.join("broken.lua"), "return 3").unwrap();
    let scene = home.join("song.lua");
    std::fs::write(
        &scene,
        r#"
local own = synth.instrument({ name = "own" })
local keys = synth.input.keyboard()
keys:connect(own)
local midi = synth.input.midi()
midi:connect(synth.instrument.sweep)
return synth.scene({ input = { keys, midi } })
"#,
    )
    .unwrap();
    let loaded = live(Some(&scene), 48000, Some(&home), warn()).unwrap();
    let labels: Vec<&str> = loaded.reports.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(labels, ["own", "sweep", "lead", "morph"]);
    assert_eq!(loaded.timeline.instruments.len(), 4);
    assert_eq!(loaded.keymap.instruments, [0]);
    assert!(
        loaded.diagnostics.iter().any(|d| matches!(
            &d.kind,
            DiagnosticKind::LeftOut { name, .. } if name == "broken"
        )),
        "{:?}",
        loaded.diagnostics
    );
    let plain = load(&scene, 48000, Some(&home), warn()).unwrap();
    assert_eq!(plain.reports.len(), 2);
}
