use std::collections::HashMap;
use std::time::Duration;

use super::*;
use crate::input::keyboard::Kind;
use crate::spec::{Key, Keymap};

pub(crate) fn model() -> Model {
    let keymap = Keymap {
        notes: HashMap::from([('a', 60)]),
        name: None,
        octave_up: vec![Key::Char('=')],
        octave_down: vec![],
        stop: vec![],
        scope: vec![Key::Tab],
        scroll_up: vec![Key::Up],
        scroll_down: vec![Key::Down],
        page_up: vec![Key::PageUp],
        page_down: vec![Key::PageDown],
        scroll_top: vec![Key::Home],
        scroll_end: vec![Key::End],
        pick: vec![Key::Enter],
        help: vec![Key::Char('?')],
        quit: vec![Key::Char('q')],
        quit_now: vec![Key::Ctrl('c'), Key::Ctrl('d')],
        gate: Duration::ZERO,
        autorepeat: Duration::ZERO,
        doubletap: Duration::ZERO,
        velocity: 100,
        octave: 0,
        octave_low: 0,
        octave_high: 1,
        instruments: vec![0],
    };
    Model {
        keyboard: Keyboard::new(keymap, Gating::Held, 0),
        freqs: crate::spec::Freqs::unchecked([0.0; 128]),
        help: false,
        asking: false,
        scope: Selection {
            stream: 0,
            pick: Pick::Mix,
        },
        streams: vec![2],
        page: 4,
        scroll: Scroll::default(),
        focus: Focus::Log,
        picker: Picker::new(3, 0),
    }
}

fn key(ch: char, ctrl: bool) -> Msg {
    Msg::Key(
        Stroke {
            key: Key::Char(ch),
            kind: Kind::Press,
            ctrl,
        },
        read(),
    )
}

// one instant for every key, so a test can name the trigger it expects
fn read() -> Instant {
    static READ: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *READ.get_or_init(Instant::now)
}

fn send(model: &mut Model, msg: Msg) -> Vec<Cmd> {
    let mut cmds = Vec::new();
    let _ = model.update(msg, &mut Vec::new(), &mut cmds);
    cmds
}

fn quits(model: &mut Model, msg: Msg) -> bool {
    model
        .update(msg, &mut Vec::new(), &mut Vec::new())
        .is_break()
}

#[test]
fn the_scope_key_moves_the_scope() {
    let mut model = model();
    let tab = Msg::Key(
        Stroke {
            key: Key::Tab,
            kind: Kind::Press,
            ctrl: false,
        },
        read(),
    );
    assert!(send(&mut model, tab).is_empty());
    assert_eq!(model.scope.pick, Pick::Channel(0));
    assert_eq!(model.glance().scope, model.scope);
}

#[test]
fn a_note_key_plays() {
    let mut model = model();
    assert_eq!(
        send(&mut model, key('a', false)),
        vec![Cmd::Play(
            Event::NoteOn {
                instrument: 0,
                note: 60,
                velocity: 100,
            },
            Origin::Key { read: read() },
        )]
    );
}

#[test]
fn a_drawn_frame_is_counted() {
    let (_, _, records) = audio::timing(1, 1, 1);
    let mut timing = Timing {
        latency: Latency::new(Duration::from_secs(5)),
        requested: None,
        records,
    };
    timing.drawn(Instant::now());
    assert_eq!(timing.latency.view.per_second(), 1);
}

#[test]
fn a_key_closes_help_and_still_plays() {
    let mut model = model();
    send(&mut model, key('?', false));
    assert!(model.help);
    assert_eq!(send(&mut model, key('a', false)).len(), 1);
    assert!(!model.help);
}

#[test]
fn a_key_closes_help_and_still_moves_the_octave() {
    let mut model = model();
    send(&mut model, key('?', false));
    send(&mut model, key('=', false));
    assert!(!model.help);
    assert_eq!(model.keyboard.octave(), (1, false));
}

#[test]
fn the_help_key_keeps_help_up() {
    let mut model = model();
    send(&mut model, key('?', false));
    send(&mut model, key('?', false));
    assert!(model.help);
}

#[test]
fn a_release_leaves_help_up() {
    let mut model = model();
    send(&mut model, key('a', false));
    send(&mut model, key('?', false));
    let release = Msg::Key(
        Stroke {
            key: Key::Char('a'),
            kind: Kind::Release,
            ctrl: false,
        },
        read(),
    );
    assert_eq!(send(&mut model, release).len(), 1, "the note still ends");
    assert!(model.help);
}

