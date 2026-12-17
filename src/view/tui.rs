//! Drives a `Session` and draws it.

use std::io::Stdout;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::Thread;
use std::time::{Duration, Instant};

use anyhow::Context;
use crossterm::event::{self, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::backend::{CrosstermBackend, FromCrossterm};
use ratatui::layout::{Constraint, Flex, Layout, Rect, Spacing};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::merge::MergeStrategy;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Cell, Clear, Gauge, Padding, Paragraph, RenderDirection, Row, Sparkline, SparklineBar,
    Table,
};
use ratatui::{Frame, Terminal};

use crate::audio::{Fault, Faults, Snapshot, Stats};
use crate::input::keyboard::{Gating, Kind, Stroke};
use crate::log::queue::{Event, Queue};
use crate::session::{
    Focus, Glance, Input, Jump, Latency, Msg, Picker, Scroll, Session, Sources, Split, Spread,
    Timing, Window,
};
use crate::spec::{Budget, Freqs, Key, Keymap, Severity, StreamName, TuiConfig};

use self::log::Log;
use super::fft::Transform;
use super::meter::{self, Activity, Meter};
use super::scope::{Oscilloscope, Scope};
use super::spectrum::Spectrum;

mod draw;
mod keys;
mod latency;
mod log_pane;
mod meters;
mod picker;

use self::draw::{draw, pane, View};
use self::keys::{label, stroke};
use self::latency::{latency_rows, stages, Scale, Stage};
use self::log_pane::{log_section, scroll_log, Look};
use self::meters::{bar, health, level_label};
use self::picker::{first, picker, picker_state};

const POPUP_FILL: Color = Color::Yellow;
const POPUP_INK: Color = Color::Black;

const VALUE_WIDTH: u16 = 16;
const LABEL_WIDTH: u16 = 6;
const INPUT_WIDTH: u16 = LABEL_WIDTH + COLUMN_GAP + VALUE_WIDTH + 2;
const COLUMN_GAP: u16 = 2;
/// the picked mark and both borders
const PICKER_MARGIN: usize = 4;
const SPARK_ROWS: u16 = 2;
const METER_ROWS: u16 = 4 + SPARK_ROWS;
/// the header and five stages
const LATENCY_ROWS: u16 = 6;
const STATS_ROWS: u16 = METER_ROWS + LATENCY_ROWS;
const STAGE_WIDTH: u16 = 7;
const NUMBER_WIDTH: u16 = 7;
/// Below this the bar keeps only the p99 column; below the next, only
/// numbers.
const LATENCY_FULL: u16 = 60;
const LATENCY_BAR: u16 = 40;
/// Glances the input thread can hand over before the view takes them.
const GLANCES: usize = 4;
/// Keys taken from the terminal per read; any more wait for the next.
const KEYS: usize = 64;

