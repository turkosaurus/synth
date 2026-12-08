-- expect: keyboard.quit and keyboard.quit_now must name at least one key between them
return synth.scene({
	input = { keyboard = synth.input.keyboard({ quit = {}, quit_now = {} }) },
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
