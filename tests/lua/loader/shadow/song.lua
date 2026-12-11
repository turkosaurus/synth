-- synth/filter.lua sits beside this file and loads in place of the built-in
assert(synth.filter.shadowed, "the copy beside the scene")
assert(synth.filter.shadowed, "the root re-exports the same copy")

return synth.scene({
	play = { synth.sequence({ instruments = { a = synth.instrument({}) } }) },
})
