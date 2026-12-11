local instrument = synth.instrument
return synth.scene({
	play = {
		synth.sequence({
			instruments = {
				a = instrument({
					oscillator = synth.osc({
						waveforms = {
							function(phase)
								return 2 * phase - 1
							end,
						},
					}),
				}),
			},
		}),
	},
})
