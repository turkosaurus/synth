-- expect: midi.channels: key 17 must be a channel, a whole number 1 to 16
-- expect-variant: Error::MidiChannel { .. }
local synth = require("synth")
return synth.instrument({ input = { midi = synth.input.midi({ channels = { [17] = 1 } }) } })
