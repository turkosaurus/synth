-- expect: `voice_count` must be a whole number, got 2.5
return synth.scene({
	play = { synth.sequence({ instruments = { a = synth.instrument({
		voice_count = 2.5,
	}) } }) },
})
