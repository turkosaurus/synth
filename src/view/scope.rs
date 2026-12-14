//! Oscilloscope: the newest samples of a source, the window of them held
//! on a trigger, and the widget that draws it.
//!
//! Only `core`, `alloc`, and ratatui's no_std widgets, so it can draw on an
//! embedded display. Reading the source stays with the runtime.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::symbols::Marker;
use ratatui::widgets::canvas::{Canvas, Line as Segment};
use ratatui::widgets::Widget;

/// The pitch found in the source, and how much of it a window spans.
pub(crate) struct Scope {
    /// cycles of the pitch one window spans
    cycles: f32,
    /// seconds a window spans when no pitch is found
    fallback: f32,
    hz: Option<f32>,
}

impl Scope {
    /// A scope drawing `cycles` of the pitch, or `fallback` seconds without
    /// one. A window needs one more cycle of history than it draws to find
    /// its trigger in.
    pub(crate) fn new(cycles: f32, fallback: f32) -> Self {
        Self {
            cycles,
            fallback,
            hz: None,
        }
    }

    /// The pitch to trigger on; `None` falls back to a fixed window.
    pub(crate) fn tune(&mut self, hz: Option<f32>) {
        self.hz = hz.filter(|hz| *hz > 0.0);
    }

    pub(crate) fn hz(&self) -> Option<f32> {
        self.hz
    }

    /// `cycles` of the pitch, or the fallback span, from `history`, oldest
    /// first, starting on the newest rising zero crossing that leaves room
    /// for all of it.
    pub(crate) fn window<'a>(&self, history: &'a [f32], sample_rate: f32) -> &'a [f32] {
        let span = match self.hz {
            Some(hz) => self.cycles / hz,
            None => self.fallback,
        };
        // rounded by hand: f32::round is not in core
        window(history, (span * sample_rate + 0.5) as usize)
    }
}

/// The last `len` samples of `samples` that start on a rising zero
/// crossing, or simply the last `len` if none has room after it, so the
/// wave at least shows while it jitters.
fn window(samples: &[f32], len: usize) -> &[f32] {
    let len = len.min(samples.len());
    let last = samples.len() - len;
    let start = (1..=last)
        .rev()
        .find(|&i| samples[i - 1] < 0.0 && samples[i] >= 0.0)
        .unwrap_or(last);
    &samples[start..start + len]
}

/// `wave` across the whole area but a one-column gutter on its left, on a
/// fixed -1..1 axis, so clipping reads as a flat top rather than being
/// scaled away. Braille gives each cell 2x4 dots, and joining samples keeps
/// a high pitch from drawing as dots.
pub(crate) struct Oscilloscope<'a> {
    /// oldest first, already triggered
    pub(crate) wave: &'a [f32],
    /// where the pitch sits in the gutter, from 0 at the bottom to 1 at
    /// the top; `None` leaves it empty
    pub(crate) marker: Option<f32>,
}

/// The pitch marker's row from the top of `rows`, for a `height` from 0 at
/// the bottom to 1 at the top.
fn marker_row(height: f32, rows: u16) -> u16 {
    let below = height.clamp(0.0, 1.0) * f32::from(rows.saturating_sub(1)) + 0.5;
    rows.saturating_sub(1) - below as u16
}

impl Widget for Oscilloscope<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.is_empty() {
            return;
        }
        if let Some(height) = self.marker {
            let y = area.top() + marker_row(height, area.height);
            buf[(area.left(), y)].set_symbol("▸").set_fg(Color::Green);
        }
        let area = Rect {
            x: area.x + 1,
            width: area.width - 1,
            ..area
        };
        let wave = self.wave;
        Canvas::default()
            .marker(Marker::Braille)
            .x_bounds([0.0, wave.len().saturating_sub(1).max(1) as f64])
            .y_bounds([-1.0, 1.0])
            .paint(|ctx| {
                ctx.draw(&Segment::new(
                    0.0,
                    0.0,
                    wave.len() as f64,
                    0.0,
                    Color::DarkGray,
                ));
                ctx.layer();
                for (x, pair) in wave.windows(2).enumerate() {
                    ctx.draw(&Segment::new(
                        x as f64,
                        f64::from(pair[0]),
                        x as f64 + 1.0,
                        f64::from(pair[1]),
                        Color::Green,
                    ));
                }
            })
            .render(area, buf);
    }
}

#[cfg(test)]
mod tests;
