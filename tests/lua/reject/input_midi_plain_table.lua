-- expect: input.midi: expected a midi, got a plain table; build it with synth.input.midi({…})
-- expect-variant: Error::PlainTable { expected: "midi", .. }
local synth = require("synth")
return synth.instrument({ input = { midi = { port = "auto" } } })
