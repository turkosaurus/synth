-- expect: play[1]: expected a sequence, got an instrument made at {file}:3
return synth.scene({
	play = { synth.instrument({}) },
})
