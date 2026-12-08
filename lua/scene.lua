local construct = require("synth.construct")

local defaults -- defined below

-- `file:line` of whoever called the constructor, read by Rust
local site = require("synth.site")

---@class synth.scene
---@overload fun(opts?: synth.Scene): synth.Scene
local scene = setmetatable({}, {
	__call = function(_, opts)
		return construct("scene", site(), opts, defaults)
	end,
})

-- What a file returns: everything that belongs to the whole setup.
---@class synth.Scene
---@field bpm? number the one tempo every sequence follows
---@field play? synth.Sequence[] started together on their first step
---@field input? synth.Input
---@field tuning? synth.Tuning
---@field filter? synth.Filter runs on the summed output

defaults = {
	bpm = 120,
}

return scene