#[test]
fn the_quit_key_asks_and_y_quits() {
    let mut model = model();
    assert!(!quits(&mut model, key('q', false)));
    assert!(model.glance().asking);
    assert!(quits(&mut model, key('y', false)));
}

#[test]
fn any_other_key_cancels_the_quit_prompt_and_does_nothing_else() {
    let mut model = model();
    send(&mut model, key('q', false));
    assert_eq!(send(&mut model, key('a', false)), vec![]);
    assert!(!model.asking);
    assert_eq!(send(&mut model, key('a', false)).len(), 1);
}

#[test]
fn quit_now_quits_from_the_prompt() {
    let mut model = model();
    send(&mut model, key('q', false));
    assert!(quits(&mut model, key('d', true)));
}

#[test]
fn ctrl_c_quits_with_or_without_the_overlay() {
    let mut model = model();
    assert!(quits(&mut model, key('c', true)));
    send(&mut model, key('?', false));
    assert!(quits(&mut model, key('c', true)));
}

#[test]
fn input_never_allocates_and_reports_a_full_queue() {
    let mut fixed = model();
    // a zero gate is due at the next tick
    fixed.keyboard = Keyboard::new(fixed.keyboard.keymap().clone(), Gating::Fixed, 0);
    for model in [model(), fixed] {
        never_allocates(model);
    }
}

fn never_allocates(model: Model) {
    let (tx, _events) = rtrb::RingBuffer::new(1);
    let (mut stamps, _, _) = audio::timing(1, 1, 1);
    let mut faults = Faults::new(1);
    let stats = Arc::new(Stats::default());
    let mut input = Input::new(
        model,
        Ring {
            tx,
            stamps: stamps.remove(0),
            stats: Arc::clone(&stats),
            faults: faults.ring(),
            labels: Arc::from([]),
            from: crate::input::Source::Keyboard,
        },
        Arc::new(AtomicUsize::new(0)),
    );
    let release = Msg::Key(
        Stroke {
            key: Key::Char('a'),
            kind: Kind::Release,
            ctrl: false,
        },
        read(),
    );
    let info = allocation_counter::measure(|| {
        // the note-on fills the queue, so its note-off is dropped,
        // from the release when Held and the tick when Fixed
        let _ = input.update(key('a', false));
        let _ = input.update(release);
        let _ = input.update(Msg::Tick);
        let _ = input.update(key('?', false));
    });
    assert_eq!(info.count_total, 0);
    assert_eq!(stats.snapshot().dropped, 1);
    faults.drain();
    assert_eq!(faults.last(), Some(Fault::Dropped));
}

#[test]
fn input_can_be_owned_by_another_thread() {
    fn send<T: Send>() {}
    send::<Input>();
}

#[test]
fn the_glance_shows_what_a_key_changed() {
    let mut model = model();
    let before = model.glance();
    send(&mut model, key('a', false));
    let after = model.glance();
    assert_eq!(after.sounding, Some(60));
    assert_eq!(after.last_key, Some('a'));
    assert_ne!(before, after);
    send(&mut model, key('?', false));
    assert!(model.glance().help);
}

fn config(channel: usize) -> Config {
    let mut config = crate::script::config_defaults();
    config.input.audio.channel = channel;
    config
}

fn streams() -> Vec<Stream> {
    let (_, tee) = audio::tee(4, 2);
    vec![
        Stream::new("output.audio", 48_000.0, tee),
        Stream::missing("input.audio", 48_000.0),
    ]
}

#[test]
fn a_missing_input_audio_can_still_be_the_source() {
    let mut config = config(0);
    config.tui.source_stream = StreamName::InputAudio;
    config.tui.source_channel = 2;
    let selection = selection(&config, &streams()).unwrap();
    assert_eq!(
        selection,
        Selection {
            stream: 1,
            pick: Pick::Mix
        }
    );
}

#[test]
fn the_input_audio_meter_reads_its_channel_or_the_loudest() {
    assert_eq!(meter_channel(&config(0), Some(2)).unwrap(), Channel::All);
    assert_eq!(meter_channel(&config(2), Some(2)).unwrap(), Channel::One(1));
}

#[test]
fn a_meter_channel_input_audio_lacks_is_named() {
    let error = meter_channel(&config(3), Some(2)).unwrap_err();
    assert!(
        matches!(
            error,
            Error::MeterChannel {
                channel: 3,
                channels: 2
            }
        ),
        "{error}"
    );
}

