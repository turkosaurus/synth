-- expect: envelope.release_curve must return a number from 0 to 1, got string
return synth.scene({
	play = {
		synth.sequence({
			instruments = {
				a = synth.instrument({
					envelope = synth.envelope({
						release_curve = function()
							return "slowly"
						end,
					}),
				}),
			},
		}),
	},
})
