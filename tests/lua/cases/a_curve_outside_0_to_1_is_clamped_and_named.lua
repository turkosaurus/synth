return synth.scene({
	play = {
		synth.sequence({
			instruments = {
				a = synth.instrument({
					envelope = synth.envelope({
						attack = 10,
						attack_curve = function()
							return 1000
						end,
					}),
				}),
			},
		}),
	},
})
