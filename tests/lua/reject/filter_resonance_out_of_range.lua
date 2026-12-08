-- expect: `resonance` must be 0 to 1, got 1.5
return synth.scene({
	filter = synth.filter.lowpass({ cutoff = 800, resonance = 1.5 }),
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
