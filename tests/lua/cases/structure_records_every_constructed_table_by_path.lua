local tri = synth.instrument({
	oscillator = synth.osc({ waveforms = { synth.wave.triangle } }),
	envelope = synth.envelope({}),
})
local lead = synth.sequence({
	instruments = { tri = tri },
	instrument = "tri",
	steps = { { note = 60 } },
})
return synth.scene({ play = { lead } })
