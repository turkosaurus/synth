//! A live session, in the Elm shape `RULES.md` names: a `Model`, the
//! `Msg`s that change it, and the `Cmd`s they ask for, which the
//! session carries out on the output device and the ring into the audio
//! callback.
//!
//! A view reads the model and sends messages, but never builds a session,
//! so a second view can reuse this wiring unchanged.

mod latency;
mod source;

use std::ops::ControlFlow;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::audio::{self, Fault, Faults, Feed, Origin, Player, Record, Reporter, Stamp, Stats};
use crate::input::audio::Channel;
use crate::input::keyboard::{Gating, Keyboard, Kind, Move, Outcome, Stroke, PITCHES};
use crate::script;
use crate::spec::{Config, Event, Key, Severity, StreamName};
use crate::{input, output};

pub(crate) use latency::{Latency, Spread, Window};
pub(crate) use source::{Pick, Selection, Sources, Stream};

/// The most events one message makes: a tick can end every pitch at once.
const EVENTS: usize = PITCHES;

/// What a view sends the session. A view reads its own library's input and
/// translates it into one of these, so the session never names that library.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Msg {
    /// A key, and when it was read.
    Key(Stroke, Instant),
    /// Once per poll: ends every `Fixed` note whose time is up.
    Tick,
    /// The mouse wheel moved the pane with focus this many lines up, or
    /// down when negative.
    Scroll(i64),
    /// The pane the pointer is now over, which the scroll keys then act on.
    Pointer(Focus),
    /// A click on the picker's entry for this instrument.
    Pick(usize),
}

/// The pane the scroll keys act on: the one under the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Focus {
    /// from the start, until the pointer moves
    #[default]
    Log,
    Picker,
    /// a pane with nothing to scroll
    None,
}

/// Every instrument the session baked, by index: a cursor the scroll keys
/// move, and the one every input plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Picker {
    pub(crate) count: usize,
    pub(crate) cursor: usize,
    pub(crate) picked: usize,
}

impl Picker {
    /// The picker over `count` instruments, on `picked`.
    pub(crate) fn new(count: usize, picked: usize) -> Self {
        Self {
            count,
            cursor: picked,
            picked,
        }
    }

    /// The whole list fits a pane, so a page reaches an end.
    fn by(&mut self, by: Move) {
        match by {
            Move::Up => self.step(1),
            Move::Down => self.step(-1),
            Move::PageUp | Move::Top => self.cursor = 0,
            Move::PageDown | Move::End => self.cursor = self.count.saturating_sub(1),
        }
    }

    /// Moves the cursor `up` entries, or down when negative.
    fn step(&mut self, up: i64) {
        let last = self.count.saturating_sub(1) as i64;
        self.cursor = (self.cursor as i64 - up).clamp(0, last) as usize;
    }
}

/// What `update` asks the session to carry out, so `update` itself touches
/// no ring or device.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cmd {
    /// an event, and what caused it, carried to the push so it can be timed
    Play(Event, Origin),
    /// every input plays this instrument from now on
    Pick(usize),
}

/// Everything a view reads. A view gets only `&Model`, so `update` is the
/// one way it changes.
pub(crate) struct Model {
    pub(crate) keyboard: Keyboard,
    /// The same baked table the player reads, copied for the view.
    pub(crate) freqs: crate::spec::Freqs,
    /// Whether the help overlay is up.
    pub(crate) help: bool,
    /// Whether the quit prompt is waiting for y or n.
    pub(crate) asking: bool,
    /// What the scope reads.
    pub(crate) scope: Selection,
    /// Each frame source's channel count, for moving `scope` through them.
    pub(crate) streams: Vec<usize>,
    /// Lines a page key moves the log pane: the rows it shows.
    pub(crate) page: i64,
    pub(crate) scroll: Scroll,
    pub(crate) focus: Focus,
    pub(crate) picker: Picker,
}

/// How the log pane has been asked to move, so the view, which keeps the
/// log, can tell new requests from a glance it has seen: the latest jump
/// to an end, counted, then lines since it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Scroll {
    pub(crate) jumps: u32,
    pub(crate) jump: Jump,
    /// lines toward older events since `jump`, net
    pub(crate) lines: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Jump {
    Top,
    /// the newest, following
    #[default]
    End,
}

