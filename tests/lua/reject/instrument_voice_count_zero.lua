-- expect: `voice_count` is 0; must be at least 1
return synth.scene({
	play = { synth.sequence({ instruments = { a = synth.instrument({
		voice_count = 0,
	}) } }) },
})
