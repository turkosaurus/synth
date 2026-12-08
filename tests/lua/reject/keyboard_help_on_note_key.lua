-- expect: keyboard.layout plays note 74 on 'q', which keyboard.layout.help also binds
-- q plays a note on qwerty
return synth.scene({
	input = { keyboard = synth.input.keyboard({ help = { "q" } }) },
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
