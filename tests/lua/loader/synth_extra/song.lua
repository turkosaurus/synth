assert(require("synth.extra").extra, "synth.extra from the custom folder")
return synth.scene({
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
