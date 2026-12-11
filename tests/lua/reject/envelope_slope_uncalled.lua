-- expect: envelope.attack_curve returned a function, not a number: a curve constructor needs its (), as in synth.slope.exponential(2)
-- expect-variant: Error::CurveUncalled { field: "attack_curve" }
-- the mistake is the missing (): the constructor is sampled as if it were the curve
return synth.scene({
	play = {
		synth.sequence({
			instruments = {
				a = synth.instrument({
					envelope = synth.envelope({ attack = 10, attack_curve = synth.slope.exponential }),
				}),
			},
		}),
	},
})
