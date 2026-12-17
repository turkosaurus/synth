use super::*;

fn input(device: Device, channel: Option<u8>, instruments: &[usize]) -> MidiInput {
    MidiInput {
        device,
        channel,
        instruments: instruments.to_vec(),
    }
}

fn named(name: &str) -> Device {
    Device::Named(name.to_string())
}

/// The events `message` makes over `routes`.
fn events(routes: &Routes, message: &[u8]) -> Vec<Event> {
    let mut out = Vec::new();
    routes.events(message, 0, |event| out.push(event));
    out
}

/// One input on every channel.
fn every_channel() -> Routes {
    Routes(vec![Route { channel: None }])
}

#[test]
fn a_note_on_plays_at_the_controllers_velocity() {
    assert_eq!(
        events(&every_channel(), &[0x90, 60, 37]),
        vec![Event::NoteOn {
            instrument: 0,
            note: 60,
            velocity: 37,
        }]
    );
}

#[test]
fn a_note_off_ends_the_note() {
    let off = Event::NoteOff {
        instrument: 0,
        note: 60,
    };
    assert_eq!(events(&every_channel(), &[0x80, 60, 64]), vec![off]);
    // velocity 0 is MIDI's note-off spelled as a note-on
    assert_eq!(events(&every_channel(), &[0x90, 60, 0]), vec![off]);
}

#[test]
fn a_channel_takes_only_its_own_notes() {
    let routes = Routes(vec![
        Route { channel: Some(10) },
        Route { channel: Some(1) },
    ]);
    let on = Event::NoteOn {
        instrument: 0,
        note: 36,
        velocity: 100,
    };
    assert_eq!(events(&routes, &[0x99, 36, 100]), vec![on]);
    assert_eq!(events(&routes, &[0x90, 36, 100]), vec![on]);
    assert_eq!(events(&routes, &[0x92, 36, 100]), vec![]);
}

#[test]
fn inputs_sharing_a_channel_play_the_picked_instrument_once() {
    let routes = Routes(vec![Route { channel: None }, Route { channel: Some(16) }]);
    let mut out = Vec::new();
    routes.events(&[0x8F, 60, 0], 2, |event| out.push(event));
    assert_eq!(
        out,
        vec![Event::NoteOff {
            instrument: 2,
            note: 60
        }]
    );
}

#[test]
fn reading_the_pick_and_playing_allocates_nothing() {
    let routes = every_channel();
    let pick = Arc::new(AtomicUsize::new(3));
    let mut played = None;
    let info = allocation_counter::measure(|| {
        let instrument = pick.load(Ordering::Relaxed);
        routes.events(&[0x90, 60, 100], instrument, |event| played = Some(event));
    });
    assert_eq!(info.count_total, 0);
    assert_eq!(
        played,
        Some(Event::NoteOn {
            instrument: 3,
            note: 60,
            velocity: 100
        })
    );
}

#[test]
fn other_messages_play_nothing() {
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
        assert_eq!(events(&every_channel(), message), vec![], "{message:02X?}");
    }
}

#[test]
fn auto_skips_pass_through_ports() {
    let names = [
        "Midi Through:Midi Through Port-0 14:0",
        "Launchkey Mini:Launchkey Mini MIDI 1 20:0",
    ];
    assert_eq!(pick(&names, &Device::Auto), [1]);
    assert!(pick(&names[..1], &Device::Auto).is_empty());
    assert!(pick::<&str>(&[], &Device::Auto).is_empty());
}

#[test]
fn a_name_picks_every_port_holding_it() {
    let names = [
        "Midi Through:Midi Through Port-0 14:0",
        "Launchkey Mini:Launchkey Mini MIDI 1 20:0",
        "Launchkey Mini:Launchkey Mini MIDI 2 20:1",
        "Arturia KeyStep 32:Arturia KeyStep 32 MIDI 1 24:0",
    ];
    assert_eq!(pick(&names, &named("Arturia KeyStep 32")), [3]);
    assert_eq!(pick(&names, &named("Launchkey Mini")), [1, 2]);
    assert_eq!(pick(&names, &named("MIDI 2")), [2]);
    assert!(pick(&names, &named("Keystep")).is_empty());
    assert_eq!(pick(&names, &Device::Auto), [1, 2, 3]);
}

/// Ports as CoreMIDI lists them: no client prefix or ids.
const MACOS: [&str; 5] = [
    "IAC Driver Bus 1",
    "Network Session 1",
    "MIDI IN",
    "KeyStep 32",
    "minilogue SOUND",
];

#[test]
fn auto_opens_every_port_but_pass_throughs_on_macos() {
    assert_eq!(pick(&MACOS, &Device::Auto), [2, 3, 4]);
    assert!(pick(&MACOS[..2], &Device::Auto).is_empty());
    assert_eq!(pick(&MACOS, &named("KeyStep")), [3]);
    assert_eq!(pick(&MACOS, &named("IAC")), [0]);
}

