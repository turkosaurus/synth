-- expect: assign-type-mismatch
return synth.scene({
	tuning = { reference_hz = 432 },
})
