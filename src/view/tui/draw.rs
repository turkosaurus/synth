use super::*;

/// Everything one frame is drawn from, gathered once per iteration.
///
/// Grouped rather than passed positionally: the list had reached the point
/// where the order of eight arguments was the only thing telling them apart,
/// and whatever a second screen needs will land here too.
#[derive(Clone, Copy)]
pub(super) struct View<'a> {
    /// the scope's window, oldest first
    pub(super) wave: &'a [f32],
    /// what the scope and spectrum read, for their titles
    pub(super) source: &'a str,
    pub(super) transform: &'a Transform,
    /// the source's, which places its bins in hz
    pub(super) sample_rate: f32,
    pub(super) keymap: &'a Keymap,
    pub(super) glance: &'a Glance,
    pub(super) snap: &'a Snapshot,
    /// the latest fault, shown beside its count
    pub(super) fault: Option<Fault>,
    pub(super) peak: &'a Meter,
    /// input.audio's level; `None` when the device has none open
    pub(super) heard: Option<&'a Meter>,
    pub(super) activity: &'a Activity,
    pub(super) freqs: &'a Freqs,
    pub(super) gating: Gating,
    /// the meter's floor, from `settings.lua`
    pub(super) floor_db: f32,
    pub(super) latency: &'a [Stage],
    /// frames drawn in the last second
    pub(super) fps: usize,
    /// frames per callback asked of the device; `None` left it to the
    /// platform
    pub(super) requested: Option<u32>,
    pub(super) config: &'a TuiConfig,
    /// about the config, beside the key hints
    pub(super) notice: Option<&'static str>,
    pub(super) midi: &'a str,
    pub(super) log: &'a Log,
    pub(super) look: &'a Look,
    pub(super) log_at: &'a Area,
    pub(super) instruments: &'a [String],
    pub(super) picker_at: &'a Area,
}

/// The buffer the device gave, and whether it differs from the one asked
/// for. `got` is 0 before the first callback.
pub(super) fn buffer(requested: Option<u32>, got: u32) -> (String, bool) {
    let shown = match got {
        0 => "—".to_string(),
        frames => frames.to_string(),
    };
    match requested {
        None => (format!("buffer {shown} (default)"), false),
        Some(asked) if got == 0 || got == asked => (format!("buffer {asked}"), false),
        Some(asked) => (format!("buffer {shown} (asked {asked})"), true),
    }
}

pub(super) fn fps_style(fps: usize, config: &TuiConfig) -> Style {
    match fps {
        fps if (fps as f32) < config.fps.danger => Style::new().fg(Color::Red),
        fps if (fps as f32) < config.fps.warn => Style::new().fg(Color::Yellow),
        _ => Style::new(),
    }
}

/// The status counter a fault is counted in.
pub(super) fn counter(fault: Fault) -> &'static str {
    match fault {
        Fault::OutputAudio(_) | Fault::InputAudio(_) | Fault::Underrun { .. } => "errors",
        Fault::Overrun { .. } => "overruns",
        Fault::Dropped => "dropped",
        Fault::OutputAudioTeeDropped { .. } | Fault::InputAudioTeeDropped { .. } => "tee dropped",
        Fault::InputKeyboard(_) => "input errors",
        // no counter of its own on the status line
        Fault::TimingDropped { .. } => "timing dropped",
    }
}

/// The one status line: fault counters, the latest fault beside its own,
/// the buffer, the view's rate, and the MIDI ports. An unplugged device or
/// a stalled callback otherwise looks like a quiet synth, so each counter
/// takes colour once it moves.
pub(super) fn status(
    snap: &Snapshot,
    fault: Option<Fault>,
    requested: Option<u32>,
    fps: usize,
    midi: &str,
    config: &TuiConfig,
) -> Line<'static> {
    let count = |name: &str, n: u64, colour: Color| {
        let style = match n {
            0 => Style::new(),
            _ => Style::new().fg(colour),
        };
        let text = match fault {
            Some(fault) if counter(fault) == name => format!("{name} {n} (last: {fault})  "),
            _ => format!("{name} {n}  "),
        };
        Span::styled(text, style)
    };
    let (buffer, differs) = buffer(requested, snap.buffer_frames);
    let buffer_style = match differs {
        true => Style::new().fg(Color::Yellow),
        false => Style::new(),
    };
    Line::from(vec![
        count("errors", snap.errors, Color::Red),
        count("stalls", snap.stalls, Color::Red),
        count("overruns", snap.overruns + snap.input_overruns, Color::Red),
        count("dropped", snap.dropped, Color::Yellow),
        count(
            "tee dropped",
            snap.output_tee_dropped + snap.input_audio_tee_dropped,
            Color::Yellow,
        ),
        count("input errors", snap.input_errors, Color::Yellow),
        Span::styled(buffer, buffer_style),
        Span::styled(format!("  view {fps} fps"), fps_style(fps, config)),
        Span::raw(match midi {
            "" => String::new(),
            midi => format!("  {midi}"),
        }),
    ])
}