impl Scroll {
    fn by(&mut self, by: Move, page: i64) {
        match by {
            Move::Up => self.lines += 1,
            Move::Down => self.lines -= 1,
            Move::PageUp => self.lines += page,
            Move::PageDown => self.lines -= page,
            Move::Top => self.jump_to(Jump::Top),
            Move::End => self.jump_to(Jump::End),
        }
    }

    fn jump_to(&mut self, jump: Jump) {
        self.jumps = self.jumps.wrapping_add(1);
        self.jump = jump;
        self.lines = 0;
    }
}

impl Model {
    /// Apply `msg`, appending what it asks for to `cmds`. `events` is
    /// scratch, empty on entry and on return.
    fn update(
        &mut self,
        msg: Msg,
        events: &mut Vec<Event>,
        cmds: &mut Vec<Cmd>,
    ) -> ControlFlow<()> {
        let (flow, origin) = match msg {
            Msg::Key(stroke, read) if self.asking && stroke.kind == Kind::Press => {
                self.asking = false;
                // the answer is taken whole: a no is never also a note
                let flow = match (stroke.key, self.keyboard.answer(stroke)) {
                    (_, Outcome::Quit) => ControlFlow::Break(()),
                    (Key::Char('y' | 'Y'), _) if !stroke.ctrl => ControlFlow::Break(()),
                    _ => ControlFlow::Continue(()),
                };
                (flow, Origin::Key { read })
            }
            Msg::Key(stroke, read) => {
                // any press closes the overlay and still does what it does,
                // so no key is lost to it; the help key keeps it up
                if stroke.kind == Kind::Press {
                    self.help = false;
                }
                match (self.focus, self.keyboard.scroll(stroke)) {
                    (Focus::Log, Some(by)) => {
                        self.scroll.by(by, self.page);
                        return ControlFlow::Continue(());
                    }
                    (Focus::Picker, Some(by)) => {
                        self.picker.by(by);
                        return ControlFlow::Continue(());
                    }
                    _ => {}
                }
                if self.focus == Focus::Picker && self.keyboard.picks(stroke) {
                    self.pick(self.picker.cursor, events, cmds);
                    cmds.extend(
                        events
                            .drain(..)
                            .map(|event| Cmd::Play(event, Origin::Key { read })),
                    );
                    return ControlFlow::Continue(());
                }
                let flow = match self.keyboard.handle(stroke, events) {
                    Outcome::Quit => ControlFlow::Break(()),
                    Outcome::Ask => {
                        self.asking = true;
                        ControlFlow::Continue(())
                    }
                    Outcome::Help => {
                        self.help = true;
                        ControlFlow::Continue(())
                    }
                    Outcome::Scope => {
                        self.scope = self.scope.next(&self.streams);
                        ControlFlow::Continue(())
                    }
                    Outcome::Continue => ControlFlow::Continue(()),
                };
                (flow, Origin::Key { read })
            }
            Msg::Tick => {
                // a no-op when Held
                self.keyboard.tick(events);
                (ControlFlow::Continue(()), Origin::Release)
            }
            // plays nothing, so there is no event to time
            Msg::Scroll(lines) => {
                match self.focus {
                    Focus::Log => self.scroll.lines += lines,
                    Focus::Picker => self.picker.step(lines),
                    Focus::None => {}
                }
                return ControlFlow::Continue(());
            }
            Msg::Pointer(focus) => {
                self.focus = focus;
                return ControlFlow::Continue(());
            }
            Msg::Pick(index) if index < self.picker.count => {
                self.picker.cursor = index;
                self.pick(index, events, cmds);
                (ControlFlow::Continue(()), Origin::Release)
            }
            Msg::Pick(_) => return ControlFlow::Continue(()),
        };
        cmds.extend(events.drain(..).map(|event| Cmd::Play(event, origin)));
        flow
    }

