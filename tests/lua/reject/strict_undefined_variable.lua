-- expect: {file}:5: undefined variable 'brigth'
local bright = synth.instrument({})
return synth.scene({
	---@diagnostic disable-next-line: undefined-global
	play = { synth.sequence({ instruments = { bright = brigth } }) },
})
