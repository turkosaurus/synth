-- A chord of `voices` notes, one per step, each held far longer than any
-- bench runs, so after the last step every voice sustains and each frame
-- costs the same.
return function(voices)
	local steps = {}
	for i = 1, voices do
		steps[i] = { note = 36 + i, duration = 1e9 }
	end
	local chord = synth.sequence({
		division = 8,
		instrument = "tri",
		instruments = {
			tri = synth.instrument({
				oscillator = synth.osc({ waveforms = { synth.wave.triangle } }),
				voice_count = voices,
			}),
		},
		patterns = { chord = steps },
		chain = { "chord" },
	})
	return synth.scene({
		bpm = 600,
		play = { chord },
		filter = synth.filter.lowpass({ cutoff = 2000, resonance = 0.3 }),
	})
end
