use super::draw::{buffer, fps_style, help, pane, popup, status};
use super::keys::{code, key};
use super::log_pane::{log_tail, log_title};
use super::picker::{first, picker, picker_state};
use super::*;
use crate::view::log::{padded, COLUMN};

#[test]
fn every_key_survives_the_terminal_and_back() {
    let keys = [
        Key::Char('a'),
        Key::Backspace,
        Key::Delete,
        Key::Enter,
        Key::Tab,
        Key::Esc,
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Home,
        Key::End,
        Key::PageUp,
        Key::PageDown,
    ];
    for k in keys {
        assert_eq!(key(code(k)), Some(k));
    }
}

#[test]
fn an_unset_buffer_reads_as_the_default() {
    assert_eq!(buffer(None, 256), ("buffer 256 (default)".into(), false));
    assert_eq!(buffer(None, 0), ("buffer — (default)".into(), false));
}

#[test]
fn a_buffer_given_as_asked_shows_once() {
    assert_eq!(buffer(Some(256), 256), ("buffer 256".into(), false));
    assert_eq!(buffer(Some(256), 0), ("buffer 256".into(), false));
}

#[test]
fn a_buffer_other_than_asked_names_both_and_warns() {
    assert_eq!(
        buffer(Some(128), 512),
        ("buffer 512 (asked 128)".into(), true)
    );
}

#[test]
fn a_slow_view_warns_then_turns_red() {
    let config = crate::script::config_defaults().tui;
    let style = |fps| fps_style(fps, &config);
    assert_eq!(style(60), Style::new());
    assert_eq!(style(30), Style::new());
    assert_eq!(style(29), Style::new().fg(Color::Yellow));
    assert_eq!(style(24), Style::new().fg(Color::Yellow));
    assert_eq!(style(23), Style::new().fg(Color::Red));
}

/// Hands out each scripted result in turn, then fails.
struct Script(Vec<anyhow::Result<Vec<Read>>>);

impl Source for Script {
    fn reads(&mut self, _: Duration, out: &mut Vec<(Read, Instant)>) -> anyhow::Result<()> {
        if self.0.is_empty() {
            anyhow::bail!("script ran out");
        }
        let reads = self.0.remove(0)?;
        out.extend(reads.into_iter().map(|read| (read, Instant::now())));
        Ok(())
    }
}

fn reads(script: Script) -> anyhow::Result<()> {
    scrolled(script, &Area::default()).0
}

/// What the read loop made of `script` with the log section at `log_at`,
/// and how far it asked the log to scroll.
fn scrolled(script: Script, log_at: &Area) -> (anyhow::Result<()>, i64) {
    let (read, glance, _) = played(script, log_at, &Area::default());
    (read, glance.scroll.lines)
}

/// What the read loop made of `script` with the log and picker panes at
/// `log_at` and `picker_at`, and the instrument MIDI then plays.
fn played(
    mut script: Script,
    log_at: &Area,
    picker_at: &Area,
) -> (anyhow::Result<()>, Glance, usize) {
    let mut input = Input::detached(crate::session::tests::model());
    let (tx, _rx) = rtrb::RingBuffer::new(GLANCES);
    let areas = Areas {
        log: log_at,
        picker: picker_at,
    };
    let read = read(
        &mut input,
        &mut script,
        Duration::ZERO,
        &AtomicBool::new(false),
        tx,
        &std::thread::current(),
        areas,
    );
    (read, input.model().glance(), input.picked())
}

#[test]
fn the_latest_fault_shows_beside_its_count() {
    let config = crate::script::config_defaults().tui;
    let snap = Snapshot {
        errors: 1,
        stalls: 1,
        ..Snapshot::default()
    };
    let underrun = Fault::OutputAudio(crate::audio::StreamKind::Underrun);
    let line = status(&snap, Some(underrun), None, 60, "", &config).to_string();
    assert!(
        line.starts_with("errors 1 (last: output.audio: underrun)  stalls 1  overruns 0  "),
        "{line}"
    );
    let line = status(&snap, None, None, 60, "", &config).to_string();
    assert!(
        line.starts_with("errors 1  stalls 1  overruns 0  "),
        "{line}"
    );
}

