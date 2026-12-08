-- expect: missing-fields
return synth.scene({
	filter = synth.filter.lowpass({ resonance = 0.2 }),
})
