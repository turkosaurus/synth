-- expect: :4: tuning.equal: unknown field 'A4'
-- A4 is the old name for reference_hz
return synth.scene({
	tuning = synth.tuning.equal({ A4 = 440 }),
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
