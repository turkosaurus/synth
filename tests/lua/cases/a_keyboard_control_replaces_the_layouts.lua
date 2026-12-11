local scene = synth.scene({
	input = { keyboard = synth.input.keyboard({ layout = synth.input.keyboard.qwerty, octave_up = { "]" } }) },
})
-- the shared layout is copied, not changed
assert(synth.input.keyboard.qwerty.octave_up[1] == "=")
return scene
