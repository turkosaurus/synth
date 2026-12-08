-- expect: `waveforms` is empty; give at least one
return synth.scene({
	play = {
		synth.sequence({ instruments = { a = synth.instrument({
			oscillator = synth.osc({ waveforms = {} }),
		}) } }),
	},
})