#[test]
fn tee_drops_and_input_errors_have_counts_that_warn() {
    let config = crate::script::config_defaults().tui;
    let snap = Snapshot {
        output_tee_dropped: 3,
        ..Snapshot::default()
    };
    let tee = Fault::OutputAudioTeeDropped { frames: 3 };
    let line = status(&snap, Some(tee), None, 60, "", &config);
    let span = |name: &str| {
        line.spans
            .iter()
            .find(|span| span.content.starts_with(name))
            .unwrap()
            .clone()
    };
    assert_eq!(
        span("tee dropped").content,
        "tee dropped 3 (last: output.audio tee dropped 3 frames)  "
    );
    assert_eq!(span("tee dropped").style, Style::new().fg(Color::Yellow));
    assert_eq!(span("input errors").content, "input errors 0  ");
    assert_eq!(span("input errors").style, Style::new());
}

#[test]
fn an_input_error_keeps_its_kind() {
    let error = anyhow::Error::from(std::io::Error::from(std::io::ErrorKind::UnexpectedEof))
        .context("reading key");
    assert_eq!(io_kind(&error), std::io::ErrorKind::UnexpectedEof);
    assert_eq!(io_kind(&anyhow::anyhow!("eof")), std::io::ErrorKind::Other);
}

#[test]
fn an_input_error_ends_the_read_loop() {
    let eof = std::io::Error::from(std::io::ErrorKind::UnexpectedEof);
    let script = Script(vec![Ok(vec![]), Err(eof.into())]);
    let err = reads(script).unwrap_err();
    assert_eq!(io_kind(&err), std::io::ErrorKind::UnexpectedEof);
}

#[test]
fn ctrl_c_ends_the_read_loop() {
    let quit = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert!(reads(Script(vec![Ok(vec![Read::Key(quit)])])).is_ok());
}

#[test]
fn the_area_holds_the_log_section_as_drawn() {
    let area = Area::default();
    area.set(Rect::new(3, 20, 40, 5));
    assert!(area.contains(3, 20));
    assert!(area.contains(42, 24));
    assert!(!area.contains(2, 20));
    assert!(!area.contains(43, 24));
    assert!(!area.contains(10, 19));
    assert!(!area.contains(10, 25));
}

#[test]
fn the_wheel_scrolls_the_log_only_over_it() {
    let log_at = Area::default();
    log_at.set(Rect::new(0, 20, 40, 5));
    let wheel = |lines, row| Read::Wheel {
        lines,
        column: 10,
        row,
    };
    let script = Script(vec![Ok(vec![
        wheel(1, 20),
        wheel(1, 24),
        wheel(1, 3),
        wheel(-1, 19),
    ])]);
    let (read, lines) = scrolled(script, &log_at);
    // the script running out ends the loop, as an input error would
    assert!(read.is_err());
    assert_eq!(lines, 2);
}

#[test]
fn a_key_no_binding_names_is_dropped() {
    assert_eq!(stroke(KeyEvent::from(KeyCode::F(1))), None);
}

#[test]
fn a_level_meter_names_a_stream_that_is_not_open() {
    let meter = Meter::new(Duration::ZERO, Duration::from_millis(1));
    assert_eq!(level_label("input.audio", None, -60.0), "input.audio none");
    assert_eq!(
        level_label("input.audio", Some(&meter), -60.0),
        "input.audio    -∞ dB  hold    -∞ dB"
    );
}

#[test]
fn input_audio_tee_drops_count_with_the_outputs() {
    let config = crate::script::config_defaults().tui;
    let snap = Snapshot {
        output_tee_dropped: 1,
        input_audio_tee_dropped: 2,
        ..Snapshot::default()
    };
    let tee = Fault::InputAudioTeeDropped { frames: 2 };
    let line = status(&snap, Some(tee), None, 60, "", &config).to_string();
    assert!(
        line.contains("tee dropped 3 (last: input.audio tee dropped 2 frames)"),
        "{line}"
    );
}

fn keymap() -> Keymap {
    crate::session::tests::model().keyboard.keymap().clone()
}

