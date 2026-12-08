-- expect: assign-type-mismatch
return synth.scene({
	play = { synth.instrument({}) },
})
