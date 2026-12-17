-- Every settings.lua option, in the order `synth edit settings` writes them.
-- A setting is { key, default, type, comment }; a table of settings is
-- { key, { ...settings }, comment = ... }, whose LuaLS class is named for
-- its path: `tui.source` is synth.ConfigTuiSource. A setting with
-- `code = true` holds its default as Lua source, for a function.
return {
	{ "version", "0.37.0", "string", "the release that last changed this file" },
	{
		"buffer",
		{
			{ "size", 0, "integer", "frames per callback, for output and input (0: system default)" },
			{ "fixed", false, "boolean", "true: never change size, even when failing; false: auto size-up" },
			{ "max", 1024, "integer", "frames, the largest size fallback may step to" },
			{
				"fallback",
				"function(n) return 2 * n end",
				"fun(n: integer): integer",
				"the size to try after two failures at n",
				code = true,
			},
		},
		comment = "audio callback size",
	},
	{ "queue", 256, "integer", "events queued from input.* for the audio thread" },
	{
		"instruments_warn",
		1024,
		"integer",
		"warn when a scene builds more instruments than this (e.g. built inside a loop)",
	},
	{
		"editor",
		"",
		"string",
		'editor after VISUAL and EDITOR ("": code --wait in VS Code, notepad on Windows, else vi)',
	},
	{
		"index_poll",
		1000,
		"number",
		"ms between looks for added, renamed, or deleted files in SYNTH_HOME while edit or tui runs",
	},
	{
		"input",
		{
			{
				"audio",
				{
					{
						"channel",
						0,
						"integer",
						"which device input channel the input.audio meter shows (1-indexed, 0: loudest)",
					},
				},
				comment = "hardware device input",
			},
		},
		comment = "inputs",
	},
	{
		"watchdog",
		{
			{ "threshold_ms", 200, "number", "silence in ms that counts as a stall" },
			{ "threshold_buffers", 8, "integer", "the same counted in buffers" },
			{
				"strict",
				false,
				"boolean",
				"true: a stall at the lesser of the two; false: at the greater",
			},
			{ "retry_ms", 500, "number", "ms between reopen attempts" },
		},
		comment = "reopens a stream whose callback stops without an error",
	},
	{
		"tui",
		{
			{ "poll", 16, "number", "ms between redraws and key reads" },
			{ "meter_hold", 560, "number", "ms a peak holds before it falls" },
			{ "meter_fall", 280, "number", "ms to fall across the whole meter" },
			{ "meter_floor", -60, "number", "dB, the quietest level the meter shows" },
			{
				"meter_latency",
				{
					{ "window", 5000, "number", "ms of readings each row keeps" },
					{
						"records",
						1024,
						"integer",
						"timing records queued for the view, allocated once at start",
					},
					{ "floor", 0.01, "number", "ms, left end of the scale" },
					{ "ceil", 100, "number", "ms, right end of the scale" },
					{
						"input",
						{
							{ "warn", 1, "number", "where a reading turns yellow" },
							{ "danger", 5, "number", "where it turns red" },
						},
						comment = "ms, key read until pushed",
					},
					{
						"midi",
						{
							{ "warn", 1, "number", "where a reading turns yellow" },
							{ "danger", 5, "number", "where it turns red" },
						},
						comment = "ms, MIDI message arrived until pushed",
					},
					{
						"render",
						{
							{ "warn", 5, "number", "where a reading turns yellow" },
							{ "danger", 10, "number", "where it turns red" },
						},
						comment = "ms, pushed until the callback applied it",
					},
					{
						"output",
						{
							{ "warn", 10, "number", "where a reading turns yellow" },
							{ "danger", 20, "number", "where it turns red" },
						},
						comment = "ms, the driver's playback - callback",
					},
					{
						"total",
						{
							{ "warn", 10, "number", "where a reading turns yellow" },
							{ "danger", 20, "number", "where it turns red" },
						},
						comment = "ms, input or midi + render + output per note",
					},
				},
			},
			{
				"meter_fps",
				{
					{ "warn", 30, "number", "where a reading turns yellow" },
					{ "danger", 24, "number", "where it turns red" },
				},
				comment = "frames per second; the view warns below these",
			},
			{
				"faults",
				64,
				"integer",
				"faults each thread queues for the view, allocated once at start",
			},
			{
				"source",
				{
					{ "stream", synth.output.audio, "synth.input.audio|synth.output.audio", "scope stream at start" },
					{ "channel", 0, "integer", "the channel it reads at start, from 1 (0: the mix of all)" },
					{ "tee", 100, "number", "ms of each stream its tee holds for the view to drain" },
				},
			},
			{
				"scope",
				{
					{ "history", 250, "number", "ms of the source kept to find a trigger in" },
					{ "cycles", 2, "number", "cycles of the sounding pitch the window spans" },
				},
			},
			{
				"spectrum",
				{
					{
						"size",
						4096,
						"integer",
						"samples per transform, a power of two: finer bins, slower to follow",
					},
					{ "floor", -60, "number", "dB, the quietest level the spectrum shows" },
					{ "height", 50, "number", "percent of the scope pane the spectrum takes" },
				},
			},
			{
				"log",
				{
					{ "rows", 4, "integer", "events the log pane shows at once" },
					{ "queue", 256, "integer", "events queued for the view, allocated once at start" },
					{ "history", 1000, "integer", "events the log pane keeps to scroll back through" },
				},
				comment = "the stats pane's log: synth's events and the scene's diagnostics",
			},
		},
	},
	{
		"log",
		{
			{
				"level",
				synth.log.level.debug,
				"synth.log.level.debug|synth.log.level.info|synth.log.level.warn|synth.log.level.error",
				"the least severe event log.jsonl records; RUST_LOG and --log-level override it",
			},
			{ "age", 24, "integer", "hours of rotated log kept" },
			{ "size", 1024, "integer", "KiB of log kept; log.jsonl rotates once it alone reaches this" },
			{
				"strict",
				false,
				"boolean",
				"true: prune past either age or size (embedded); false: only past both (desktop)",
			},
		},
	},
}
