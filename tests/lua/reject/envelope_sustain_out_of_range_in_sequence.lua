-- expect: instrument `a`: envelope made at {file}:3: `sustain` is 2; must be 0 to 1
-- expect-variant: Error::OutOfRange { field: "sustain", value: 2.0, .. }
local swell = synth.envelope({ sustain = 2 })
return synth.scene({
	play = {
		synth.sequence({
			instruments = { a = synth.instrument({ envelope = swell }) },
			instrument = "a",
			steps = { { note = 60 } },
		}),
	},
})
