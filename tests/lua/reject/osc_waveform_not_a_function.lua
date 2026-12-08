-- expect: `waveforms` is missing or not a list of waveforms
return synth.scene({
	play = {
		synth.sequence({
			instruments = { a = synth.instrument({
				oscillator = synth.osc({ waveforms = { 3 } }),
			}) },
		}),
	},
})
