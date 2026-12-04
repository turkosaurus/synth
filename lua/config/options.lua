-- Every config.lua option, in the order `synth config` writes them.
-- A setting is { key, default, type, comment }; a table of settings is
-- { key, { ...settings }, class = ..., comment = ... }.
return {
	{ "version", "0.18.0", "string", "the release that last changed this file" },
	{ "buffer_frames", 0, "integer", "audio callback frames (0: system default)" },
	{ "queue", 256, "integer", "buffer size: input -> audio" },
	{ "custom_dir", "", "string", "custom folder" },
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
						class = "synth.ConfigBudget",
						comment = "ms, key read until pushed",
					},
					{
						"render",
						{
							{ "warn", 5, "number", "where a reading turns yellow" },
							{ "danger", 10, "number", "where it turns red" },
						},
						class = "synth.ConfigBudget",
						comment = "ms, pushed until the callback applied it",
					},
					{
						"output",
						{
							{ "warn", 10, "number", "where a reading turns yellow" },
							{ "danger", 20, "number", "where it turns red" },
						},
						class = "synth.ConfigBudget",
						comment = "ms, the driver's playback - callback",
					},
					{
						"total",
						{
							{ "warn", 10, "number", "where a reading turns yellow" },
							{ "danger", 20, "number", "where it turns red" },
						},
						class = "synth.ConfigBudget",
						comment = "ms, input + render + output per key",
					},
				},
				class = "synth.ConfigLatency",
			},
			{
				"meter_fps",
				{
					{ "warn", 30, "number", "where a reading turns yellow" },
					{ "danger", 24, "number", "where it turns red" },
				},
				class = "synth.ConfigBudget",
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
					{ "stream", "output", "string", 'the stream the scope reads at start: "output"' },
					{ "channel", 0, "integer", "the channel it reads at start, from 1 (0: the mix of all)" },
					{ "tee", 100, "number", "ms of each stream its tee holds for the view to drain" },
				},
				class = "synth.ConfigSource",
			},
			{
				"scope",
				{
					{ "history", 250, "number", "ms of the source kept to find a trigger in" },
					{ "cycles", 2, "number", "cycles of the sounding pitch the window spans" },
				},
				class = "synth.ConfigScope",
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
				class = "synth.ConfigSpectrum",
			},
		},
		class = "synth.ConfigTui",
	},
	{
		"log",
		{
			{
				"trim_size_kb",
				1024,
				"integer",
				"KiB; at start, a larger log.jsonl keeps only its newest lines up to this (0: never trim)",
			},
		},
		class = "synth.ConfigLog",
	},
}
