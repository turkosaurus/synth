# input

Key presses and MIDI messages to note events. A layout is Lua's, checked into a `Keymap` by [`script/keymap.rs`](../script/keymap.rs); this module reads keys against it, translated by the view from its own library, and hands each `Event` back to the session, which pushes it into the ring the audio callback reads.

Keys are read on their own thread, never between redraws: the TUI lends the session's `Input` (model and ring producer) to an input thread that pushes each `Event` as soon as its key is read, and sends the draw loop a copied `Glance` of what changed. MIDI's callback thread owns its own ring the same way, so neither input waits on the other.

| file | purpose |
| --- | --- |
| [`keyboard.rs`](./keyboard.rs) | `Keyboard`: key to `Event`, octave shift, control keys, gating |
| [`midi.rs`](./midi.rs) | the only place `midir` appears: port choice, and note on and off to `Event` by channel |

```mermaid
flowchart LR
    layout["synth.input.keyboard (Lua)"] --> keymap[script::keymap] --> Keymap
    key[terminal key] --> thread[input thread] -- Stroke --> session --> Keyboard
    Keymap --> Keyboard
    Keyboard -- Event --> session -- Cmd --> ring[(rtrb ring)] --> audio
    Keyboard -- Outcome --> session
```

## layouts

[`lua/input/keyboard.lua`](../../lua/input/keyboard.lua) ships `qwerty`, `qwertz`, `azerty`, `dvorak` and `colemak`. Each lines its rows up on the same physical keys, so one position plays the same note in every layout, and each brings its own octave and help keys so none of them takes a note key. A keyboard may replace those keys, as [`custom/keyboards/example.lua`](../../lua/custom/keyboards/example.lua) shows.

## gating

How a note ends depends on whether the terminal reports key release. `synth doctor` says which mode it found.

| mode | when | note ends |
| --- | --- | --- |
| `Held` | release reported: Windows, or a terminal with the kitty keyboard protocol | on release |
| `Fixed` | no release reported | after `gate` ms; a press within `autorepeat_threshold` ms of the key's last press is OS autorepeat and ignored, so a held key sounds once, then once more at the OS repeat delay |

## midi

[`lua/input/midi.lua`](../../lua/input/midi.lua) sets a patch's `input.midi`; a patch without one gets its defaults.

| option | default | meaning |
| --- | --- | --- |
| `port` | `"auto"` | `"auto"` opens the first port that is not a system pass-through such as Linux's `Midi Through`; any other text opens the first port whose name holds it |
| `channels` | `{ 1, 2, …, 16 }` | channel to instrument; channel N plays instrument N, and a channel left out or past the patch's instruments plays nothing |

No matching port is not an error: the status line says `midi: no port` and the keyboard plays on. Note on, note off, and note on at velocity 0 play, at the controller's velocity; active sensing and every other message are ignored. Each message is stamped as it arrives, and its time to the ring shows as the `midi` latency row, apart from the keyboard's `input`.
