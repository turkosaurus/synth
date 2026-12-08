-- expect: needs `depth_hz` or `depth_octaves`
return synth.scene({
	filter = synth.filter.lowpass({ cutoff = 800, cutoff_mod = synth.lfo({ rate = 1 }) }),
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
