-- expect: keyboard made at {file}:4: `velocity` is 0; must be 1 to 127
-- expect-variant: Error::OutOfRange { field: "velocity", value: 0.0, .. }
return synth.scene({
	input = { keyboard = synth.input.keyboard({ velocity = 0 }) },
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
