return synth.scene({
	play = {
		synth.sequence({
			instruments = {
				a = synth.instrument({
					oscillator = synth.osc({
						waveforms = { synth.wave.sine, synth.wave.saw, synth.wave.square },
						slopes = { synth.slope.exponential(3) },
						position = 0.25,
					}),
				}),
			},
		}),
	},
})
