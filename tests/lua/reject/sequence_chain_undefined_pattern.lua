-- expect: chain names pattern 'nope', which is not defined
return synth.scene({
	play = { synth.sequence({
		patterns = { x = {} },
		chain = { "nope" },
	}) },
})