/// `draw` run on a `width` by `height` terminal, as text.
fn drawn(width: u16, height: u16, draw: impl FnOnce(&mut Frame)) -> String {
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(draw).unwrap();
    let buffer = terminal.backend().buffer();
    buffer
        .content
        .chunks(width as usize)
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn help_lists_the_controls_and_no_notes() {
    let text = drawn(80, 24, |frame| {
        popup(frame, " keymap ", help(&keymap()), "");
    });
    for row in [
        "octave up      =",
        "octave down    —",
        "scope source   tab",
        "scroll up      up",
        "scroll down    down",
        "page up        pageup",
        "page down      pagedown",
        "scroll to top  home",
        "scroll to end  end",
        "pick           enter",
        "help           ?",
        "quit           q",
        "quit now       ctrl-c or ctrl-d",
    ] {
        assert!(text.contains(row), "{row}\n{text}");
    }
    assert!(!text.contains("C4"), "{text}");
}

#[test]
fn help_reads_quit_off_every_shipped_layout() {
    for layout in ["qwerty", "qwertz", "azerty", "dvorak", "colemak"] {
        let scene = crate::script::tests::with_keyboard(&format!(
            "synth.input.keyboard({{ layout = synth.input.keyboard.{layout} }})"
        ))
        .unwrap();
        let lines: Vec<String> = help(&scene.keymap).iter().map(Line::to_string).collect();
        assert!(
            lines.contains(&"quit           ctrl-q".to_string()),
            "{layout}: {lines:?}"
        );
        assert!(
            lines.contains(&"quit now       ctrl-c or ctrl-d".to_string()),
            "{layout}: {lines:?}"
        );
    }
}

#[test]
fn the_quit_prompt_draws() {
    let text = drawn(40, 10, |frame| {
        popup(frame, " quit ", vec![Line::from("quit? (y/n)")], "");
    });
    assert!(text.contains("quit? (y/n)"), "{text}");
}

#[test]
fn the_status_line_says_which_midi_ports_play() {
    let config = crate::script::config_defaults().tui;
    let snap = Snapshot::default();
    let line = status(&snap, None, None, 60, "midi: KeyStep not found", &config).to_string();
    assert!(line.ends_with(" fps  midi: KeyStep not found"), "{line}");
    let line = status(&snap, None, None, 60, "", &config).to_string();
    assert!(line.ends_with(" fps"), "{line}");
}

/// `log` as the bottom of a stats block `width` wide, with `rows` rows.
fn section(log: &Log, width: u16, rows: u16) -> String {
    drawn(width, rows + 3, |frame| {
        let block = frame.area();
        frame.render_widget(pane(), block);
        let inner = pane().inner(block);
        log_section(frame, block, inner, log, &Look::now());
    })
}

fn stamped(severity: Severity, text: &str) -> Event {
    Event {
        severity,
        target: "output.audio".to_string(),
        message: text.to_string(),
        fields: vec![("device".to_string(), "pads".to_string())],
        timestamp: "2026-12-14T03:58:48.805819Z".to_string(),
    }
}

#[test]
fn the_log_section_is_titled_by_a_divider_with_zero_counts() {
    let log = Log::new(2, 100, Severity::Info);
    let text = section(&log, 24, 2);
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        [
            "┌──────────────────────┐",
            "├ log  × 0  ⚠ 0 ───────┤",
            "│                      │",
            "│                      │",
            "└──────────────────────┘",
        ]
    );
}

#[test]
fn the_log_section_tails_its_newest_rows_under_the_counts() {
    let mut log = Log::new(2, 100, Severity::Info);
    for (severity, text) in [
        (Severity::Warn, "bright"),
        (Severity::Info, "device"),
        (Severity::Error, "cannot"),
    ] {
        log.push(stamped(severity, text));
    }
    let text = section(&log, 70, 2);
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        [
            "┌────────────────────────────────────────────────────────────────────┐",
            "├ log  × 1  ⚠ 1 ─────────────────────────────────────────────────────┤",
            "│ 03:58:48.805  INFO output.audio     device           device=pads   │",
            "│ 03:58:48.805 ERROR output.audio     cannot           device=pads   │",
            "└────────────────────────────────────────────────────────────────────┘",
        ]
    );
}

