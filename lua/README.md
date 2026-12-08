# lua

Lua defines not only configuration, but provides functions to the Rust audio engine that define waveforms, slopes, envelopes, the instruments they compose into, and the patterns that may be chained for automated note sequencing.


| file | purpose |
| --- | --- |
| [`synth.lua`](./synth.lua) | the `synth` global every file sees: every module below in one table |
| [`construct.lua`](./construct.lua) | shared `constructor` helper: fields, defaults, stamp (excluded from `synth`) |
| [`slope.lua`](./slope.lua) | envelope curves: shapes from 0 to 1, scaled per stage |
| [`wave.lua`](./wave.lua) | waveform shapes |
| [`osc.lua`](./osc.lua) | the oscillator: one waveform, or several blended by position |
| [`envelope.lua`](./envelope.lua) | envelope generator |
| [`tuning.lua`](./tuning.lua) | tunings: MIDI note to Hz, equal temperament by default |
| [`scene.lua`](./scene.lua) | `synth.scene`: what a file returns; tempo, the sequences it plays, input, tuning, filter |
| [`instrument.lua`](./instrument.lua) | default instrument |
| [`input.lua`](./input.lua) | `synth.input`: every input device, under a scene's `input` field |
| [`input/keyboard.lua`](./input/keyboard.lua) | mapping character keyboards to MIDI |
| [`filter.lua`](./filter.lua) | filters for the summed output |
| [`sequence.lua`](./sequence.lua) | sequencer blocks composed with chains |
| [`default.lua`](./default.lua) | what plays when no file is given |
| [`example.lua`](./example.lua) | test validator and example |
| [`config.lua`](./config.lua) | default system config bootstrapped by `synth config` |
| [`custom/`](./custom) | starters and guides written by `synth custom`; `globals.lua` declares `synth` for lua-language-server |

## terms

| term | type | definition |
| ---  | ---  | ---        |
| cycle | `[]f32` | one wavetable waveform, baked `TABLE_SIZE` points long; `waveforms` gives one cycle each |
| `repeats` | | what a sequence does: its note events play again; a clip loops instead |
