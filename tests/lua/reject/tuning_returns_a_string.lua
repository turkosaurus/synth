-- expect: tuning must return Hz for note 0:
-- expect-variant: Error::TuningCall { note: 0, .. }
return synth.scene({
	tuning = function()
		return "a"
	end,
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
