//! MIDI messages to note events. A port is opened through `midir`, whose
//! callback runs on its own thread and hands each event straight to the
//! session's sink, so MIDI never waits on the keyboard or the view.

use std::fmt;
use std::time::Instant;

use crate::spec::{Event, Midi, Port, CHANNELS};

/// Ports that echo what other clients send rather than a controller.
const PASS_THROUGH: [&str; 1] = ["Midi Through"];

const NOTE_OFF: u8 = 0x80;
const NOTE_ON: u8 = 0x90;

/// The instrument each channel plays, with every channel naming one the
/// patch lacks taken out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Channels([Option<usize>; CHANNELS]);

impl Channels {
    pub(crate) fn new(map: [Option<usize>; CHANNELS], instruments: usize) -> Self {
        Self(map.map(|instrument| instrument.filter(|&i| i < instruments)))
    }

    /// The event `message` plays, if it is a note on or off on a channel
    /// that plays an instrument.
    pub(crate) fn event(&self, message: &[u8]) -> Option<Event> {
        let &[status, note, velocity] = message else {
            return None;
        };
        // a data byte with its top bit set is a status byte: malformed
        if note > 0x7F || velocity > 0x7F {
            return None;
        }
        let instrument = self.0[usize::from(status & 0x0F)]?;
        match (status & 0xF0, velocity) {
            (NOTE_OFF, _) | (NOTE_ON, 0) => Some(Event::NoteOff { instrument, note }),
            (NOTE_ON, velocity) => Some(Event::NoteOn {
                instrument,
                note,
                velocity,
            }),
            _ => None,
        }
    }
}

/// Which of `names` `port` opens, by index.
pub(crate) fn pick<S: AsRef<str>>(names: &[S], port: &Port) -> Option<usize> {
    names.iter().map(AsRef::as_ref).position(|name| match port {
        Port::Auto => !PASS_THROUGH.iter().any(|system| name.contains(system)),
        Port::Named(part) => name.contains(part.as_str()),
    })
}

/// What became of opening MIDI, for the view.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Status {
    /// playing from the port of this name
    Open(String),
    /// no port matched, so only the keyboard plays
    NoPort,
    /// the MIDI system could not be read or the port opened
    Failed(String),
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(name) => write!(f, "midi {name}"),
            Self::NoPort => f.write_str("midi: no port"),
            Self::Failed(why) => write!(f, "midi: {why}"),
        }
    }
}

/// An open port; closed on drop.
pub(crate) struct Connection {
    _port: midir::MidiInputConnection<()>,
}

/// Open the port `midi` names, handing `sink` each event it plays and when
/// its message arrived. `instruments` is how many the patch has.
pub(crate) fn open<F>(midi: &Midi, instruments: usize, mut sink: F) -> (Status, Option<Connection>)
where
    F: FnMut(Event, Instant) + Send + 'static,
{
    let mut input = match midir::MidiInput::new("synth") {
        Ok(input) => input,
        Err(e) => return (Status::Failed(e.to_string()), None),
    };
    // some gear sends it every 300 ms; it plays nothing
    input.ignore(midir::Ignore::ActiveSense);
    let ports = input.ports();
    let names: Vec<String> = ports
        .iter()
        .map(|port| input.port_name(port).unwrap_or_default())
        .collect();
    let Some(at) = pick(&names, &midi.port) else {
        return (Status::NoPort, None);
    };
    let channels = Channels::new(midi.channels, instruments);
    let callback = move |_: u64, message: &[u8], _: &mut ()| {
        let read = Instant::now();
        if let Some(event) = channels.event(message) {
            sink(event, read);
        }
    };
    match input.connect(&ports[at], "synth input", callback, ()) {
        Ok(connection) => (
            Status::Open(names[at].clone()),
            Some(Connection { _port: connection }),
        ),
        Err(e) => (Status::Failed(e.to_string()), None),
    }
}

#[cfg(test)]
mod tests;
