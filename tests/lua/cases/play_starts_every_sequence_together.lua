local a = synth.instrument({})
local b = synth.instrument({})
return synth.scene({
	bpm = 60,
	play = {
		synth.sequence({ instruments = { a = a }, instrument = "a", steps = { { note = 60 }, { note = 62 } } }),
		synth.sequence({ instruments = { b = b }, instrument = "b", division = 2, steps = { { note = 48 } } }),
	},
})
