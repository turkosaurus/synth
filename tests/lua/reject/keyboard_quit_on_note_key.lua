-- expect: keyboard.layout plays note 74 on 'q', which keyboard.quit also binds
-- q plays a note on qwerty
return synth.scene({
	input = { keyboard = synth.input.keyboard({ quit = { "q" } }) },
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
