-- expect: midi.channels[10] is 0; must be an instrument, a whole number from 1
-- expect-variant: Error::MidiInstrument { channel: 10, .. }
local synth = require("synth")
return synth.instrument({ input = { midi = synth.input.midi({ channels = { [10] = 0 } }) } })
