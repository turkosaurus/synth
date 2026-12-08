-- expect: envelope made at {file}:7: `sustain` is 1.5; must be 0 to 1
-- expect-variant: Error::OutOfRange { field: "sustain", .. }
return synth.scene({
	play = {
		synth.sequence({
			instruments = { a = synth.instrument({
				envelope = synth.envelope({ sustain = 1.5 }),
			}) },
		}),
	},
})
