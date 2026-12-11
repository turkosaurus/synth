-- expect: oscillator: expected an osc, got a plain table; build it with synth.osc({…})
return synth.scene({
	play = {
		synth.sequence({
			instruments = { a = synth.instrument({
				oscillator = { waveforms = { synth.wave.sine } },
			}) },
		}),
	},
})