#[test]
fn with_no_input_audio_any_meter_channel_plays() {
    assert_eq!(meter_channel(&config(3), None).unwrap(), Channel::All);
}

#[test]
fn a_midi_event_is_stamped_with_its_arrival_and_a_full_ring_drops_it() {
    let (tx, mut events) = rtrb::RingBuffer::new(1);
    let (stamps, mut pushed) = rtrb::RingBuffer::new(1);
    let mut faults = Faults::new(1);
    let stats = Arc::new(Stats::default());
    let mut ring = Ring {
        tx,
        stamps,
        stats: Arc::clone(&stats),
        faults: faults.ring(),
        labels: Arc::from([]),
        from: crate::input::Source::Keyboard,
    };
    let on = Event::NoteOn {
        instrument: 0,
        note: 60,
        velocity: 90,
    };
    let origin = Origin::Midi { read: read() };
    let info = allocation_counter::measure(|| {
        ring.play(on, origin);
        ring.play(on, origin);
    });
    assert_eq!(info.count_total, 0);
    assert_eq!(events.pop(), Ok(on));
    assert_eq!(pushed.pop().map(|stamp| stamp.origin), Ok(origin));
    assert_eq!(stats.snapshot().dropped, 1);
    faults.drain();
    assert_eq!(faults.last(), Some(Fault::Dropped));
}

fn named(key: Key) -> Msg {
    Msg::Key(
        Stroke {
            key,
            kind: Kind::Press,
            ctrl: false,
        },
        read(),
    )
}

#[test]
fn scroll_keys_move_the_log_only_with_the_pointer_over_it() {
    let mut model = model();
    send(&mut model, Msg::Pointer(Focus::None));
    send(&mut model, named(Key::Up));
    send(&mut model, named(Key::PageUp));
    assert_eq!(model.glance().scroll, Scroll::default());
    send(&mut model, Msg::Pointer(Focus::Log));
    assert!(send(&mut model, named(Key::Up)).is_empty());
    send(&mut model, named(Key::PageUp));
    send(&mut model, named(Key::PageUp));
    send(&mut model, named(Key::Down));
    send(&mut model, named(Key::PageDown));
    assert_eq!(model.glance().scroll.lines, 1 + 4 + 4 - 1 - 4);
    send(&mut model, Msg::Pointer(Focus::None));
    send(&mut model, named(Key::PageUp));
    assert_eq!(model.glance().scroll.lines, 4);
}

#[test]
fn the_wheel_moves_a_line_wherever_the_input_thread_sends_it() {
    let mut model = model();
    send(&mut model, Msg::Scroll(3));
    send(&mut model, Msg::Scroll(-1));
    assert_eq!(model.glance().scroll.lines, 2);
}

#[test]
fn a_jump_to_an_end_restarts_the_lines_after_it() {
    let mut model = model();
    send(&mut model, Msg::Pointer(Focus::Log));
    send(&mut model, named(Key::Up));
    send(&mut model, named(Key::Home));
    assert_eq!(model.glance().scroll.jump, Jump::Top);
    assert_eq!(model.glance().scroll.lines, 0);
    send(&mut model, named(Key::Down));
    send(&mut model, named(Key::End));
    let scroll = model.glance().scroll;
    assert_eq!((scroll.jumps, scroll.jump, scroll.lines), (2, Jump::End, 0));
}

#[test]
fn the_log_has_focus_from_the_start() {
    let mut model = model();
    send(&mut model, named(Key::PageUp));
    assert_eq!(model.glance().scroll.lines, 4);
}

#[test]
fn a_new_device_gets_a_file_and_an_existing_one_is_kept() {
    let dir = crate::script::tests::TempDir::new("session-capture");
    let names = [
        "Arturia KeyStep 32:Arturia KeyStep 32 MIDI 1 20:0".to_string(),
        "Midi Through:Midi Through Port-0 14:0".to_string(),
    ];
    assert_eq!(capture(&dir, &names), ["device/arturia-keystep-32.lua"]);
    let file = dir.join("device").join("arturia-keystep-32.lua");
    std::fs::write(&file, "-- mine").unwrap();
    assert!(capture(&dir, &names).is_empty());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "-- mine");
}

fn released(ch: char) -> Msg {
    Msg::Key(
        Stroke {
            key: Key::Char(ch),
            kind: Kind::Release,
            ctrl: false,
        },
        read(),
    )
}

