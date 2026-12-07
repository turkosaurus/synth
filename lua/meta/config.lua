---@meta
-- The fields of config.lua, for the language server. synth rewrites this file.

---@class synth.ConfigBudget
---@field warn? number where a reading turns yellow
---@field danger? number where it turns red

---@class synth.ConfigLatency
---@field window? number ms of readings each row keeps
---@field records? integer timing records queued for the view, allocated once at start
---@field floor? number ms, left end of the scale
---@field ceil? number ms, right end of the scale
---@field input? synth.ConfigBudget ms, key read until pushed
---@field render? synth.ConfigBudget ms, pushed until the callback applied it
---@field output? synth.ConfigBudget ms, the driver's playback - callback
---@field total? synth.ConfigBudget ms, input + render + output per key

---@class synth.ConfigSource
---@field stream? string the stream the scope reads at start: "output"
---@field channel? integer the channel it reads at start, from 1 (0: the mix of all)
---@field tee? number ms of each stream its tee holds for the view to drain

---@class synth.ConfigScope
---@field history? number ms of the source kept to find a trigger in
---@field cycles? number cycles of the sounding pitch the window spans

---@class synth.ConfigSpectrum
---@field size? integer samples per transform, a power of two: finer bins, slower to follow
---@field floor? number dB, the quietest level the spectrum shows
---@field height? number percent of the scope pane the spectrum takes

---@class synth.ConfigTui
---@field poll? number ms between redraws and key reads
---@field meter_hold? number ms a peak holds before it falls
---@field meter_fall? number ms to fall across the whole meter
---@field meter_floor? number dB, the quietest level the meter shows
---@field meter_latency? synth.ConfigLatency
---@field meter_fps? synth.ConfigBudget frames per second; the view warns below these
---@field faults? integer faults each thread queues for the view, allocated once at start
---@field source? synth.ConfigSource
---@field scope? synth.ConfigScope
---@field spectrum? synth.ConfigSpectrum

---@class synth.ConfigLog
---@field trim_size_kb? integer KiB; at start, a larger log.jsonl keeps only its newest lines up to this (0: never trim)

---@class synth.Config
---@field version? string the release that last changed this file
---@field buffer_frames? integer audio callback frames (0: system default)
---@field queue? integer buffer size: input -> audio
---@field custom_dir? string custom folder
---@field tui? synth.ConfigTui
---@field log? synth.ConfigLog