/// Draw `session` and feed it keys until the player quits. `notice` is a
/// line about the config, shown in the footer. The log pane shows the
/// scene's diagnostics and what `queue` carries, from `least` up.
pub fn run(
    session: &mut Session,
    config: &TuiConfig,
    notice: Option<&'static str>,
    queue: Option<Queue>,
    least: Severity,
) -> anyhow::Result<()> {
    crate::terminal::require()?;
    let gating = session.model().keyboard.gating();

    // built before enter(), so a failure here needs no teardown.
    // backend goes straight over stdout rather than through ratatui::init()
    let backend = CrosstermBackend::new(std::io::stdout());
    let mut terminal = Terminal::new(backend).context("building terminal")?;

    // restores the terminal on every way out of here, a panic included
    let _restore = crate::terminal::enter(gating)?;

    // the view's own copies of what never changes while playing,
    // so the draw loop shares nothing with the input thread but the ring
    let model = session.model();
    let still = Still {
        keymap: model.keyboard.keymap().clone(),
        freqs: model.freqs.clone(),
        gating,
        glance: model.glance(),
        notice,
        midi: session
            .midi
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("  "),
        look: Look::now(),
        log_at: Area::default(),
        instruments: session.instruments.to_vec(),
        picker_at: Area::default(),
    };
    let mut log = Log::new(config.log_rows.into(), config.log_history, least);
    let timestamp = crate::log::queue::timestamp();
    for (severity, text) in &session.diagnostics {
        log.push(Event {
            severity: *severity,
            target: "script".to_string(),
            message: text.clone(),
            fields: Vec::new(),
            timestamp: timestamp.clone(),
        });
    }
    let Split {
        input,
        timing,
        stats,
        faults,
        sources,
    } = session.split();
    let lent = Lent {
        stats,
        timing,
        faults,
        sources,
        log,
        queue,
    };

    // a ring rather than a lock on the keyboard: a push never waits, so a
    // key is never held up behind a draw, and the view only ever needs the
    // latest copy. unpark wakes the view to draw it at once.
    let (tx, rx) = rtrb::RingBuffer::new(GLANCES);
    let view = std::thread::current();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let reader = std::thread::Builder::new()
            .name("input".into())
            .spawn_scoped(scope, || {
                let read = read(
                    input,
                    &mut Console,
                    config.poll,
                    &done,
                    tx,
                    &view,
                    Areas {
                        log: &still.log_at,
                        picker: &still.picker_at,
                    },
                );
                view.unpark();
                read
            })
            .context("spawning input thread")?;
        let drawn = drive(&mut terminal, lent, &still, rx, config);
        done.store(true, Ordering::Relaxed);
        let read = reader
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        drawn.and(read)
    })
}

/// One thing the input thread reads.
#[derive(Clone, Copy, Debug)]
enum Read {
    Key(KeyEvent),
    /// the mouse wheel, in lines toward older log events, at a cell
    Wheel {
        lines: i64,
        column: u16,
        row: u16,
    },
    /// the pointer moved to a cell
    Pointer {
        column: u16,
        row: u16,
    },
    /// the left button went down on a cell
    Click {
        column: u16,
        row: u16,
    },
}

/// Where the view last drew the log section, divider included, for the
/// input thread to tell whether the wheel turned over it.
#[derive(Debug, Default)]
struct Area(AtomicU64);

impl Area {
    fn set(&self, area: Rect) {
        let packed = [area.x, area.y, area.width, area.height]
            .into_iter()
            .fold(0, |packed, part| packed << 16 | u64::from(part));
        self.0.store(packed, Ordering::Relaxed);
    }

    fn rect(&self) -> Rect {
        let packed = self.0.load(Ordering::Relaxed);
        let part = |at: u32| (packed >> (48 - 16 * at)) as u16;
        Rect::new(part(0), part(1), part(2), part(3))
    }

    fn contains(&self, column: u16, row: u16) -> bool {
        self.rect()
            .contains(ratatui::layout::Position::new(column, row))
    }
}

/// Where the view last drew each pane the pointer can give focus to.
#[derive(Clone, Copy)]
struct Areas<'a> {
    log: &'a Area,
    /// the picker's pane, borders included
    picker: &'a Area,
}

impl Areas<'_> {
    fn focus(self, column: u16, row: u16) -> Focus {
        match (column, row) {
            _ if self.picker.contains(column, row) => Focus::Picker,
            _ if self.log.contains(column, row) => Focus::Log,
            _ => Focus::None,
        }
    }

    /// The instrument listed at `row` of the picker, as drawn with its
    /// cursor on `cursor`.
    fn entry(self, column: u16, row: u16, cursor: usize) -> Option<usize> {
        let inner = pane().inner(self.picker.rect());
        if !inner.contains(ratatui::layout::Position::new(column, row)) {
            return None;
        }
        Some(first(cursor, inner.height) + usize::from(row - inner.y))
    }
}

/// Where the input thread's keys and wheel come from.
trait Source {
    /// Wait up to `wait` for input, then append what is already queued,
    /// each with when it was read, while `out` has spare capacity. An error
    /// ends the session: a terminal that failed once is not retried.
    fn reads(&mut self, wait: Duration, out: &mut Vec<(Read, Instant)>) -> anyhow::Result<()>;
}

/// The terminal, through crossterm.
struct Console;

