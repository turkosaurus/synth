//! What the inputs log: `input.keyboard`, `input.midi`, and `input.picker`.

use tracing::{debug, info, warn};

use super::{midi, Source};

pub(crate) fn note_on(source: &Source, instrument: &str, note: u8, velocity: u8) {
    match source {
        Source::Keyboard => {
            debug!(target: "input.keyboard", note, velocity, instrument, "note on");
        }
        Source::Midi(device) => {
            debug!(target: "input.midi", device, note, velocity, instrument, "note on");
        }
    }
}

pub(crate) fn note_off(source: &Source, instrument: &str, note: u8) {
    match source {
        Source::Keyboard => debug!(target: "input.keyboard", note, instrument, "note off"),
        Source::Midi(device) => {
            debug!(target: "input.midi", device, note, instrument, "note off");
        }
    }
}

pub(crate) fn picked(instrument: &str) {
    info!(target: "input.picker", instrument, "picked");
}

pub(crate) fn port_opened(port: &str) {
    info!(target: "input.midi", port, "port opened");
}

/// An open port is the narrative; a device left unplayed is probably not
/// what the scene meant.
pub(crate) fn status(status: &midi::Status) {
    match status {
        midi::Status::Open(device) => info!(target: "input.midi", device, "opened"),
        midi::Status::Ports(ports) => info!(target: "input.midi", ports, "opened"),
        midi::Status::NotFound(device) => warn!(target: "input.midi", device, "not found"),
        midi::Status::Failed(error) => warn!(target: "input.midi", error, "failed"),
    }
}