fn on(instrument: usize) -> Cmd {
    Cmd::Play(
        Event::NoteOn {
            instrument,
            note: 60,
            velocity: 100,
        },
        Origin::Key { read: read() },
    )
}

#[test]
fn the_scroll_keys_move_the_pickers_cursor_only_while_it_has_focus() {
    let mut model = model();
    send(&mut model, Msg::Pointer(Focus::None));
    send(&mut model, named(Key::Down));
    assert_eq!(model.glance().picker.cursor, 0);
    send(&mut model, Msg::Pointer(Focus::Picker));
    for (key, cursor) in [
        (Key::Down, 1),
        (Key::Down, 2),
        (Key::Down, 2),
        (Key::Up, 1),
        (Key::Home, 0),
        (Key::Up, 0),
        (Key::End, 2),
        (Key::PageUp, 0),
        (Key::PageDown, 2),
    ] {
        assert!(send(&mut model, named(key)).is_empty());
        assert_eq!(model.glance().picker.cursor, cursor, "{key:?}");
    }
    assert_eq!(model.glance().picker.picked, 0);
    assert_eq!(model.glance().scroll, Scroll::default());
}

#[test]
fn the_pick_key_plays_the_cursors_instrument_from_then_on() {
    let mut model = model();
    send(&mut model, Msg::Pointer(Focus::Picker));
    assert_eq!(send(&mut model, key('a', false)), [on(0)]);
    send(&mut model, released('a'));
    send(&mut model, named(Key::Down));
    let read = Origin::Key { read: read() };
    assert_eq!(
        send(&mut model, named(Key::Enter)),
        [
            Cmd::Pick(1),
            Cmd::Play(Event::AllNotesOff { instrument: 0 }, read),
        ]
    );
    assert_eq!(model.glance().picker.picked, 1);
    assert!(send(&mut model, named(Key::Enter)).is_empty());
    send(&mut model, Msg::Pointer(Focus::None));
    assert_eq!(send(&mut model, key('s', false)), []);
    assert_eq!(send(&mut model, key('a', false)), [on(1)]);
}

#[test]
fn the_pick_key_does_nothing_away_from_the_picker() {
    let mut model = model();
    model.picker.cursor = 2;
    assert!(send(&mut model, named(Key::Enter)).is_empty());
    assert_eq!(model.glance().picker.picked, 0);
}

#[test]
fn a_click_picks_its_entry_and_one_past_the_end_is_ignored() {
    let mut model = model();
    assert!(send(&mut model, Msg::Pick(3)).is_empty());
    assert_eq!(
        send(&mut model, Msg::Pick(2)),
        [
            Cmd::Pick(2),
            Cmd::Play(Event::AllNotesOff { instrument: 0 }, Origin::Release),
        ]
    );
    let picker = model.glance().picker;
    assert_eq!((picker.cursor, picker.picked), (2, 2));
}

#[test]
fn the_wheel_moves_the_pickers_cursor_while_it_has_focus() {
    let mut model = model();
    send(&mut model, Msg::Pointer(Focus::Picker));
    send(&mut model, Msg::Scroll(-2));
    send(&mut model, Msg::Scroll(1));
    assert_eq!(model.glance().picker.cursor, 1);
    assert_eq!(model.glance().scroll, Scroll::default());
}

#[test]
fn a_pick_reaches_midi_without_allocating() {
    let mut input = Input::detached(model());
    let info = allocation_counter::measure(|| {
        let _ = input.update(Msg::Pick(2));
    });
    assert_eq!(info.count_total, 0);
    assert_eq!(input.picked(), 2);
}

#[test]
fn the_picker_starts_on_the_keyboards_instrument_else_midis() {
    let scene = |source: &str| crate::script::load_source(source, "song.lua", 48000).unwrap();
    let keys = scene(
        r#"
local first = synth.instrument({ name = "first" })
local lead = synth.instrument({ name = "lead" })
local keys = synth.input.keyboard()
keys:connect(lead)
return synth.scene({ input = { keys }, play = { synth.sequence({ steps = { first:note(60) } }) } })
"#,
    );
    assert_eq!(preselected(&keys), 1);
    let midi = scene(
        r#"
local first = synth.instrument({ name = "first" })
local pads = synth.instrument({ name = "pads" })
local midi = synth.input.midi()
midi:connect(pads)
return synth.scene({ input = { midi }, play = { synth.sequence({ steps = { first:note(60) } }) } })
"#,
    );
    assert_eq!(preselected(&midi), 1);
    assert_eq!(preselected(&scene("return synth.scene({})")), 0);
}
