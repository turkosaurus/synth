-- a mandolin layout: rows a 5th apart instead of a 4th
local instrument = synth.instrument
local wave = synth.wave
local envelope = synth.envelope
local keyboard = synth.input.keyboard
return synth.scene({
	input = { keyboard = keyboard({ layout = keyboard.grid({ offset = 7 }) }) },
	play = {
		synth.sequence({
			instruments = {
				a = instrument({
					oscillator = synth.osc({ waveforms = { wave.triangle } }),
					envelope = envelope({}),
				}),
			},
		}),
	},
})