pub(super) fn draw(frame: &mut Frame, view: &View) {
    let View {
        wave,
        source,
        transform,
        sample_rate,
        keymap,
        glance,
        snap,
        fault,
        peak,
        heard,
        activity,
        freqs,
        gating,
        floor_db,
        latency,
        fps,
        requested,
        config,
        notice,
        midi,
        log,
        look,
        log_at,
        instruments,
        picker_at,
    } = *view;

    let footer = [
        ("quit", &keymap.quit),
        ("quit now", &keymap.quit_now),
        ("help", &keymap.help),
    ]
    .into_iter()
    .filter_map(|(what, keys)| Some(format!("({}) {what}", label(*keys.first()?))))
    .collect::<Vec<_>>()
    .join(" | ");

    // stats is sized to exactly what it draws: the taller of the meters and
    // the latency table, and its own borders. input takes what is left, so
    // the graphs stay put while the window grows.
    let log_rows = config.log_rows + 1;
    let [input_area, stats_area, footer_area] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(STATS_ROWS + log_rows + 2),
        Constraint::Length(3),
    ])
    .spacing(Spacing::Overlap(1))
    .areas(frame.area());

    // input is sized to its table and the picker to its names; the section
    // beside them takes the rest, so widening the window grows that one
    let widest = instruments.iter().map(|name| name.chars().count()).max();
    let picker_width = (widest.unwrap_or(0) + PICKER_MARGIN) as u16;
    let [input_area, picker_area, scope_area] = Layout::horizontal([
        Constraint::Length(INPUT_WIDTH),
        Constraint::Length(picker_width),
        Constraint::Min(0),
    ])
    .spacing(Spacing::Overlap(1))
    .areas(input_area);

    let height = config.spectrum_height.round() as u16;
    let [scope_area, spectrum_area] = Layout::vertical([
        Constraint::Percentage(100 - height),
        Constraint::Percentage(height),
    ])
    .spacing(Spacing::Overlap(1))
    .areas(scope_area);

    let scope_block = pane().title(format!(" scope: {source} "));
    let scope_inner = scope_block.inner(scope_area);
    frame.render_widget(scope_block, scope_area);
    frame.render_widget(Oscilloscope { wave }, scope_inner);

    let spectrum = Spectrum {
        amplitudes: transform.amplitudes(),
        size: transform.size(),
        sample_rate,
        floor_db: config.spectrum_floor_db,
    };
    let (low, high) = spectrum.axis();
    let spectrum_block = pane()
        .title(format!(" spectrum: {source} "))
        .title_bottom(Line::from(format!(" {low} ")).left_aligned())
        .title_bottom(Line::from(format!(" {high} ")).right_aligned());
    let spectrum_inner = spectrum_block.inner(spectrum_area);
    frame.render_widget(spectrum_block, spectrum_area);
    frame.render_widget(spectrum, spectrum_inner);

    let input_block = pane().title(" input ");
    let input_inner = input_block.inner(input_area);
    frame.render_widget(input_block, input_area);
    frame.render_widget(state(keymap, glance, freqs, gating), input_inner);
    let picker_block = pane().title(" instrument ");
    let picker_inner = picker_block.inner(picker_area);
    frame.render_widget(picker_block, picker_area);
    frame.render_stateful_widget(
        picker(instruments, &glance.picker, glance.focus),
        picker_inner,
        &mut picker_state(&glance.picker, picker_inner.height),
    );
    picker_at.set(picker_area);
    // bound so its inner area can be split: the gauges and the sparkline sit
    // inside one border rather than carrying one each
    let stats_block = pane().title(" stats ");
    let stats_inner = stats_block.inner(stats_area);
    frame.render_widget(stats_block, stats_area);

    // latency, then graph, then input.audio, then output.audio, then cpu,
    // then status at the very bottom: region order is what stacks them, not
    // the order the widgets are rendered in
    let [latency_area, clip_area, heard_area, peak_area, load_area, status_area, log_area] =
        Layout::vertical([
            Constraint::Length(LATENCY_ROWS),
            Constraint::Length(SPARK_ROWS),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(log_rows),
        ])
        .areas(stats_inner);
    let scale = Scale {
        floor_ms: config.latency_floor_ms,
        ceil_ms: config.latency_ceil_ms,
    };
    latency_rows(frame, latency_area, latency, scale);
    log_section(frame, stats_area, log_area, log, look);
    log_at.set(Rect {
        x: stats_area.x,
        width: stats_area.width,
        ..log_area
    });
    frame.render_widget(
        status(snap, fault, requested, fps, midi, config),
        status_area,
    );

    frame.render_widget(
        Sparkline::default()
            // height is the level, colour is whether that frame clipped:
            // one encoding, because clipping is a property of a loud frame
            .data(activity.history().map(|(level, clipped)| {
                let colour = if clipped { Color::Red } else { Color::Green };
                SparklineBar::from(level).style(Style::new().fg(colour))
            }))
            // absolute heights, so a quiet passage is not drawn as tall as
            // a loud one by scaling to whatever is in the window
            .max(meter::STEPS)
            // index 0 is the newest sample, so it belongs at the right
            // edge; this also drops the oldest when the row is narrow
            .direction(RenderDirection::RightToLeft)
            // a zero bar is a space, so without a background a silent
            // stream draws nothing at all. bg paints every rendered cell,
            // which turns the row into a track the bars sit in.
            .style(Style::new().bg(Color::DarkGray)),
        clip_area,
    );

    // the app name rides the frame's bottom edge, since the panes tile the
    // whole area and there is no wrapping block left to carry it
    frame.render_widget(
        Paragraph::new(Line::from(footer))
            .right_aligned()
            .block(pane()),
        footer_area,
    );
    if let Some(notice) = notice {
        frame.render_widget(
            Paragraph::new(Line::from(notice).style(Style::new().fg(Color::Yellow))),
            pane().inner(footer_area),
        );
    }
    // load's full scale is the deadline itself, so a healthy stream reads
    // nearly empty; that space is the headroom polyphony gets to spend.
    frame.render_widget(
        bar(
            format!("cpu {:>6.1}%", snap.load * 100.0),
            snap.load,
            0.5,
            0.9,
        ),
        load_area,
    );
    // peak is logarithmic, so the thresholds are dB, placed on whatever
    // floor the scale has
    let at = |db: f32| meter::scale(10f32.powf(db / 20.0), floor_db);
    let level = |name, meter: Option<&Meter>| {
        bar(
            level_label(name, meter, floor_db),
            meter.map_or(0.0, Meter::level),
            at(-12.0),
            at(-0.6),
        )
    };
    frame.render_widget(level("input.audio", heard), heard_area);
    frame.render_widget(level("output.audio", Some(peak)), peak_area);

    // drawn after the spark, so these land on top of it. the left end is
    // the oldest history, which is the cheapest part of the row to cover:
    // Sparkline has no read-through-the-label trick, so the cells under
    // text are overwritten rather than composited.
    let [peak_row, clip_row] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(clip_area);
    let over = Style::new().bg(Color::DarkGray);
    frame.render_widget(
        // the newest bar, not the ballistic meter, so the number describes
        // the bar it sits next to rather than the gauge above
        Line::from(format!(
            " peak {} dB ",
            meter::db_label(meter::scale(snap.peak, floor_db), floor_db)
        ))
        .style(over),
        peak_row,
    );
    frame.render_widget(
        Line::from(format!(" clipped {} ", activity.clipped())).style(over),
        clip_row,
    );

    // last, so it lands on top of everything already drawn
    if glance.help {
        popup(frame, " keymap ", help(keymap), " any key closes ");
    }
    if glance.asking {
        popup(frame, " quit ", vec![Line::from("quit? (y/n)")], "");
    }
}

