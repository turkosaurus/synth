use super::*;

/// Channel N plays instrument N, over `instruments` instruments.
fn channels(instruments: usize) -> Channels {
    Channels::new(std::array::from_fn(Some), instruments)
}

#[test]
fn a_note_on_plays_at_the_controllers_velocity() {
    assert_eq!(
        channels(1).event(&[0x90, 60, 37]),
        Some(Event::NoteOn {
            instrument: 0,
            note: 60,
            velocity: 37,
        })
    );
}

#[test]
fn a_note_off_ends_the_note() {
    assert_eq!(
        channels(1).event(&[0x80, 60, 64]),
        Some(Event::NoteOff {
            instrument: 0,
            note: 60,
        })
    );
}

#[test]
fn a_note_on_at_velocity_zero_is_a_note_off() {
    assert_eq!(
        channels(1).event(&[0x90, 60, 0]),
        Some(Event::NoteOff {
            instrument: 0,
            note: 60,
        })
    );
}

#[test]
fn channel_n_plays_instrument_n() {
    assert_eq!(
        channels(3).event(&[0x92, 60, 100]),
        Some(Event::NoteOn {
            instrument: 2,
            note: 60,
            velocity: 100,
        })
    );
}

#[test]
fn a_channel_past_the_instrument_count_is_ignored() {
    assert_eq!(channels(3).event(&[0x93, 60, 100]), None);
    assert_eq!(channels(3).event(&[0x83, 60, 0]), None);
}

#[test]
fn a_channel_left_out_of_the_map_is_ignored() {
    let mut map = [None; CHANNELS];
    map[9] = Some(0);
    let channels = Channels::new(map, 1);
    assert_eq!(channels.event(&[0x90, 60, 100]), None);
    assert_eq!(
        channels.event(&[0x99, 36, 100]),
        Some(Event::NoteOn {
            instrument: 0,
            note: 36,
            velocity: 100,
        })
    );
}

#[test]
fn other_messages_play_nothing() {
    let channels = channels(16);
    for message in [
        &[0xFE][..],         // active sensing
        &[0xF8],             // clock
        &[0xB0, 123, 0],     // all notes off, not yet handled
        &[0xE0, 0, 64],      // pitch bend
        &[0xC0, 5],          // program change
        &[0x90, 60],         // cut short
        &[0x90, 0x80, 100],  // a status byte where a note should be
        &[0x90, 60, 100, 0], // too long
    ] {
        assert_eq!(channels.event(message), None, "{message:02X?}");
    }
}

#[test]
fn auto_skips_pass_through_ports() {
    let names = [
        "Midi Through:Midi Through Port-0 14:0",
        "Launchkey Mini:Launchkey Mini MIDI 1 20:0",
    ];
    assert_eq!(pick(&names, &Port::Auto), Some(1));
}

#[test]
fn auto_finds_nothing_with_only_pass_through_ports() {
    let names = ["Midi Through:Midi Through Port-0 14:0"];
    assert_eq!(pick(&names, &Port::Auto), None);
    assert_eq!(pick::<&str>(&[], &Port::Auto), None);
}

#[test]
fn a_name_picks_the_first_port_holding_it() {
    let names = [
        "Midi Through:Midi Through Port-0 14:0",
        "Launchkey Mini:Launchkey Mini MIDI 1 20:0",
        "Launchkey Mini:Launchkey Mini MIDI 2 20:1",
        "USB MIDI:USB MIDI 24:0",
    ];
    let named = |name: &str| Port::Named(name.to_string());
    assert_eq!(pick(&names, &named("USB MIDI")), Some(3));
    assert_eq!(pick(&names, &named("Launchkey")), Some(1));
    assert_eq!(pick(&names, &named("MIDI 2")), Some(2));
    assert_eq!(pick(&names, &named("Midi Through")), Some(0));
    assert_eq!(pick(&names, &named("Keystep")), None);
}
