-- expect: `cutoff` must be positive Hz, got 0
return synth.scene({
	filter = synth.filter.lowpass({ cutoff = 0 }),
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
