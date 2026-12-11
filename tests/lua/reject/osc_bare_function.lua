-- expect: `oscillator` must be a synth.osc({…}), got a function
return synth.scene({
	play = { synth.sequence({ instruments = { a = synth.instrument({
		oscillator = synth.wave.saw,
	}) } }) },
})
