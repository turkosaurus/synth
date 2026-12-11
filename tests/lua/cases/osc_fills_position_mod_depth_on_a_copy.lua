local lfo = synth.lfo({ rate = 0.5 })
local osc = synth.osc({
	waveforms = { synth.wave.sine, synth.wave.saw },
	position_mod = lfo,
})
assert(lfo.depth == nil, "osc wrote depth onto the scene's own lfo")
return synth.scene({
	play = { synth.sequence({ instruments = { a = synth.instrument({
		oscillator = osc,
	}) } }) },
})