/// A bordered section.
///
/// `Spacing::Overlap(1)` makes neighbouring areas share the cell their
/// borders land on, and `MergeStrategy::Exact` resolves whatever lands there
/// into the right junction. Every pane keeps all four sides, so the panes
/// tile the whole frame and their outer edges *are* the frame: there is no
/// wrapping block, whose title would collide with input's on the shared top
/// row. Paired here so a new pane cannot forget the strategy.
pub(super) fn pane() -> Block<'static> {
    Block::bordered().merge_borders(MergeStrategy::Exact)
}

/// `lines` in a box over the top of whatever is behind it, sized to them
/// and no larger than the frame.
pub(super) fn popup(frame: &mut Frame, title: &str, lines: Vec<Line>, bottom: &str) {
    let widest = lines.iter().map(Line::width).max().unwrap_or(0);
    // two borders and two cells of padding
    let width = widest.max(title.len()).max(bottom.len()) as u16 + 4;
    let height = lines.len() as u16 + 2;

    let [area] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(frame.area());
    let [area] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(area);

    shadow(frame, area);
    // without Clear the cells the text does not write would still show what
    // is underneath, since ratatui only diffs what a widget touches
    frame.render_widget(Clear, area);

    // Block::render paints its style across the whole area first, so one
    // style covers the fill, the border and the titles, and the text
    // inherits it
    let block = pane()
        .style(Style::new().fg(POPUP_INK).bg(POPUP_FILL))
        .padding(Padding::horizontal(1))
        .title(Line::from(title).style(Style::new().add_modifier(Modifier::BOLD)))
        .title_bottom(bottom);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// Darken the band one cell down and right of `area`, keeping the symbols
/// already there so it reads as a shadow rather than a black rectangle.
pub(super) fn shadow(frame: &mut Frame, area: Rect) {
    let dim = Style::new().fg(Color::DarkGray).bg(Color::Black);
    let buffer = frame.buffer_mut();
    for y in area.top() + 1..area.bottom() + 1 {
        for x in area.left() + 1..area.right() + 1 {
            // the rest of the offset box is about to be covered anyway
            if x < area.right() && y < area.bottom() {
                continue;
            }
            if let Some(cell) = buffer.cell_mut((x, y)) {
                cell.set_style(dim);
            }
        }
    }
}

/// Read the bindings off the resolved keymap, so this screen cannot drift
/// from what the keys actually do.
pub(super) fn help(keymap: &Keymap) -> Vec<Line<'static>> {
    let keys = |keys: &[Key]| match keys {
        [] => "—".to_string(),
        keys => keys
            .iter()
            .map(|&key| label(key))
            .collect::<Vec<_>>()
            .join(" or "),
    };
    let controls = [
        ("octave up", keys(&keymap.octave_up)),
        ("octave down", keys(&keymap.octave_down)),
        ("silence", keys(&keymap.stop)),
        ("scope source", keys(&keymap.scope)),
        ("scroll up", keys(&keymap.scroll_up)),
        ("scroll down", keys(&keymap.scroll_down)),
        ("page up", keys(&keymap.page_up)),
        ("page down", keys(&keymap.page_down)),
        ("scroll to top", keys(&keymap.scroll_top)),
        ("scroll to end", keys(&keymap.scroll_end)),
        ("pick", keys(&keymap.pick)),
        ("help", keys(&keymap.help)),
        ("quit", keys(&keymap.quit)),
        ("quit now", keys(&keymap.quit_now)),
    ];
    let width = controls
        .iter()
        .map(|(what, _)| what.len())
        .max()
        .unwrap_or(0);
    controls
        .iter()
        .map(|(what, keys)| Line::from(format!("{what:<width$}  {keys}")))
        .collect()
}

