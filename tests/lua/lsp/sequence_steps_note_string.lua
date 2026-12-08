-- expect: assign-type-mismatch
return synth.scene({
	play = { synth.sequence({ steps = { { note = "A4" } } }) },
})
