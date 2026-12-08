return synth.scene({
	play = {
		synth.sequence({
			instruments = {
				a = synth.instrument({
					oscillator = synth.osc({
						waveforms = { synth.wave.saw },
						slopes = { synth.slope.linear() },
						position = 0.5,
					}),
				}),
			},
		}),
	},
})
