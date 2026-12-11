-- expect: osc slopes[1] returned a function, not a number
return synth.scene({
	play = {
		synth.sequence({
			instruments = {
				a = synth.instrument({
					oscillator = synth.osc({
						waveforms = { synth.wave.sine, synth.wave.saw },
						slopes = { synth.slope.exponential },
					}),
				}),
			},
		}),
	},
})
