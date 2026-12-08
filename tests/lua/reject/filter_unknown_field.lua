-- expect: unknown field `cutof`; expected one of _kind, cutoff, cutoff_mod, resonance
return synth.scene({
	filter = synth.filter.lowpass({ cutoff = 800, cutof = 900 }),
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
