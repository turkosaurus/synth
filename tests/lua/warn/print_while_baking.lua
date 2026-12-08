-- expect: print 6 phase\t0
local printed = false
local function wave(phase)
	if not printed then
		printed = true
		print("phase", phase)
	end
	return synth.wave.sine(phase)
end
return synth.scene({
	play = {
		synth.sequence({
			instruments = { a = synth.instrument({
				oscillator = synth.osc({ waveforms = { wave } }),
			}) },
		}),
	},
})
