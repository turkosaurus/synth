-- every starter `synth custom` writes, in use together
return synth.scene({
	bpm = 120,
	filter = require("effects.example"),
	input = { keyboard = require("keyboards.example") },
	tuning = require("tunings.example"),
	play = {
		synth.sequence({
			instruments = { lead = require("instruments.example") },
			instrument = "lead",
			patterns = { intro = require("patterns.example") },
			chain = { "intro" },
		}),
	},
})
