-- expect: :3: attempt to call field 'new' (a nil value)
-- constructors are called directly; the old `.new` entry points are gone
return synth.instrument.new({})
