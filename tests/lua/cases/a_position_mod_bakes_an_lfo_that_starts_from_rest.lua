return synth.scene({
	play = {
		synth.sequence({
			instruments = {
				a = synth.instrument({
					oscillator = synth.osc({
						waveforms = { synth.wave.sine, synth.wave.saw },
						position_mod = synth.lfo({ wave = synth.wave.sine, rate = 0.5, depth = 0.3 }),
					}),
				}),
			},
		}),
	},
})
