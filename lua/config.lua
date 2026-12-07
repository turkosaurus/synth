-- Optional settings for this machine, evaluated when program starts.
-- Uncomment a line to change it; a commented line shows the default.
---@type synth.Config
return {
	version = "0.18.0", -- the release that last changed this file
	-- buffer_frames = 0, -- audio callback frames (0: system default)
	-- queue = 256, -- buffer size: input -> audio
	-- custom_dir = [[{default}]], -- custom folder
	tui = {
		-- poll = 16, -- ms between redraws and key reads
		-- meter_hold = 560, -- ms a peak holds before it falls
		-- meter_fall = 280, -- ms to fall across the whole meter
		-- meter_floor = -60, -- dB, the quietest level the meter shows
		meter_latency = {
			-- window = 5000, -- ms of readings each row keeps
			-- records = 1024, -- timing records queued for the view, allocated once at start
			-- floor = 0.01, -- ms, left end of the scale
			-- ceil = 100, -- ms, right end of the scale
			input = { -- ms, key read until pushed
				-- warn = 1, -- where a reading turns yellow
				-- danger = 5, -- where it turns red
			},
			render = { -- ms, pushed until the callback applied it
				-- warn = 5, -- where a reading turns yellow
				-- danger = 10, -- where it turns red
			},
			output = { -- ms, the driver's playback - callback
				-- warn = 10, -- where a reading turns yellow
				-- danger = 20, -- where it turns red
			},
			total = { -- ms, input + render + output per key
				-- warn = 10, -- where a reading turns yellow
				-- danger = 20, -- where it turns red
			},
		},
		meter_fps = { -- frames per second; the view warns below these
			-- warn = 30, -- where a reading turns yellow
			-- danger = 24, -- where it turns red
		},
		-- faults = 64, -- faults each thread queues for the view, allocated once at start
		source = {
			-- stream = "output", -- the stream the scope reads at start: "output"
			-- channel = 0, -- the channel it reads at start, from 1 (0: the mix of all)
			-- tee = 100, -- ms of each stream its tee holds for the view to drain
		},
		scope = {
			-- history = 250, -- ms of the source kept to find a trigger in
			-- cycles = 2, -- cycles of the sounding pitch the window spans
		},
		spectrum = {
			-- size = 4096, -- samples per transform, a power of two: finer bins, slower to follow
			-- floor = -60, -- dB, the quietest level the spectrum shows
			-- height = 50, -- percent of the scope pane the spectrum takes
		},
	},
	log = {
		-- trim_size_kb = 1024, -- KiB; at start, a larger log.jsonl keeps only its newest lines up to this (0: never trim)
	},
}
