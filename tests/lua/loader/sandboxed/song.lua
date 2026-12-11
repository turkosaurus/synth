local probe = require("probe")
assert(probe.io == nil and probe.os == nil, "a module reached io or os")
return synth.scene({
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
