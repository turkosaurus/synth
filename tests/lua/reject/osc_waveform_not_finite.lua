-- expect: waveform is NaN at phase 0; must be finite, -1 to 1
return synth.scene({
	play = {
		synth.sequence({
			instruments = {
				a = synth.instrument({
					oscillator = synth.osc({ waveforms = {
						function()
							return 0 / 0
						end,
					} }),
				}),
			},
		}),
	},
})
