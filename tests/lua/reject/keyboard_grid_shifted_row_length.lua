-- expect: :6: keyboard.grid: template row 1 and its shifted form differ in length
-- derived rows cannot mismatch; a template written by hand still can
return synth.scene({
	input = {
		keyboard = synth.input.keyboard({
			layout = synth.input.keyboard.grid({
				template = { anchor = "a", rows = { "asdfghjkl" }, shifted = { "ASD" } },
			}),
		}),
	},
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
