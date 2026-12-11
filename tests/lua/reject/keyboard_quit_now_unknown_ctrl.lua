-- expect: keyboard.quit_now: unknown key 'ctrl-tab'
return synth.scene({
	input = { keyboard = synth.input.keyboard({ quit_now = { "ctrl-tab" } }) },
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
