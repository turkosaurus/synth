-- expect: assign-type-mismatch
return synth.scene({
	play = {
		synth.sequence({
			instruments = { a = synth.instrument({ envelope = synth.envelope({ sustain = "loud" }) }) },
		}),
	},
})
