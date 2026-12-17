//! `input.midi`: MIDI messages to note events. Each port of the devices
//! the scene's inputs name is opened once through `midir`, whose callback
//! runs on its own thread and hands each event straight to that port's
//! sink, so MIDI never waits on the keyboard or the view.

use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::spec::{Device, Event, MidiInput};

/// Ports that echo what other clients send rather than a controller:
/// ALSA's, then CoreMIDI's. Windows has none built in.
const PASS_THROUGH: [&str; 3] = ["Midi Through", "IAC Driver", "Network Session"];

const NOTE_OFF: u8 = 0x80;
const NOTE_ON: u8 = 0x90;

/// One input's filter.
#[derive(Clone, Debug, PartialEq)]
struct Route {
    /// 1 to 16; `None` takes every channel
    channel: Option<u8>,
}

/// Every input on one device.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Routes(Vec<Route>);

impl Routes {
    /// Hands `play` the event `message` makes on `instrument` when it is on
    /// any input's channel. Anything but a note on or off makes none.
    pub(crate) fn events(&self, message: &[u8], instrument: usize, mut play: impl FnMut(Event)) {
        let &[status, note, velocity] = message else {
            return;
        };
        // a data byte with its top bit set is a status byte: malformed
        if note > 0x7F || velocity > 0x7F {
            return;
        }
        let channel = (status & 0x0F) + 1;
        let on = match (status & 0xF0, velocity) {
            (NOTE_OFF, _) | (NOTE_ON, 0) => false,
            (NOTE_ON, _) => true,
            _ => return,
        };
        let heard = self
            .0
            .iter()
            .any(|route| route.channel.is_none_or(|wanted| wanted == channel));
        if !heard {
            return;
        }
        play(match on {
            true => Event::NoteOn {
                instrument,
                note,
                velocity,
            },
            false => Event::NoteOff { instrument, note },
        });
    }
}

/// Which of `names` `device` opens, by index. `auto` opens every port but
/// pass-throughs, since port names group by device only on ALSA and a
/// device may send notes on any of its ports.
pub(crate) fn pick<S: AsRef<str>>(names: &[S], device: &Device) -> Vec<usize> {
    let wanted = |name: &str| match device {
        Device::Auto => !pass_through(name),
        Device::Named(part) => name.contains(part.as_str()),
    };
    (0..names.len())
        .filter(|&at| wanted(names[at].as_ref()))
        .collect()
}

/// What became of one device the scene names, for the view.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Status {
    /// playing from the device of this name
    Open(String),
    /// `auto` playing from this many ports
    Ports(usize),
    /// no port matched the device of this label
    NotFound(String),
    /// the MIDI system could not be read or the port opened
    Failed(String),
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(name) => write!(f, "midi {name}"),
            Self::Ports(count) => write!(f, "midi {count} ports"),
            Self::NotFound(device) => write!(f, "midi: {device} not found"),
            Self::Failed(why) => write!(f, "midi: {why}"),
        }
    }
}

/// One port to open, with every input whose device picked it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Port {
    pub(crate) name: String,
    pub(crate) routes: Routes,
}

impl Port {
    /// The input this port is, as note events name it.
    pub(crate) fn source(&self) -> super::Source {
        let name = device(&self.name).unwrap_or_else(|| self.name.clone());
        super::Source::Midi(name)
    }
}

/// The ports a scene's inputs open, one per port however many inputs
/// pick it, and each device's ports.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
    pub(crate) ports: Vec<Port>,
    /// each distinct device, with its indexes in `ports`, or why it has none
    devices: Vec<(Device, Result<Vec<usize>, Status>)>,
}

impl Plan {
    /// Inputs matched against the port `names` the MIDI system listed, or
    /// the reason it could not list them.
    pub(crate) fn new(names: Result<Vec<String>, String>, inputs: &[MidiInput]) -> Self {
        let mut plan = Self {
            ports: Vec::new(),
            devices: Vec::new(),
        };
        for input in inputs {
            let ports = match plan
                .devices
                .iter()
                .find(|(device, _)| *device == input.device)
            {
                Some((_, ports)) => ports.clone(),
                None => {
                    let ports = plan.ports(&names, &input.device);
                    plan.devices.push((input.device.clone(), ports.clone()));
                    ports
                }
            };
            for port in ports.unwrap_or_default() {
                plan.ports[port].routes.0.push(Route {
                    channel: input.channel,
                });
            }
        }
        plan
    }

    fn ports(
        &mut self,
        names: &Result<Vec<String>, String>,
        device: &Device,
    ) -> Result<Vec<usize>, Status> {
        let names = names.as_ref().map_err(|why| Status::Failed(why.clone()))?;
        let picked = pick(names, device);
        if picked.is_empty() {
            return Err(Status::NotFound(device.label().to_string()));
        }
        Ok(picked.into_iter().map(|at| self.port(&names[at])).collect())
    }

    /// The index of the port `name` in `ports`, added if new.
    fn port(&mut self, name: &str) -> usize {
        if let Some(port) = self.ports.iter().position(|port| port.name == name) {
            return port;
        }
        self.ports.push(Port {
            name: name.to_string(),
            routes: Routes::default(),
        });
        self.ports.len() - 1
    }

