-- expect: envelope: expected an envelope, got a plain table; build it with synth.envelope({…})
return synth.scene({
	play = { synth.sequence({ instruments = { a = synth.instrument({
		envelope = { attack = 5 },
	}) } }) },
})