#[test]
fn auto_names_how_many_ports_it_listens_on() {
    let names = Ok(MACOS.iter().map(ToString::to_string).collect());
    let plan = Plan::new(names, &[input(Device::Auto, None, &[0])]);
    assert_eq!(plan.ports.len(), 3);
    assert_eq!(
        plan.statuses(&[Ok(()), Err("busy".to_string()), Ok(())]),
        vec![Status::Ports(2)]
    );
    assert_eq!(Status::Ports(2).to_string(), "midi 2 ports");
    assert_eq!(
        plan.statuses(&[Err("busy".to_string()), Ok(()), Err("busy".to_string())]),
        vec![Status::Open("KeyStep 32".to_string())]
    );
}

fn names() -> Result<Vec<String>, String> {
    Ok(vec![
        "Midi Through:Midi Through Port-0 14:0".to_string(),
        "KeyStep:KeyStep MIDI 1 20:0".to_string(),
    ])
}

#[test]
fn inputs_on_one_device_share_one_port() {
    let plan = Plan::new(
        names(),
        &[
            input(Device::Auto, Some(2), &[0]),
            input(named("KeyStep"), Some(10), &[1]),
        ],
    );
    assert_eq!(
        plan.ports,
        vec![Port {
            name: "KeyStep:KeyStep MIDI 1 20:0".to_string(),
            routes: Routes(vec![
                Route { channel: Some(2) },
                Route { channel: Some(10) },
            ]),
        }]
    );
    assert_eq!(
        plan.statuses(&[Ok(())]),
        vec![Status::Open("KeyStep".to_string())]
    );
}

#[test]
fn auto_finding_no_controller_says_nothing() {
    let only_through = Ok(vec!["Midi Through:Midi Through Port-0 14:0".to_string()]);
    let plan = Plan::new(only_through, &[input(Device::Auto, None, &[0])]);
    assert_eq!(plan.ports, vec![]);
    assert_eq!(plan.statuses(&[]), vec![]);
}

#[test]
fn a_device_not_found_opens_nothing_and_says_so() {
    let plan = Plan::new(
        names(),
        &[
            input(named("Launchkey"), None, &[0]),
            input(named("KeyStep"), None, &[0]),
        ],
    );
    assert_eq!(plan.ports.len(), 1);
    let statuses = plan.statuses(&[Err("busy".to_string())]);
    assert_eq!(
        statuses.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["midi: Launchkey not found", "midi: busy"]
    );
}

#[test]
fn no_midi_system_opens_nothing() {
    let plan = Plan::new(
        Err("no ALSA".to_string()),
        &[input(Device::Auto, None, &[0])],
    );
    assert_eq!(plan.ports, vec![]);
    assert_eq!(
        plan.statuses(&[]),
        vec![Status::Failed("no ALSA".to_string())]
    );
}

#[test]
fn a_device_is_named_without_alsas_port_and_ids() {
    let device = |name| super::device(name);
    assert_eq!(
        device("Arturia KeyStep 32:Arturia KeyStep 32 MIDI 1 20:0").as_deref(),
        Some("Arturia KeyStep 32")
    );
    // CoreMIDI and WinMM names carry no ids, so are kept whole
    assert_eq!(device("KeyStep 32").as_deref(), Some("KeyStep 32"));
    assert_eq!(device("Midi Through:Midi Through Port-0 14:0"), None);
}

/// A Korg minilogue: its notes arrive on the second port only.
fn minilogue() -> Result<Vec<String>, String> {
    Ok(vec![
        "Midi Through:Midi Through Port-0 14:0".to_string(),
        "minilogue:minilogue _ MIDI OUT 20:0".to_string(),
        "minilogue:minilogue _ SOUND 20:1".to_string(),
    ])
}

#[test]
fn a_device_opens_every_port_it_has() {
    for (device, status) in [
        (Device::Auto, Status::Ports(2)),
        (named("minilogue"), Status::Open("minilogue".to_string())),
    ] {
        let plan = Plan::new(minilogue(), &[input(device.clone(), None, &[0])]);
        let ports: Vec<&str> = plan.ports.iter().map(|port| port.name.as_str()).collect();
        assert_eq!(
            ports,
            [
                "minilogue:minilogue _ MIDI OUT 20:0",
                "minilogue:minilogue _ SOUND 20:1"
            ],
            "{device:?}"
        );
        assert_eq!(
            events(&plan.ports[1].routes, &[0x90, 60, 100]),
            vec![Event::NoteOn {
                instrument: 0,
                note: 60,
                velocity: 100,
            }]
        );
        assert_eq!(plan.statuses(&[Ok(()), Ok(())]), vec![status]);
    }
}

/// A MIDI system listing `names`, whose test sends each port's messages
/// by hand.
#[derive(Clone, Default)]
struct Fake {
    names: Vec<String>,
    listeners: std::sync::Arc<std::sync::Mutex<Vec<(String, Listener)>>>,
}

impl Fake {
    fn listing(names: &[&str]) -> Self {
        Self {
            names: names.iter().map(|name| name.to_string()).collect(),
            ..Self::default()
        }
    }