impl Source for Console {
    fn reads(&mut self, wait: Duration, out: &mut Vec<(Read, Instant)>) -> anyhow::Result<()> {
        if !event::poll(wait).context("polling terminal")? {
            return Ok(());
        }
        while out.len() < out.capacity()
            && event::poll(Duration::ZERO).context("polling terminal")?
        {
            let read = match event::read().context("reading input")? {
                event::Event::Key(key) => Read::Key(key),
                event::Event::Mouse(mouse) => {
                    let (column, row) = (mouse.column, mouse.row);
                    let lines = match mouse.kind {
                        event::MouseEventKind::ScrollUp => 1,
                        event::MouseEventKind::ScrollDown => -1,
                        event::MouseEventKind::Down(event::MouseButton::Left) => {
                            out.push((Read::Click { column, row }, Instant::now()));
                            continue;
                        }
                        _ => {
                            out.push((Read::Pointer { column, row }, Instant::now()));
                            continue;
                        }
                    };
                    Read::Wheel { lines, column, row }
                }
                _ => continue,
            };
            out.push((read, Instant::now()));
        }
        Ok(())
    }
}

/// Read keys as they arrive and push their notes to the ring at once, then
/// hand the view a fresh `Glance` whenever one changed, waking `view`.
fn read(
    input: &mut Input,
    source: &mut impl Source,
    poll: Duration,
    done: &AtomicBool,
    mut tx: rtrb::Producer<Glance>,
    view: &Thread,
    areas: Areas,
) -> anyhow::Result<()> {
    let mut shown = input.model().glance();
    let mut keys = Vec::with_capacity(KEYS);
    let mut pointer = None;
    let mut focus = Focus::default();
    loop {
        // SIGTERM and SIGHUP only set a flag; leaving here restores the
        // terminal through the same path as the quit key
        if crate::terminal::interrupted() || done.load(Ordering::Relaxed) {
            return Ok(());
        }

        // poll bounds the wait so Fixed note-offs still fall due on time
        keys.clear();
        if let Err(error) = source.reads(poll, &mut keys) {
            input.read_failed(io_kind(&error));
            return Err(error);
        }
        for &(got, read) in &keys {
            if let Read::Wheel { column, row, .. }
            | Read::Pointer { column, row }
            | Read::Click { column, row } = got
            {
                pointer = Some((column, row));
            }
            // checked at each read, since a redraw can move a pane under a
            // pointer that stayed put
            let now = pointer.map_or(focus, |(column, row)| areas.focus(column, row));
            if now != focus {
                focus = now;
                let _ = input.update(Msg::Pointer(focus));
            }
            let msg = match got {
                Read::Key(key) => match stroke(key) {
                    Some(stroke) => Msg::Key(stroke, read),
                    None => continue,
                },
                Read::Wheel { lines, .. } if focus != Focus::None => Msg::Scroll(lines),
                Read::Click { column, row } => {
                    let cursor = input.model().picker.cursor;
                    match areas.entry(column, row, cursor) {
                        Some(index) => Msg::Pick(index),
                        None => continue,
                    }
                }
                Read::Wheel { .. } | Read::Pointer { .. } => continue,
            };
            if input.update(msg).is_break() {
                return Ok(());
            }
        }

        if input.update(Msg::Tick).is_break() {
            return Ok(());
        }

        // the view has gone, so there is no one left to play for
        if tx.is_abandoned() {
            return Ok(());
        }
        let glance = input.model().glance();
        // a full ring is offered the same glance again next poll
        if glance != shown && tx.push(glance).is_ok() {
            shown = glance;
            view.unpark();
        }
    }
}

fn io_kind(error: &anyhow::Error) -> std::io::ErrorKind {
    error
        .downcast_ref::<std::io::Error>()
        .map_or(std::io::ErrorKind::Other, std::io::Error::kind)
}

/// What the view draws from that stays put while playing.
struct Still {
    keymap: Keymap,
    freqs: Freqs,
    gating: Gating,
    /// before the first key
    glance: Glance,
    notice: Option<&'static str>,
    /// which MIDI ports play, or why a device does not; empty without MIDI
    midi: String,
    look: Look,
    log_at: Area,
    /// each instrument's label, by index
    instruments: Vec<String>,
    picker_at: Area,
}

