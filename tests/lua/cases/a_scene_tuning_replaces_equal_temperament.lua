return synth.scene({
	tuning = synth.tuning.equal({ reference_hz = 432, tones = 19 }),
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
