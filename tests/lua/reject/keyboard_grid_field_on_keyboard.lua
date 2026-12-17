-- expect: 4 ErrorKind::UnknownField { field: "offset", expected: ["layout", "stop", "scope", "scroll_up", "scroll_down", "page_up", "page_down", "scroll_top", "scroll_end", "pick", "quit", "quit_now", "gate", "autorepeat_threshold", "doubletap_threshold", "velocity", "octave", "octave_low", "octave_high"] }
-- the keyboard used to take grid fields directly; they belong to the grid
return synth.scene({
	input = { synth.input.keyboard({ offset = 7 }) },
	play = { synth.sequence({ steps = { synth.instrument({}):note(60) } }) },
})
