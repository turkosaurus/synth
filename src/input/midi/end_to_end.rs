//! A scene's MIDI input played through a virtual port the test makes:
//! the one check that midir and the machine's MIDI deliver. Ignored by
//! `cargo test`, since not every system can make a port; `mise run
//! test:midi` runs it where it can. The input logic is tested on a fake
//! in `tests.rs`.
#![cfg(unix)]

use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::*;

const WAIT: Duration = Duration::from_secs(2);

#[test]
#[ignore = "makes a virtual MIDI port; mise run test:midi"]
fn a_virtual_port_plays_note_on_and_off() {
    use midir::os::unix::VirtualOutput;
    let name = format!("synth-test {}", std::process::id());
    let output = midir::MidiOutput::new(&name).expect("MIDI output");
    let mut out = output.create_virtual(&name).expect("a virtual MIDI port");
    let start = Instant::now();
    let port = loop {
        if let Some(port) = names().unwrap().into_iter().find(|n| n.contains(&name)) {
            break port;
        }
        assert!(start.elapsed() < WAIT, "{name} never listed");
        std::thread::sleep(Duration::from_millis(10));
    };
    let inputs = [MidiInput {
        device: crate::spec::Device::Named(port.clone()),
        channel: None,
        instruments: vec![0],
    }];
    let plan = Plan::new(names(), &inputs);
    let (tx, events) = mpsc::channel();
    let _connections: Vec<Connection> = plan
        .ports
        .into_iter()
        .map(|port| {
            let tx = tx.clone();
            let pick = Arc::new(AtomicUsize::new(0));
            open(port, pick, move |event, _| tx.send(event).unwrap()).unwrap()
        })
        .collect();

    out.send(&[0x90, 60, 37]).unwrap();
    out.send(&[0x80, 60, 64]).unwrap();
    let next = || events.recv_timeout(WAIT).expect("an event");
    assert_eq!(
        next(),
        Event::NoteOn {
            instrument: 0,
            note: 60,
            velocity: 37
        }
    );
    assert_eq!(
        next(),
        Event::NoteOff {
            instrument: 0,
            note: 60
        }
    );
}
