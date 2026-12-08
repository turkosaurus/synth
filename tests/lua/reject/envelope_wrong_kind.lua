-- expect: play[1].instruments.a.envelope: expected an envelope, got a keyboard made at {file}:3
-- expect-variant: Error::WrongKind { what: "play[1].instruments.a.envelope", expected: "envelope", got: "keyboard", .. }
local keys = synth.input.keyboard({})
return synth.scene({
	play = { synth.sequence({ instruments = { a = synth.instrument({
		envelope = keys,
	}) } }) },
})
