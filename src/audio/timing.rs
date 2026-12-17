//! Stage timing for live events. Each input pushes a [`Stamp`] into its
//! own ring just before each event into its event ring, and the callback
//! pops one stamp per live event the player applied from that ring, so each
//! pair stays in order. Kept out of `render` so the player and `Event`
//! carry no wall-clock time.

use std::time::{Duration, Instant};

/// What put a live event in the ring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origin {
    /// a key read at `read`
    Key { read: Instant },
    /// a MIDI message that arrived at `read`
    Midi { read: Instant },
    /// a `Fixed` note-off from the keyboard's tick, or a release on a
    /// click in the picker: no key caused it, so it is paired but not
    /// recorded
    Release,
}

/// Pushed beside each live event, before it.
#[derive(Clone, Copy, Debug)]
pub struct Stamp {
    pub pushed: Instant,
    pub origin: Origin,
}

/// One reading from the callback, for a reader off the audio thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Record {
    /// a key's event as the callback applied it
    Key {
        /// key read until pushed
        input: Duration,
        /// pushed until the callback that applied it began
        wait: Duration,
        /// that callback's `playback - callback`
        output: Duration,
    },
    /// a MIDI message's event as the callback applied it, timed as a key's
    Midi {
        input: Duration,
        wait: Duration,
        output: Duration,
    },
    /// one callback's `playback - callback`, as the driver reports it
    Output(Duration),
}

/// The callback's end of the timing rings.
pub struct Recorder {
    /// one per event ring, in the player's ring order
    stamps: Vec<rtrb::Consumer<Stamp>>,
    records: rtrb::Producer<Record>,
}

/// `rings` rings of `stamps` stamps, one per event ring and as large, and
/// one of `records` records. Returns the stamp producers, the recorder for
/// [`crate::output::audio::stream`], and the record consumer.
pub fn timing(
    rings: usize,
    stamps: usize,
    records: usize,
) -> (Vec<rtrb::Producer<Stamp>>, Recorder, rtrb::Consumer<Record>) {
    let (stamp_tx, stamp_rx) = (0..rings).map(|_| rtrb::RingBuffer::new(stamps)).unzip();
    let (record_tx, record_rx) = rtrb::RingBuffer::new(records);
    let recorder = Recorder {
        stamps: stamp_rx,
        records: record_tx,
    };
    (stamp_tx, recorder, record_rx)
}

impl Recorder {
    /// Pairs stamps from each ring with the live events, `events` by ring,
    /// just applied by a callback that began at `start`, whose output
    /// latency is `output`. Returns the records with no room in the ring.
    pub(crate) fn applied(&mut self, events: &[u32], start: Instant, output: Duration) -> u64 {
        let mut dropped = 0;
        for (stamps, &events) in self.stamps.iter_mut().zip(events) {
            for _ in 0..events {
                // popped even when its record cannot be pushed, so the next
                // stamp still pairs with the next event
                let Ok(stamp) = stamps.pop() else {
                    break;
                };
                let input = |read: Instant| stamp.pushed.saturating_duration_since(read);
                let wait = start.saturating_duration_since(stamp.pushed);
                let record = match stamp.origin {
                    Origin::Key { read } => Record::Key {
                        input: input(read),
                        wait,
                        output,
                    },
                    Origin::Midi { read } => Record::Midi {
                        input: input(read),
                        wait,
                        output,
                    },
                    Origin::Release => continue,
                };
                dropped += u64::from(self.records.push(record).is_err());
            }
        }
        dropped
    }

    /// Returns 1 when the ring had no room for it.
    pub(crate) fn output(&mut self, latency: Duration) -> u64 {
        u64::from(self.records.push(Record::Output(latency)).is_err())
    }
}

#[cfg(test)]
mod tests;
