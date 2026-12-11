-- Every device a scene can play from, one module each.
---@class synth.input
local input = {
	keyboard = require("synth.input.keyboard"),
}

-- A scene's `input` field: one entry per device it plays from.
---@class synth.Input
---@field keyboard? synth.Keyboard

return input