#[test]
fn a_row_is_coloured_as_synth_log_colours_it() {
    let mut log = Log::new(1, 100, Severity::Info);
    log.push(stamped(Severity::Warn, "bright"));
    let row = &log_tail(&log, 1)[0];
    let ink = |span: usize| (row.spans[span].content.as_ref(), row.spans[span].style.fg);
    let grey = Some(Color::from_crossterm(crossterm::style::Color::DarkGrey));
    let yellow = Some(Color::from_crossterm(crossterm::style::Color::Yellow));
    assert_eq!(ink(0), ("03:58:48.805", grey));
    assert_eq!(ink(2), (" WARN", yellow));
    let source = format!(" {}", padded("output.audio"));
    let message = format!(" {}", padded("bright"));
    assert_eq!(ink(3), (source.as_str(), None));
    assert_eq!(ink(4), (message.as_str(), None));
    assert_eq!(ink(6), ("device=", grey));
    assert_eq!(ink(7), ("pads", None));
}

#[test]
fn only_the_top_row_dims_and_keeps_its_colours() {
    let mut log = Log::new(3, 100, Severity::Info);
    for text in ["one", "two", "three"] {
        log.push(stamped(Severity::Warn, text));
    }
    let yellow = Color::from_crossterm(crossterm::style::Color::Yellow);
    // the level, which has a colour of its own
    let levels: Vec<Style> = log_tail(&log, 3)
        .iter()
        .map(|line| line.style.patch(line.spans[2].style))
        .collect();
    assert!(levels[0].add_modifier.contains(Modifier::DIM));
    assert_eq!(levels[0].fg, Some(yellow));
    for level in &levels[1..] {
        assert_eq!(*level, Style::new().fg(yellow));
    }
}

#[test]
fn a_held_view_shows_how_many_newer_events_wait() {
    let mut log = Log::new(2, 100, Severity::Info);
    for text in ["one", "two", "three", "four"] {
        log.push(stamped(Severity::Warn, text));
    }
    log.scroll(1);
    log.push(stamped(Severity::Info, "five"));
    let text = section(&log, 70, 2);
    assert_eq!(
        text.lines().collect::<Vec<_>>(),
        [
            "┌────────────────────────────────────────────────────────────────────┐",
            "├ log  × 0  ⚠ 4  ↓ 2 newer ──────────────────────────────────────────┤",
            "│ 03:58:48.805  WARN output.audio     two              device=pads   │",
            "│ 03:58:48.805  WARN output.audio     three            device=pads   │",
            "└────────────────────────────────────────────────────────────────────┘",
        ]
    );
    log.follow();
    assert_eq!(log_title(&log, &Look::now()).to_string(), " log  × 0  ⚠ 4 ");
}

#[test]
fn scroll_keys_act_on_the_log_only_under_the_pointer() {
    let log_at = Area::default();
    log_at.set(Rect::new(0, 20, 40, 5));
    let up = Read::Key(KeyEvent::from(KeyCode::Up));
    let at = |row| Read::Pointer { column: 10, row };
    let script = Script(vec![Ok(vec![at(3), up, at(22), up, up, at(3), up])]);
    let (_, lines) = scrolled(script, &log_at);
    assert_eq!(lines, 2);
}

#[test]
fn a_jump_is_taken_before_the_lines_after_it() {
    let mut log = Log::new(2, 100, Severity::Info);
    for text in ["0", "1", "2", "3", "4", "5"] {
        log.push(stamped(Severity::Info, text));
    }
    let seen = Scroll::default();
    let top = Scroll {
        jumps: 1,
        jump: Jump::Top,
        lines: -1,
    };
    scroll_log(&mut log, &seen, &top);
    assert_eq!(log.newer(), 3);
    let end = Scroll {
        jumps: 2,
        jump: Jump::End,
        lines: 1,
    };
    scroll_log(&mut log, &top, &end);
    assert_eq!(log.newer(), 1);
    scroll_log(&mut log, &end, &Scroll { lines: 3, ..end });
    assert_eq!(log.newer(), 3);
}

#[test]
fn scroll_keys_page_the_log_before_any_mouse_event() {
    let log_at = Area::default();
    log_at.set(Rect::new(0, 20, 40, 5));
    let page = Read::Key(KeyEvent::from(KeyCode::PageUp));
    let (_, lines) = scrolled(Script(vec![Ok(vec![page, page])]), &log_at);
    assert_eq!(lines, 8);
}

