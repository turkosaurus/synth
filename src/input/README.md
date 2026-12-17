# input

Key presses to note events on the instrument the TUI's picker has picked; every input, MIDI too, plays that one. A layout is Lua's, checked into a `Keymap` by [`script/keymap.rs`](../script/keymap.rs); this module reads keys against it, translated by the view from its own library, and hands each `Event` back to the session, which pushes it into the ring the audio callback reads.

Keys are read on their own thread, never between redraws: the TUI lends the session's `Input` (model and ring producer) to an input thread that pushes each `Event` as soon as its key is read, and sends the draw loop a copied `Glance` of what changed. Each MIDI device's callback thread owns its own ring the same way, so no input waits on another.

| file | purpose |
| --- | --- |
| [`keyboard.rs`](./keyboard.rs) | `input.keyboard`, `Keyboard`: key to `Event`, octave shift, control keys, gating |
| [`midi.rs`](./midi.rs) | `input.midi`, the only place `midir` appears: device to port, note on and off to `Event` by channel |
| [`audio.rs`](./audio.rs) | `input.audio`: hardware device input |
| [`events.rs`](./events.rs) | what `input.keyboard` and `input.midi` log |

```mermaid
flowchart LR
    layout["synth.input.keyboard (Lua)"] --> keymap[script::keymap] --> Keymap
    key[terminal key] --> thread[input thread] -- Stroke --> session --> Keyboard
    Keymap --> Keyboard
    Keyboard -- Event --> session -- Cmd --> ring[(rtrb ring)] --> audio
    Keyboard -- Outcome --> session
```

## layouts

[`lua/stock/keyboard/`](../../lua/stock/keyboard) ships `qwerty`, `qwertz`, `azerty`, `dvorak` and `colemak`. Each lines its rows up on the same physical keys, so one position plays the same note in every layout, and each brings its own octave and help keys so none of them takes a note key. A keyboard may replace those keys.

## gating

How a note ends depends on whether the terminal reports key release. `synth doctor` says which mode it found.

| mode | when | note ends |
| --- | --- | --- |
| `Held` | release reported: Windows, or a terminal with the kitty keyboard protocol | on release |
| `Fixed` | no release reported | after `gate` ms; a press within `autorepeat_threshold` ms of the key's last press is OS autorepeat and ignored, so a held key sounds once, then once more at the OS repeat delay |

## picker

`synth tui` bakes the scene's instruments and every file in `instrument/` at launch, and lists them in the picker. It starts on the keyboard's instrument, else the first MIDI input's. With the pointer over the picker, the scroll keys move its cursor and `pick` (`enter`) plays the one under it; a click picks too. The last instrument's notes release. MIDI ports read the pick from an atomic index, without locking.

## midi

[`lua/input/midi.lua`](../../lua/input/midi.lua) builds an input; a scene lists it in `input` and wires it with `:connect`.

```lua
local pads = synth.input.midi({ channel = 10 }) -- device defaults to synth.input.midi.device.auto
pads:connect(drums)
```

| option | default | meaning |
| --- | --- | --- |
| `device` | `synth.input.midi.device.auto` | `auto` opens every port that is not a system pass-through (Linux's `Midi Through`, macOS's `IAC Driver` and `Network Session`); `synth.input.midi.device({ name = "…" })` opens every port whose name holds that name |
| `channel` | every channel | 1 to 16 |

A device opens every port it has, once however many inputs name it, and each port has its own buffer ring into the audio callback. A missing device is not an error: the other inputs play on. A missing named device shows `midi: {device} not found` on the status line; a missing `auto` shows nothing, so the default scene, which lists an `auto` input beside the keyboard, is quiet without a controller. A found device shows `midi {device}`, or `midi {n} ports` when `auto` opens more than one. `synth doctor` lists every port, marking pass-throughs and the ports `auto` opens. Note on, note off, and note on at velocity 0 play, at the controller's velocity; active sensing and every other message are ignored. Each message is stamped as it arrives, and its time to the ring shows as the `midi` latency row, apart from the keyboard's `input`.