    /// Every input plays `index` from now on.
    fn pick(&mut self, index: usize, events: &mut Vec<Event>, cmds: &mut Vec<Cmd>) {
        if index == self.picker.picked {
            return;
        }
        self.keyboard.pick(index, events);
        self.picker.picked = index;
        cmds.push(Cmd::Pick(index));
    }

    pub(crate) fn glance(&self) -> Glance {
        Glance {
            sounding: self.keyboard.sounding(),
            last_key: self.keyboard.last_key(),
            octave: self.keyboard.octave(),
            reach: self.keyboard.reach(),
            help: self.help,
            asking: self.asking,
            scope: self.scope,
            scroll: self.scroll,
            focus: self.focus,
            picker: self.picker,
        }
    }
}

/// The part of the model that changes while playing, copied out so a view on
/// another thread can draw it without sharing the keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glance {
    pub(crate) sounding: Option<u8>,
    pub(crate) last_key: Option<char>,
    /// The current shift, and whether it is the one the keyboard started at.
    pub(crate) octave: (i32, bool),
    /// The lowest and highest shift the octave keys can reach.
    pub(crate) reach: (i32, i32),
    pub(crate) help: bool,
    pub(crate) asking: bool,
    pub(crate) scope: Selection,
    pub(crate) scroll: Scroll,
    pub(crate) focus: Focus,
    pub(crate) picker: Picker,
}

/// One input's end of the rings into the audio callback, owned by the
/// thread that reads that input.
pub(crate) struct Ring {
    /// The ring's producer; the consumer lives in the audio callback.
    tx: rtrb::Producer<Event>,
    /// One stamp per event in `tx`, pushed just before it.
    stamps: rtrb::Producer<Stamp>,
    stats: Arc<Stats>,
    faults: Reporter,
    /// each instrument's label, by index
    labels: Arc<[String]>,
    /// the input whose events these are
    from: input::Source,
}

impl Ring {
    // the queue is bounded; a full queue means the audio thread has
    // stalled, and dropping an event is better than blocking input
    fn play(&mut self, event: Event, origin: Origin) {
        // checked together, so a stamp is never left without its event;
        // nothing else pushes, so room cannot shrink after
        if self.stamps.slots() == 0 || self.tx.slots() == 0 {
            self.dropped();
            return;
        }
        let pushed = Instant::now();
        // the stamp goes first, so the callback never pops an event whose
        // stamp is not there yet
        if self.stamps.push(Stamp { pushed, origin }).is_err() || self.tx.push(event).is_err() {
            self.dropped();
            return;
        }
        input::note(&event, &self.labels, &self.from);
    }

    fn dropped(&mut self) {
        self.stats.record_dropped();
        self.faults.push(Fault::Dropped);
    }
}

/// The model and the keyboard's ring: everything a message touches.
///
/// `Send` and apart from the stream, so whichever thread reads input owns it
/// and pushes each event the moment it is read. Its scratch is allocated
/// here, so that thread never allocates.
pub(crate) struct Input {
    model: Model,
    ring: Ring,
    /// the instrument every MIDI port plays, read on each message
    pick: Arc<AtomicUsize>,
    events: Vec<Event>,
    cmds: Vec<Cmd>,
}

impl Input {
    fn new(model: Model, ring: Ring, pick: Arc<AtomicUsize>) -> Self {
        Self {
            model,
            ring,
            pick,
            events: Vec::with_capacity(EVENTS),
            // a pick's own, beside the events
            cmds: Vec::with_capacity(EVENTS + 1),
        }
    }

    pub(crate) fn model(&self) -> &Model {
        &self.model
    }

    /// Apply `msg`, then carry out what it asked for; `Break` once the
    /// player has quit.
    pub(crate) fn update(&mut self, msg: Msg) -> ControlFlow<()> {
        let mut cmds = std::mem::take(&mut self.cmds);
        let flow = self.model.update(msg, &mut self.events, &mut cmds);
        for cmd in cmds.drain(..) {
            self.run(cmd);
        }
        self.cmds = cmds;
        flow
    }

