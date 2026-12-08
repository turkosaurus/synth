-- expect: unknown field `instruments`; expected one of bpm, play, input, tuning, filter
return synth.scene({ instruments = {} })
