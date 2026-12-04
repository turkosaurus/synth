# src

| module | purpose |
| --- | --- |
| [`main.rs`](./main.rs) | CLI: parses a command and dispatches it |
| [`script`](./script) | Lua in, `spec` out |
| [`spec`](./spec) | plain data every module shares; names nothing else in the crate |
| [`audio`](./audio) | the realtime path: render and device |
| [`input`](./input) | character keyboard and MIDI to note events |
| [`session.rs`](./session.rs) | model, msg, and cmd for a live view; wires device, patch, and ring; `source.rs`: the frame sources a view reads, and their newest samples |
| [`view`](./view) | tui, reports, prompts |
| [`approx.rs`](./approx.rs) | `core` stand-ins for std float functions, shared by `audio/fx` and the view's widgets |
| [`terminal.rs`](./terminal.rs) | raw mode and key release detection |
| [`install.rs`](./install.rs) | `install`, `uninstall` |
| [`update.rs`](./update.rs) | `update` from GitHub releases |
| [`log.rs`](./log.rs) | `$XDG_STATE_HOME/synth/log.jsonl`, appended each session and trimmed at start; the live log at `$XDG_RUNTIME_DIR/synth/log.sock`; following either for `log` |
| [`release.rs`](./release.rs) | build identity for `--version` |

```mermaid
flowchart LR
    subgraph patch [patch commands]
        doctor([doctor])
        check([check])
        config([config])
        custom([custom])
        play([play])
        tui([tui])
        log_cmd([log])
    end
    subgraph binary [binary commands]
        install_cmd([install])
        uninstall([uninstall])
        update_cmd([update])
        version([version])
    end
    patch --> script & view
    doctor & tui --> terminal
    play --> audio
    tui --> session --> script & audio & input
    log_cmd --> log & view
    install_cmd & uninstall --> install
    update_cmd --> update --> install & release
    version --> release
```

`mlua` stays in `script`, `cpal` in `audio/device.rs`, `crossterm` in `view` and `terminal.rs`, `midir` in `input/midi.rs`, and `spec` depends on nothing else in the crate; [`test:separation`](../mise-tasks/test/separation) checks it.