    /// Count a failed read of input, which ends the session, and report
    /// its kind to the view.
    pub(crate) fn read_failed(&mut self, kind: std::io::ErrorKind) {
        self.ring.stats.record_input_error();
        self.ring.faults.push(Fault::InputKeyboard(kind));
    }

    fn run(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Play(event, origin) => self.ring.play(event, origin),
            Cmd::Pick(index) => {
                self.pick.store(index, Ordering::Relaxed);
                let label = self.ring.labels.get(index).map_or("", String::as_str);
                input::events::picked(label);
            }
        }
    }
}

#[cfg(test)]
impl Input {
    /// An input over `model` whose rings nothing reads.
    pub(crate) fn detached(model: Model) -> Self {
        let pick = Arc::new(AtomicUsize::new(model.picker.picked));
        let (tx, _) = rtrb::RingBuffer::new(16);
        let (mut stamps, _, _) = audio::timing(1, 16, 1);
        Self::new(
            model,
            Ring {
                tx,
                stamps: stamps.remove(0),
                stats: Arc::new(Stats::default()),
                faults: Faults::new(1).ring(),
                labels: Arc::from([]),
                from: input::Source::Keyboard,
            },
            pick,
        )
    }

    /// The instrument the MIDI ports read.
    pub(crate) fn picked(&self) -> usize {
        self.pick.load(Ordering::Relaxed)
    }
}

/// The view's side of timing: what the callback records, folded into
/// windows, and the view's own draw rate.
pub(crate) struct Timing {
    pub(crate) latency: Latency,
    /// Frames per callback asked of the device; `None` left it to the
    /// platform.
    pub(crate) requested: Option<u32>,
    records: rtrb::Consumer<Record>,
}

impl Timing {
    /// The view finished drawing a frame at `at`.
    pub(crate) fn drawn(&mut self, at: Instant) {
        self.latency.view.push(at);
    }

    /// Fold in every record the callback has pushed, as of `now`.
    pub(crate) fn drain(&mut self, now: Instant) {
        while let Ok(record) = self.records.pop() {
            self.latency.record(now, record);
        }
        self.latency.prune(now);
    }
}

/// A scene playing live on the default output device.
pub struct Session {
    input: Input,
    timing: Timing,
    pub(crate) stats: Arc<Stats>,
    faults: Faults,
    /// The frames a view can read, off the audio thread.
    sources: Sources,
    /// One per device the scene's MIDI inputs name: open, or why not.
    pub(crate) midi: Vec<input::midi::Status>,
    /// The scene's load diagnostics, in its report's order.
    pub(crate) diagnostics: Vec<(Severity, String)>,
    /// Each instrument's label, by index: what the picker lists.
    pub(crate) instruments: Arc<[String]>,
    /// Kept only so each port stays open until the session drops.
    _midi: Vec<input::midi::Connection>,
    /// Kept only so the stream plays until the session drops.
    _stream: audio::Running,
}

