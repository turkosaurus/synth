-- expect: :3: keyboard.grid: unknown field 'offest'
return synth.scene({
	input = { keyboard = synth.input.keyboard({ layout = synth.input.keyboard.grid({ offest = 7 }) }) },
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