#[test]
fn a_click_on_an_entry_picks_it_and_one_elsewhere_does_not() {
    let picker_at = Area::default();
    // three rows inside the borders
    picker_at.set(Rect::new(30, 0, 12, 5));
    let click = |column, row| Read::Click { column, row };
    let script = Script(vec![Ok(vec![click(31, 3), click(30, 1), click(31, 0)])]);
    let (_, glance, midi) = played(script, &Area::default(), &picker_at);
    assert_eq!((glance.picker.picked, glance.picker.cursor), (2, 2));
    assert_eq!(midi, 2);
}

#[test]
fn keys_move_the_picker_only_under_the_pointer() {
    let log_at = Area::default();
    log_at.set(Rect::new(0, 20, 40, 5));
    let picker_at = Area::default();
    picker_at.set(Rect::new(30, 0, 12, 5));
    let key = |code| Read::Key(KeyEvent::from(code));
    let at = |column, row| Read::Pointer { column, row };
    let script = Script(vec![Ok(vec![
        key(KeyCode::Down),
        at(31, 2),
        key(KeyCode::Down),
        key(KeyCode::Enter),
        at(10, 22),
        key(KeyCode::Up),
    ])]);
    let (_, glance, midi) = played(script, &log_at, &picker_at);
    assert_eq!((glance.picker.cursor, glance.picker.picked), (1, 1));
    assert_eq!(glance.focus, Focus::Log);
    // the log had the first down and the last up
    assert_eq!(glance.scroll.lines, 0);
    assert_eq!(midi, 1);
}

#[test]
fn the_picker_keeps_its_cursor_in_view() {
    assert_eq!(first(0, 3), 0);
    assert_eq!(first(2, 3), 0);
    assert_eq!(first(4, 3), 2);
}

/// The picker over three instruments, cursor on the last and the middle
/// one picked, drawn two rows tall with `focus`.
fn painted(focus: Focus) -> ratatui::buffer::Buffer {
    use ratatui::widgets::StatefulWidget;
    let names = ["morph", "lead", "sweep"].map(String::from);
    let model = Picker {
        count: 3,
        cursor: 2,
        picked: 1,
    };
    let area = Rect::new(0, 0, 12, 2);
    let mut buffer = ratatui::buffer::Buffer::empty(area);
    let mut state = picker_state(&model, area.height);
    picker(&names, &model, focus).render(area, &mut buffer, &mut state);
    buffer
}

#[test]
fn the_picker_state_is_built_from_the_session() {
    let model = Picker {
        count: 5,
        cursor: 4,
        picked: 0,
    };
    let state = picker_state(&model, 3);
    assert_eq!((state.selected(), state.offset()), (Some(4), 2));
}

#[test]
fn the_picked_row_is_green_and_the_cursor_reversed_only_with_focus() {
    let reversed = |buffer: &ratatui::buffer::Buffer, row| {
        buffer[(2, row)].modifier.contains(Modifier::REVERSED)
    };
    let focused = painted(Focus::Picker);
    // the first row shown is the picked one, the second the cursor's
    assert_eq!(focused[(2, 0)].fg, Color::Green);
    assert_eq!(focused[(2, 1)].fg, Color::Reset);
    assert!(!reversed(&focused, 0));
    assert!(reversed(&focused, 1));
    let unfocused = painted(Focus::Log);
    assert_eq!(unfocused[(2, 0)].fg, Color::Green);
    assert!(!reversed(&unfocused, 1));
}

#[test]
fn the_target_column_has_a_fixed_width() {
    let mut log = Log::new(2, 100, Severity::Info);
    let mut home = stamped(Severity::Info, "written");
    home.target = "home".to_string();
    log.push(home);
    log.push(stamped(Severity::Warn, "stalled"));
    let rows: Vec<String> = log_tail(&log, 2)
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect()
        })
        .collect();
    // time, level, then the source and message columns, each after a space
    let fields = "03:58:48.805  INFO".len() + 2 * (COLUMN + 1) + 1;
    assert_eq!(rows[0].find("device="), Some(fields));
    assert_eq!(rows[1].find("device="), Some(fields));
}