impl Session {
    /// Open the device, load the scene at `path` (or the default without
    /// one), and start it playing from the keyboard.
    pub fn open(path: Option<&Path>, gating: Gating, config: &Config) -> Result<Self, Error> {
        let output = output::audio::open(config.buffer.size)?;
        let started = std::time::Instant::now();
        let scene = script::live(
            path,
            output.sample_rate,
            config.custom.as_deref(),
            config.instruments_warn,
        )?;
        let shown = path.map_or(Path::new(script::scenes::DEFAULT), |path| path);
        script::log::loaded(shown, started.elapsed());
        let picked = preselected(&scene);
        let pick = Arc::new(AtomicUsize::new(picked));

        let labels: Arc<[String]> = scene
            .reports
            .iter()
            .map(|(label, _)| label.clone())
            .collect();
        let diagnostics = scene
            .every()
            .map(|(about, d)| {
                let text = match about {
                    Some(about) => format!("{about}: {d}"),
                    None => d.to_string(),
                };
                (d.severity(), text)
            })
            .collect();

        // the view reads the same baked table the player does,
        // and the player takes ownership of it.
        // 128 f32 copied once at startup.
        let freqs = scene.freqs.clone();

        // a scene with no MIDI input never touches the MIDI system
        let names = match scene.midi.is_empty() {
            true => Ok(Vec::new()),
            false => input::midi::names(),
        };
        if let (Ok(names), Some(custom)) = (&names, config.custom.as_deref()) {
            capture(custom, names);
        }
        let plan = input::midi::Plan::new(names, &scene.midi);
        // the keyboard's ring, then one per MIDI port, since a ring takes
        // one producer; the consumers move into the audio callback
        let rings = 1 + plan.ports.len();
        let (txs, rxs): (Vec<_>, Vec<_>) = (0..rings)
            .map(|_| rtrb::RingBuffer::<Event>::new(config.queue))
            .unzip();
        let sample_rate = output.sample_rate as f32;
        let tee_frames =
            |rate: f32| ((rate * config.tui.source_tee.as_secs_f32()).ceil() as usize).max(1);
        let (tee_tx, output_tee) = audio::tee(tee_frames(sample_rate), output.channels);
        let meter = meter_channel(config, output.input.as_ref().map(|c| c.channels))?;
        let player = Player::new(
            Feed::Live {
                instruments: scene.timeline.instruments,
                events: rxs,
            },
            scene.freqs,
            sample_rate,
        )
        .with_filter(scene.filter)
        .with_output_tee(tee_tx);

        let (stamps, recorder, records) =
            audio::timing(rings, config.queue, config.tui.latency_records);
        let stats = Arc::new(Stats::default());
        let mut faults = Faults::new(config.tui.faults);
        // the input's tee is made here, and its stream opened beside the
        // output's, on the output thread
        let mut input_tee = None;
        let input = output.input.as_ref().and_then(|device| {
            let rate = device.sample_rate as f32;
            let (tx, tee) = audio::tee(tee_frames(rate), device.channels);
            input_tee = Some((rate, tee));
            input::audio::prepare(&output, tx, meter, Arc::clone(&stats), &mut faults)
        });
        let stream = output::audio::stream(
            &output,
            player,
            Arc::clone(&stats),
            Some(recorder),
            &mut faults,
            input,
            config.watchdog,
            config.buffer.clone(),
        )?;
        let heard = match input_tee.filter(|_| stream.input) {
            Some((rate, tee)) => Stream::new(StreamName::InputAudio.name(), rate, tee),
            None => Stream::missing(StreamName::InputAudio.name(), sample_rate),
        };
        let streams = vec![
            heard,
            Stream::new(StreamName::OutputAudio.name(), sample_rate, output_tee),
        ];
        let channels: Vec<usize> = streams.iter().map(Stream::channels).collect();
        let selection = selection(config, &streams)?;

        let froms = std::iter::once(input::Source::Keyboard)
            .chain(plan.ports.iter().map(input::midi::Port::source));
        let mut rings: Vec<Ring> = txs
            .into_iter()
            .zip(stamps)
            .zip(froms)
            .map(|((tx, stamps), from)| Ring {
                tx,
                stamps,
                stats: Arc::clone(&stats),
                faults: faults.ring(),
                labels: Arc::clone(&labels),
                from,
            })
            .collect();
        let keys = rings.remove(0);
        let mut connections = Vec::new();
        let mut opened = Vec::new();
        for (port, mut ring) in plan.ports.iter().cloned().zip(rings) {
            let name = port.name.clone();
            let sink = move |event, read| ring.play(event, Origin::Midi { read });
            opened.push(
                input::midi::open(port, Arc::clone(&pick), sink).map(|connection| {
                    input::events::port_opened(&name);
                    connections.push(connection);
                }),
            );
        }
        let midi = plan.statuses(&opened);
        let count = labels.len();
        midi.iter().for_each(input::events::status);

        Ok(Self {
            input: Input::new(
                Model {
                    keyboard: Keyboard::new(scene.keymap, gating, picked),
                    freqs,
                    help: false,
                    asking: false,
                    scope: selection,
                    streams: channels,
                    page: config.tui.log_rows.into(),
                    scroll: Scroll::default(),
                    focus: Focus::default(),
                    picker: Picker::new(count, picked),
                },
                keys,
                pick,
            ),
            timing: Timing {
                latency: Latency::new(config.tui.latency_window),
                requested: output.requested(),
                records,
            },
            stats,
            faults,
            sources: Sources::new(streams, selection),
            midi,
            diagnostics,
            instruments: labels,
            _midi: connections,
            _stream: stream,
        })
    }