    /// One status per distinct device, given what opening each of `ports`
    /// came to. A device plays if any of its ports opened. `auto` finding
    /// no controller says nothing.
    pub(crate) fn statuses(&self, opened: &[Result<(), String>]) -> Vec<Status> {
        let mut statuses: Vec<Status> = Vec::new();
        for (device, ports) in &self.devices {
            let status = match ports {
                Ok(ports) => {
                    let open: Vec<usize> = ports
                        .iter()
                        .copied()
                        .filter(|&port| opened[port].is_ok())
                        .collect();
                    match open.as_slice() {
                        [] => Status::Failed(opened[ports[0]].clone().err().unwrap_or_default()),
                        [_, _, ..] if *device == Device::Auto => Status::Ports(open.len()),
                        [port, ..] => {
                            let name = &self.ports[*port].name;
                            Status::Open(self::device(name).unwrap_or_else(|| name.clone()))
                        }
                    }
                }
                Err(Status::NotFound(_)) if *device == Device::Auto => continue,
                Err(status) => status.clone(),
            };
            // two devices on one port show it once
            if !statuses.contains(&status) {
                statuses.push(status);
            }
        }
        statuses
    }
}

/// What hears each message a port delivers.
pub(crate) type Listener = Box<dyn FnMut(&[u8]) + Send>;

/// The MIDI system: the ports it lists, and a connection to one.
pub(crate) trait System {
    /// Every port, by name.
    fn names(&self) -> Result<Vec<String>, String>;
    /// Listen on the port `name`; `message` hears each message as it
    /// arrives.
    fn connect(&self, name: &str, message: Listener) -> Result<Connection, String>;
}

/// The machine's MIDI, through midir.
pub(crate) struct Midir;

impl System for Midir {
    fn names(&self) -> Result<Vec<String>, String> {
        let input = midir::MidiInput::new("synth").map_err(|e| e.to_string())?;
        Ok(input
            .ports()
            .iter()
            .map(|port| input.port_name(port).unwrap_or_default())
            .collect())
    }

    fn connect(&self, name: &str, mut message: Listener) -> Result<Connection, String> {
        // a connection takes its MidiInput, so each port gets its own
        let mut input = midir::MidiInput::new("synth").map_err(|e| e.to_string())?;
        // some gear sends it every 300 ms; it plays nothing
        input.ignore(midir::Ignore::ActiveSense);
        let found = input
            .ports()
            .into_iter()
            .find(|found| input.port_name(found).is_ok_and(|listed| listed == name))
            .ok_or_else(|| format!("{name} is gone"))?;
        let callback = move |_: u64, bytes: &[u8], _: &mut ()| message(bytes);
        input
            .connect(&found, "synth input", callback, ())
            .map(|port| Connection {
                _port: Box::new(port),
            })
            .map_err(|e| e.to_string())
    }
}

/// Every port the machine's MIDI lists, by name.
pub(crate) fn names() -> Result<Vec<String>, String> {
    Midir.names()
}

/// The device each of the port `names` belongs to, once each, in port
/// order: system pass-throughs are left out.
pub(crate) fn devices(names: &[String]) -> Vec<String> {
    let mut devices: Vec<String> = Vec::new();
    for name in names.iter().filter_map(|port| device(port)) {
        if !devices.contains(&name) {
            devices.push(name);
        }
    }
    devices
}

/// The device a port of `name` belongs to, or `None` for a pass-through.
/// ALSA names a port `client:port client_id:port_id`; the ids change on
/// every reconnect, so only the client is kept.
fn device(name: &str) -> Option<String> {
    if pass_through(name) {
        return None;
    }
    let alsa = name.rsplit_once(' ').and_then(|(rest, ids)| {
        let (client, port) = ids.split_once(':')?;
        let numeric = |id: &str| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit());
        (numeric(client) && numeric(port)).then_some(rest)
    });
    let name = match alsa {
        Some(rest) => rest.split_once(':').map_or(rest, |(client, _)| client),
        None => name,
    };
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Whether the port `name` is a system pass-through.
pub(crate) fn pass_through(name: &str) -> bool {
    PASS_THROUGH.iter().any(|system| name.contains(system))
}

/// An open port; closed on drop.
pub(crate) struct Connection {
    _port: Box<dyn std::any::Any + Send>,
}

/// Open `port` on the machine's MIDI, handing `sink` each event its
/// routes make on the instrument `pick` holds, and when its message
/// arrived.
pub(crate) fn open<F>(port: Port, pick: Arc<AtomicUsize>, sink: F) -> Result<Connection, String>
where
    F: FnMut(Event, Instant) + Send + 'static,
{
    open_on(&Midir, port, pick, sink)
}

/// [`open`] on `system`.
pub(crate) fn open_on<F>(
    system: &impl System,
    port: Port,
    pick: Arc<AtomicUsize>,
    mut sink: F,
) -> Result<Connection, String>
where
    F: FnMut(Event, Instant) + Send + 'static,
{
    let routes = port.routes;
    let message = move |message: &[u8]| {
        let read = Instant::now();
        let instrument = pick.load(Ordering::Relaxed);
        routes.events(message, instrument, |event| sink(event, read));
    };
    system.connect(&port.name, Box::new(message))
}

#[cfg(test)]
mod end_to_end;
#[cfg(test)]
mod tests;
