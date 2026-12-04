local construct = require("synth.construct")

-- `file:line` of whoever called the constructor, read by Rust
local site = require("synth.site")

local defaults -- defined below

---@class synth.input.midi
---@overload fun(opts?: synth.Midi): synth.Midi
local midi = setmetatable({}, {
	__call = function(_, opts)
		return construct("midi", site(), opts, defaults)
	end,
})

-- `channels` maps a MIDI channel, 1 to 16, to the instrument it plays, from
-- 1. A channel left out plays nothing, as does one naming an instrument the
-- patch does not have.
---@class synth.Midi
---@field port? string "auto", or text in the name of the port to open
---@field channels? table<integer, integer> channel to instrument
defaults = {
	-- "auto" opens the first controller port, passing over system ports
	-- such as Linux's "Midi Through"; any other text opens the first port
	-- whose name holds it. No port found leaves the keyboard playing.
	port = "auto",
	-- channel N plays instrument N
	channels = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16 },
}

return midi
