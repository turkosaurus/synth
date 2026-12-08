-- expect: print 2 cutoff\t800
print("cutoff", 800)
return synth.scene({
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
