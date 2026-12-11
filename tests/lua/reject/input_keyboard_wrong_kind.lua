-- expect: input.keyboard: expected a keyboard, got an envelope made at {file}:3
return synth.scene({
	input = { keyboard = synth.envelope({}) },
})
