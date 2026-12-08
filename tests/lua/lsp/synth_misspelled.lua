-- expect: undefined-field
return synth.scene({
	play = {
		synth.sequence({
			instruments = { a = synth.instrument({ envelope = synth.envelop({ sustain = 0.5 }) }) },
		}),
	},
})
