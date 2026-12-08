# custom

Bootstrap for the custom folder. `synth custom` creates the directory with a subdirectory per kind, and writes each kind's `example.lua`, if empty (populated directories are skipped to persist user customizations).

| folder | holds |
| --- | --- |
| [`instruments/`](./instruments) | waveform and envelope |
| [`effects/`](./effects) | filters for the summed output |
| [`keyboards/`](./keyboards) | layout and control keys |
| [`tunings/`](./tunings) | MIDI note to Hz |
| [`patterns/`](./patterns) | steps for a sequence |

`custom_dir` in `config.lua` (`synth config` opens it) defaults to `$XDG_DATA_HOME/synth/custom` (or `%APPDATA%\synth\custom`) when unset or `""`. `synth custom --path` prints it.

## synth

Every file synth runs, scenes, `config.lua`, and the files here, sees `synth` as a global, as Neovim's Lua sees `vim`; no file requires it. Every other global is strict: reading a name nothing defined is an error at its line, and assigning one is an error that says to use `local`.

A file synth plays returns `synth.scene({…})`: the tempo, the sequences it plays (`play`), and the scene's `input`, `tuning`, and `filter`.

## require

`a.b` is `a/b.lua` or `a/b/init.lua`, so `require("instruments.bass")` finds `instruments/bass.lua`. Nothing resolves from the shell's working directory or the system's Lua folders.

Every name, `synth` and `synth.*` included, is looked for in the scene's folder first, so a `synth/wave.lua` beside a scene replaces the built-in for that scene.

```mermaid
flowchart TD
    require["require(name)"] --> song[the scene's folder]
    song -- not found --> builtin{a built-in name?}
    builtin -- yes --> edited{edited copy in synth/?}
    edited -- yes --> copy[the copy]
    edited -- no --> embedded[the built-in]
    builtin -- no --> custom[the custom folder]
    custom -- not found --> error[error naming every file tried]
```

## built-in copies

`synth custom` also writes a copy of each built-in module into `synth/`: `synth.wave` is `synth/wave.lua`, and `synth` is `synth/init.lua`. Edit a copy and it loads in place of the built-in.

`synth/.base.sha256` records the built-in each copy was written from, in `sha256sum`'s format, so `sha256sum -c .base.sha256` in `synth/` lists the copies you edited. A copy still matching its base is not used, so a newer built-in reaches you. `synth doctor` shows where each one stands.

```mermaid
stateDiagram-v2
    [*] --> unedited: synth custom
    unedited --> unedited: update refreshes the copy
    unedited --> edited: you edit the copy
    edited --> behind: update changes the built-in
    behind --> unedited: y, overwrite
    behind --> edited: n, keep yours
    behind --> behind: d, show the diff
```

- `synth update` runs `synth custom --sync` once copies exist, which refreshes unedited copies and asks about each copy that is behind.
- The question is asked only at a terminal. Elsewhere the copies that are behind are named and kept.
- Keeping yours records the new built-in as its base, so it is not asked about again until the built-in changes again.
- A copy with no record in `.base.sha256` counts as edited and is kept.

## guides

`synth custom` also writes this `README.md`, an `AGENTS.md` for coding agents, a `.luarc.json` that sets up lua-language-server for LuaJIT, and a `globals.lua` that declares `synth` to it, to the folder's root. They follow the same rules as the built-in copies, with their own `.base.sha256` beside them.