    pub(crate) fn model(&self) -> &Model {
        self.input.model()
    }

    /// The input side, lent to the thread that reads keys, beside the timing,
    /// stats, and faults the view keeps.
    pub(crate) fn split(&mut self) -> Split<'_> {
        Split {
            input: &mut self.input,
            timing: &mut self.timing,
            stats: &self.stats,
            faults: &mut self.faults,
            sources: &mut self.sources,
        }
    }
}

/// A session lent out in parts: the input to the thread that reads keys,
/// the rest to the view.
pub(crate) struct Split<'a> {
    pub(crate) input: &'a mut Input,
    pub(crate) timing: &'a mut Timing,
    pub(crate) stats: &'a Stats,
    pub(crate) faults: &'a mut Faults,
    pub(crate) sources: &'a mut Sources,
}

/// The instrument the picker starts on: the keyboard's, else the first
/// MIDI input's, else the first the scene baked.
fn preselected(scene: &crate::spec::Scene) -> usize {
    let midi = scene.midi.iter().flat_map(|input| &input.instruments);
    scene
        .keymap
        .instruments
        .iter()
        .chain(midi)
        .next()
        .copied()
        .unwrap_or(0)
}

/// The source `settings.lua` starts the scope on, which must be one of
/// `streams`. Any channel of a stream that did not open reads as its mix,
/// since there are no channels to check it against, and the view says the
/// stream is missing.
/// Writes a device file in `custom` for each device among the port
/// `names` that has none, naming each in the log. A file that cannot be
/// written is a warning: the session plays without it.
fn capture(custom: &Path, names: &[String]) -> Vec<String> {
    match script::devices::capture(custom, &input::midi::devices(names)) {
        Ok(wrote) => {
            for file in &wrote {
                script::home::events::device_written(file);
            }
            wrote
        }
        Err(error) => {
            script::home::events::device_not_written(&format!("{error:#}"));
            Vec::new()
        }
    }
}

fn selection(config: &Config, streams: &[Stream]) -> Result<Selection, Error> {
    let name = config.tui.source_stream.name();
    let stream = streams
        .iter()
        .position(|stream| stream.name == name)
        .ok_or(Error::SourceStream { stream: name })?;
    let channels = streams[stream].channels();
    let pick = match config.tui.source_channel {
        0 => Pick::Mix,
        _ if channels == 0 => Pick::Mix,
        n if n <= channels => Pick::Channel(n - 1),
        channel => {
            return Err(Error::SourceChannel {
                stream: name,
                channel,
                channels,
            })
        }
    };
    Ok(Selection { stream, pick })
}

/// The channel `settings.lua` gives the input.audio meter, which must be one
/// of its `channels`. With no input.audio there is nothing to check, and
/// the meter says so.
fn meter_channel(config: &Config, channels: Option<usize>) -> Result<Channel, Error> {
    match (config.input.audio.channel, channels) {
        (0, _) | (_, None) => Ok(Channel::All),
        (n, Some(channels)) if n <= channels => Ok(Channel::One(n - 1)),
        (channel, Some(channels)) => Err(Error::MeterChannel { channel, channels }),
    }
}

/// Why a session did not open.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error(transparent)]
    Output(#[from] audio::Error),

    #[error(transparent)]
    Scene(#[from] script::Error),

    #[error("settings.lua tui source: stream {stream:?} is not open")]
    SourceStream { stream: &'static str },

    #[error("settings.lua tui source: channel {channel}, but {stream} has {channels}")]
    SourceChannel {
        stream: &'static str,
        channel: usize,
        channels: usize,
    },

    #[error("settings.lua input.audio: channel {channel}, but input.audio has {channels}")]
    MeterChannel { channel: usize, channels: usize },
}

#[cfg(test)]
pub(crate) mod tests;
