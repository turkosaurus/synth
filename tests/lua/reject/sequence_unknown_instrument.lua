-- expect: step 1 names instrument `nope`, which is not defined
return synth.scene({
	bpm = 60,
	play = {
		synth.sequence({
			instruments = { a = synth.instrument({}) },
			steps = { { note = 69, instrument = "nope" } },
		}),
	},
})
