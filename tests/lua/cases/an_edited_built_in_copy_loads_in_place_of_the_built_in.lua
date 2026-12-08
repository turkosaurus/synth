assert(synth.wave.edited, "the edited copy")
return synth.scene({
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
