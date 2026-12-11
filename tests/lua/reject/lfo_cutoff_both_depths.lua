-- expect: give `depth_hz` or `depth_octaves`, not both
return synth.scene({
	filter = synth.filter.lowpass({
		cutoff = 800,
		cutoff_mod = synth.lfo({ rate = 1, depth_hz = 200, depth_octaves = 1 }),
	}),
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