/// Live input state as a centred table.
///
/// Colour carries meaning rather than decoration: the label column is dim so
/// the values read first, a sounding note is green, a shifted octave is cyan
/// because it is modal state that is easy to forget, and `fixed` gating is
/// yellow because it means the terminal will not report key release, so note
/// length is not the player's choice.
pub(super) fn state(
    keymap: &Keymap,
    glance: &Glance,
    freqs: &Freqs,
    gating: Gating,
) -> Table<'static> {
    let dim = Style::new().fg(Color::DarkGray);

    let note = match glance.sounding {
        // the scene's tuning defines frequency
        Some(note) => {
            let hz = freqs.hz(note).unwrap_or(0.0);
            (
                format!("{} ({hz:.1} Hz)", name(note)),
                Style::new().fg(Color::Green),
            )
        }
        None => ("—".to_string(), dim),
    };

    let (octave, at_start) = glance.octave;
    let (low, high) = glance.reach;
    let octave = (
        format!("{octave:+}  ({low:+}..{high:+})"),
        // dim at the start, so the row lights up only once it has moved
        if at_start {
            dim
        } else {
            Style::new().fg(Color::Cyan)
        },
    );

    let gating = match gating {
        Gating::Held => ("gated".to_string(), dim),
        Gating::Fixed => (
            format!("{}ms", keymap.gate.as_millis()),
            Style::new().fg(Color::Yellow),
        ),
    };

    let char = match glance.last_key {
        Some(ch) => (ch.to_string(), Style::new().fg(Color::Reset)),
        None => ("—".to_string(), dim),
    };

    let layout = match keymap.name.as_deref() {
        Some(name) => (name.to_string(), Style::new().fg(Color::Reset)),
        // a scene supplying its own notes without a name
        None => ("custom".to_string(), dim),
    };

    let rows = [
        ("note", note),
        ("char", char),
        ("octave", octave),
        ("gating", gating),
        ("layout", layout),
    ];
    // fixed rather than measured, so the table's width matches the pane's
    // and neither drifts when a row is added
    Table::new(
        rows.into_iter().map(|(label, (value, style))| {
            Row::new([Cell::from(label).style(dim), Cell::from(value).style(style)])
        }),
        [
            Constraint::Length(LABEL_WIDTH),
            Constraint::Length(VALUE_WIDTH),
        ],
    )
    .column_spacing(COLUMN_GAP)
}

pub(super) fn name(note: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!("{}{}", NAMES[(note % 12) as usize], note as i32 / 12 - 1)
}
