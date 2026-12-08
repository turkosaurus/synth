return synth.scene({
	play = {
		synth.sequence({
			instruments = {
				a = synth.instrument({
					oscillator = synth.osc({
						waveforms = { synth.wave.saw },
						position_mod = synth.lfo({}),
					}),
				}),
			},
		}),
	},
})
