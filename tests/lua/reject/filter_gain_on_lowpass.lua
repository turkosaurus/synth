-- expect: unknown field `gain`; expected one of _kind, cutoff, cutoff_mod, resonance
-- gain belongs to the shelf and bell filters
return synth.scene({
	filter = synth.filter.lowpass({ cutoff = 800, gain = 3 }),
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
