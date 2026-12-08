-- expect: {file}:2: assigning global 'lead'; declare it with `local lead`
lead = synth.instrument({})
return synth.scene({})
