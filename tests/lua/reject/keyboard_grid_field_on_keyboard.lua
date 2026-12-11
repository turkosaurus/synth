-- expect: keyboard made at {file}:4: unknown field `offset`
-- the keyboard used to take grid fields directly; they belong to the grid
return synth.scene({
	input = { keyboard = synth.input.keyboard({ offset = 7 }) },
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
