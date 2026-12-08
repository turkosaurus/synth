-- expect: extra.self contains itself; a scene cannot hold a cycle
-- expect-variant: Error::Cycle { what: "extra.self" }
local loop = {}
loop.self = loop
return synth.scene({ extra = loop })