/// The parts of a session the view reads while the input thread has the
/// rest.
struct Lent<'a> {
    stats: &'a Stats,
    timing: &'a mut Timing,
    faults: &'a mut Faults,
    sources: &'a mut Sources,
    log: Log,
    /// `None` when nothing feeds the log pane but the scene
    queue: Option<Queue>,
}

/// Redraw every `poll`, and at once when the input thread reports a change,
/// until it stops.
fn drive(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    lent: Lent,
    still: &Still,
    mut rx: rtrb::Consumer<Glance>,
    config: &TuiConfig,
) -> anyhow::Result<()> {
    let Lent {
        stats,
        timing,
        faults,
        sources,
        mut log,
        mut queue,
    } = lent;
    // ballistics are the view's, not the device's: the callback has no
    // business knowing the frame rate a bar falls at
    let mut peak = Meter::new(config.meter_hold, config.meter_fall);
    let mut heard = Meter::new(config.meter_hold, config.meter_fall);
    let hearing = sources.is_open(StreamName::InputAudio.name());
    let mut activity = Activity::default();
    let history = sources.sample_rate() * config.scope_history.as_secs_f32();
    let mut scope = Scope::new(config.scope_cycles);
    let mut transform = Transform::new(config.spectrum_size);
    // one window for both views: long enough to find the scope's trigger
    // in, and to fill a transform
    sources.keep((history.ceil() as usize).max(config.spectrum_size));
    let mut last = Instant::now();
    let mut glance = still.glance;
    let mut scrolled = glance.scroll;

    loop {
        // one snapshot() per frame gauges reset,
        // so widgets must share one capture
        let snap = stats.snapshot();

        let now = Instant::now();
        let dt = now - last;
        last = now;
        peak.update(meter::scale(snap.peak, config.meter_floor_db), dt);
        heard.update(
            meter::scale(snap.input_audio_peak, config.meter_floor_db),
            dt,
        );
        activity.update(meter::scale(snap.peak, config.meter_floor_db), snap.clipped);

        // spread sorts each window, so it is taken before the draw it
        // would otherwise be counted in
        timing.drain(now);
        // before the log, which shows the warnings it raises
        faults.drain();
        if let Some(queue) = &mut queue {
            log.drain(queue);
        }
        scroll_log(&mut log, &scrolled, &glance.scroll);
        scrolled = glance.scroll;
        let latency = stages(&timing.latency, config);
        let fps = timing.latency.view.per_second();

        sources.select(glance.scope);
        sources.read();
        transform
            .update(sources.recent())
            .context("transforming the spectrum")?;
        scope.tune(glance.sounding.and_then(|note| still.freqs.hz(note)));
        let source = sources.to_string();
        let sample_rate = sources.sample_rate();
        let recent = sources.recent();
        let view = View {
            wave: scope.window(recent, sample_rate),
            source: &source,
            transform: &transform,
            sample_rate,
            keymap: &still.keymap,
            glance: &glance,
            snap: &snap,
            fault: faults.last(),
            peak: &peak,
            heard: hearing.then_some(&heard),
            activity: &activity,
            freqs: &still.freqs,
            gating: still.gating,
            floor_db: config.meter_floor_db,
            latency: &latency,
            fps,
            requested: match snap.asked_frames {
                0 => timing.requested,
                asked => Some(asked),
            },
            config,
            notice: still.notice,
            midi: &still.midi,
            log: &log,
            look: &still.look,
            log_at: &still.log_at,
            instruments: &still.instruments,
            picker_at: &still.picker_at,
        };
        terminal.draw(|frame| draw(frame, &view))?;
        timing.drawn(Instant::now());

        // woken early by a glance, or by the input thread ending
        std::thread::park_timeout(config.poll);
        // only the latest copy matters
        while let Ok(next) = rx.pop() {
            glance = next;
        }
        // quit, an interrupt, or an input error, which the caller reports;
        // drained once more for a fault the input thread pushed on its way out
        if rx.is_abandoned() {
            faults.drain();
            return Ok(());
        }
    }
}

mod log;

#[cfg(test)]
mod tests;
