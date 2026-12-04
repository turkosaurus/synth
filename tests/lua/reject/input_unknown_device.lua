-- expect: input: unknown field `pedal`; expected one of keyboard, midi
local synth = require("synth")
return synth.instrument({ input = { pedal = {} } })