    /// `message` from the port `name`, to whoever listens on it.
    fn send(&self, name: &str, message: &[u8]) {
        for (port, listen) in self.listeners.lock().unwrap().iter_mut() {
            if port == name {
                listen(message);
            }
        }
    }
}

impl System for Fake {
    fn names(&self) -> Result<Vec<String>, String> {
        Ok(self.names.clone())
    }

    fn connect(&self, name: &str, message: Listener) -> Result<Connection, String> {
        self.listeners
            .lock()
            .unwrap()
            .push((name.to_string(), message));
        Ok(Connection {
            _port: Box::new(()),
        })
    }
}

/// The MIDI inputs of `tests/lua/midi/{name}.lua`, with `{port}` as `port`.
fn scene_midi(name: &str, port: &str) -> Vec<MidiInput> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/lua/midi")
        .join(format!("{name}.lua"));
    let source = std::fs::read_to_string(&path)
        .unwrap()
        .replace("{port}", port);
    crate::script::load_source(&source, name, 48000)
        .unwrap()
        .midi
}

/// Every port `plan` picked, open on `fake`, and the events they play.
fn played(fake: &Fake, plan: Plan) -> (Vec<Connection>, std::sync::mpsc::Receiver<Event>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let connections = plan
        .ports
        .into_iter()
        .map(|port| {
            let tx = tx.clone();
            open_on(
                fake,
                port,
                Arc::new(AtomicUsize::new(0)),
                move |event, _| tx.send(event).unwrap(),
            )
            .unwrap()
        })
        .collect();
    (connections, rx)
}

fn note_on(note: u8, velocity: u8) -> Event {
    Event::NoteOn {
        instrument: 0,
        note,
        velocity,
    }
}

const PADS: &str = "pads:pads MIDI 1 24:0";
const THROUGH: &str = "Midi Through:Midi Through Port-0 14:0";

#[test]
fn a_named_device_plays_note_on_and_off() {
    let fake = Fake::listing(&[PADS]);
    let plan = Plan::new(fake.names(), &scene_midi("named", PADS));
    assert_eq!(plan.statuses(&[Ok(())]), [Status::Open("pads".to_string())]);
    let (_connections, events) = played(&fake, plan);
    for message in [
        [0x90, 60, 37],
        [0x80, 60, 64],
        [0x90, 62, 101],
        [0x90, 62, 0],
    ] {
        fake.send(PADS, &message);
    }
    let off = |note| Event::NoteOff {
        instrument: 0,
        note,
    };
    let got: Vec<Event> = events.try_iter().collect();
    assert_eq!(got, [note_on(60, 37), off(60), note_on(62, 101), off(62)]);
}

#[test]
fn a_named_device_plays_from_every_port_holding_its_name() {
    let (first, second) = ("keys:keys 1 20:0", "keys:keys 2 20:1");
    let fake = Fake::listing(&[first, second]);
    let plan = Plan::new(fake.names(), &scene_midi("named", "keys"));
    assert_eq!(plan.ports.len(), 2, "{:?}", plan.ports);
    assert_eq!(plan.statuses(&[Ok(()), Ok(())]).len(), 1);
    let (_connections, events) = played(&fake, plan);
    fake.send(second, &[0x90, 60, 80]);
    assert_eq!(events.try_iter().collect::<Vec<_>>(), [note_on(60, 80)]);
}

#[test]
fn a_channel_filtered_input_takes_only_its_channel() {
    let fake = Fake::listing(&[PADS]);
    let (_connections, events) =
        played(&fake, Plan::new(fake.names(), &scene_midi("channel", PADS)));
    fake.send(PADS, &[0x90, 60, 100]);
    fake.send(PADS, &[0x91, 62, 100]);
    assert_eq!(events.try_iter().collect::<Vec<_>>(), [note_on(62, 100)]);
}

#[test]
fn auto_skips_a_pass_through() {
    let fake = Fake::listing(&[THROUGH, PADS]);
    let plan = Plan::new(fake.names(), &scene_midi("auto", ""));
    assert_eq!(plan.statuses(&[Ok(())]), [Status::Open("pads".to_string())]);
    let (_connections, events) = played(&fake, plan);
    fake.send(PADS, &[0x90, 64, 90]);
    assert_eq!(events.try_iter().collect::<Vec<_>>(), [note_on(64, 90)]);
}

#[test]
fn auto_plays_from_every_port() {
    let (first, second) = ("keys:keys 20:0", "pads:pads 24:0");
    let fake = Fake::listing(&[first, second]);
    let plan = Plan::new(fake.names(), &scene_midi("auto", ""));
    assert_eq!(plan.statuses(&[Ok(()), Ok(())]), [Status::Ports(2)]);
    let (_connections, events) = played(&fake, plan);
    fake.send(second, &[0x90, 64, 90]);
    fake.send(first, &[0x90, 60, 80]);
    assert_eq!(
        events.try_iter().collect::<Vec<_>>(),
        [note_on(64, 90), note_on(60, 80)]
    );
}
