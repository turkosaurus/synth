-- expect: input: unknown field `midi`; expected one of keyboard
return synth.scene({
	input = { midi = {} },
})
