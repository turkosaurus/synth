-- expect: undefined-field
return synth.scene({
	filter = synth.filter.lowpas({ cutoff = 2000 }),
})
