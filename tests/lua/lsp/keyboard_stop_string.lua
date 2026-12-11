-- expect: assign-type-mismatch
return synth.scene({
	input = { keyboard = synth.input.keyboard({ stop = "escape" }) },
})
