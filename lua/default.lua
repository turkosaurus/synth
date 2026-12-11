-- All instrument default settings, to provide a template.
local tri = synth.instrument({
	oscillator = synth.osc({ waveforms = { synth.wave.triangle } }),
	envelope = synth.envelope({
		attack = 20, -- ms
		attack_curve = synth.slope.linear(),
		decay = 80, -- ms
		decay_curve = synth.slope.linear(),
		sustain = 0.7, -- 0.0 to 1.0
		release = 800, -- ms
		release_curve = synth.slope.exponential(2),
	}),
	voice_count = 4,
})

return synth.scene({
	-- the keys play the first instrument of the first sequence
	play = { synth.sequence({ instruments = { tri = tri } }) },
	tuning = synth.tuning.equal({
		reference_hz = 440,
		reference_note = 69,
		tones = 12,
	}),
	input = {
		keyboard = synth.input.keyboard({
			layout = synth.input.keyboard.qwerty, -- see also: input/keyboard.lua
			gate = 400, -- ms; note length when key release is unreported
		}),
	},
})
