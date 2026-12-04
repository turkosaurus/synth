-- expect: midi made at {file}:4: `port` must be a string, got 1
-- expect-variant: Error::WrongType { field: "port", .. }
local synth = require("synth")
return synth.instrument({ input = { midi = synth.input.midi({ port = 1 }) } })
