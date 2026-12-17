local fail = ...

local construct = require("synth.construct")
local input = require("synth.input.connect")

local defaults, override -- defined below

-- `file:line` of whoever called the constructor, read by Rust
local site = require("synth.site")
-- requires a stock module, or its built-in copy when missing
local stock = require("synth.stock")

---@class synth.input.keyboard
---@overload fun(opts?: synth.KeyboardOpts): synth.Keyboard
local keyboard = setmetatable({}, {
	__call = function(_, opts)
		local with = defaults
		if opts == nil or opts.layout == nil then
			-- copied by construct, as every default is
			with = { layout = stock("keyboard.qwerty", "the default layout for a keyboard with no layout") }
			for key, value in pairs(defaults) do
				with[key] = value
			end
		end
		local made = construct("keyboard", site(), opts, with)
		-- the options the scene set, whose bindings beat defaults; a layout
		-- it passes sets that layout's keys
		local set = {}
		for key in pairs(opts or {}) do
			set[key] = true
		end
		if set.layout then
			set.octave_up, set.octave_down, set.help = true, true, true
		end
		getmetatable(made).set = set
		return input(override(made))
	end,
})

-- Physical rows of a character keyboard, bottom to top, each in its plain
-- and shifted forms. Every template lines its rows up on the same keys, so
-- one position plays the same note whatever the layout. `anchor` is the key
-- in the home row's first position.
--
-- The octave and help keys are the layout's own, so none of them falls in
-- its note rows.
---@class synth.Template
---@field name string
---@field anchor string
---@field rows string[]
---@field shifted string[]
---@field octave_down string[]
---@field octave_up string[]
---@field help string[]

-- What Rust reads as a keyboard's `layout`: `notes` maps each character to
-- a MIDI note.
---@class synth.Layout
---@field name string
---@field notes table<string, integer>
---@field octave_up string[]
---@field octave_down string[]
---@field help string[] may be empty

-- A fretboard like layout, where each row is a string.
-- Offset represents the semitones between rows.
--   4 (major third):     SP-404 pad grid (nice for macro/numpads or ortholinear)
--   5 (perfect fourth):  bass or guitar (good for character keyboards)
--   7 (perfect fifth):   mandolin or violin (also good for character keyboards)
-- Note is the MIDI note of the template's anchor key, around which all others
-- are derived.
---@class synth.Grid
---@field template synth.Template
---@field offset? integer semitones offset between rows
---@field note? integer MIDI note of the template's anchor key

local grid_defaults = {
	template = false, -- required
	offset = 5, -- semitones offset between rows
	note = 69, -- MIDI A4, on the second string "open"
}

-- The characters of a UTF-8 string. LuaJIT has no utf8 library, and a
-- template row may hold a key outside ASCII.
local function chars(text)
	local out = {}
	for ch in text:gmatch("[%z\1-\127\194-\244][\128-\191]*") do
		out[#out + 1] = ch
	end
	return out
end

-- A layout from a template laid out as a fretboard, carrying the template's
-- name and control keys. Along a row each key is a semitone up, each row is
-- `offset` above the one below it, and a shifted key is its plain key an
-- octave up. Keys that land outside MIDI's 0 to 127 are left out.
---@param opts? synth.Grid
---@return synth.Layout
function keyboard.grid(opts)
	opts = opts or {}
	for key in pairs(opts) do
		if grid_defaults[key] == nil then
			fail("grid_unknown_field", { field = tostring(key) })
		end
	end
	local template = opts.template
	if type(template) ~= "table" then
		fail("grid_no_template")
	end
	local offset = opts.offset or grid_defaults.offset
	local note = opts.note or grid_defaults.note

	if #template.rows ~= #template.shifted then
		fail("grid_row_count")
	end
	local rows, shifted = {}, {}
	for r = 1, #template.rows do
		rows[r] = chars(template.rows[r])
		shifted[r] = chars(template.shifted[r])
		if #rows[r] ~= #shifted[r] then
			fail("grid_row_length", { row = r })
		end
	end

	-- the anchor fixes the grid, so changing `offset` keeps that key on pitch
	local base
	for r = 1, #rows do
		for c, ch in ipairs(rows[r]) do
			if ch == template.anchor then
				base = note - (r - 1) * offset - (c - 1)
			end
		end
	end
	if base == nil then
		fail("grid_anchor", { anchor = tostring(template.anchor) })
	end

	local notes = {}
	local function put(ch, n)
		if n >= 0 and n <= 127 then
			notes[ch] = n
		end
	end
	for r = 1, #rows do
		for c = 1, #rows[r] do
			local n = base + (r - 1) * offset + (c - 1)
			put(rows[r][c], n)
			put(shifted[r][c], n + 12)
		end
	end
	return {
		name = template.name,
		notes = notes,
		octave_up = template.octave_up,
		octave_down = template.octave_down,
		help = template.help,
	}
end

-- `octave_up`, `octave_down`, and `help` replace the layout's.
---@class synth.KeyboardOpts
---@field layout? synth.Layout
---@field stop? string[] silence everything; must not be empty
---@field scope? string[] move the scope to the next channel, mix, or stream; may be empty
---@field scroll_up? string[] scroll the window under the pointer up a line; may be empty
---@field scroll_down? string[] scroll it down a line; may be empty
---@field page_up? string[] scroll it up a page; may be empty
---@field page_down? string[] scroll it down a page; may be empty
---@field scroll_top? string[] scroll it to its oldest line; may be empty
---@field scroll_end? string[] scroll it to its newest line, following again; may be empty
---@field pick? string[] play the instrument under the picker's cursor; may be empty
---@field quit? string[] quit after a y/n prompt
---@field quit_now? string[] quit without asking
---@field gate? number ms; note length when key release is unreported
---@field autorepeat_threshold? number ms; a press this soon is autorepeat; 0 off
---@field doubletap_threshold? number ms; a second press this soon is a double tap; 0 off
---@field velocity? integer 1 to 127, for every note
---@field octave? integer the octave shift to start at
---@field octave_low? integer octaves octave_down may move from the start
---@field octave_high? integer octaves octave_up may move from the start
---@field octave_up? string[]
---@field octave_down? string[]
---@field help? string[]
defaults = {
	-- A key the scene binds replaces a default on that key: the default
	-- action loses it, with a warning. Two actions the scene binds to one
	-- key is an error, as is a key bound to an action and a note.
	--
	-- `{ name, notes, octave_up, octave_down, help }`, where `notes` maps
	-- each character to a MIDI note. Rust reads only this table, so a scene
	-- may write its own. `help` may be empty. `octave_up`, `octave_down`, and
	-- `help` given on the keyboard itself replace the layout's.
	-- layout: keyboard/qwerty.lua when none is given
	stop = { "escape" }, -- silence everything; must not be empty
	scope = { "tab" }, -- move the scope to the next channel, mix, or stream; may be empty
	-- the scroll keys act on the window under the pointer: the log, which
	-- has focus from the start, or the instrument picker, whose cursor they
	-- move; elsewhere they do nothing; each may be empty
	scroll_up = { "up" }, -- a line
	scroll_down = { "down" }, -- a line
	page_up = { "pageup" },
	page_down = { "pagedown" },
	scroll_top = { "home" }, -- the oldest line
	scroll_end = { "end" }, -- the newest line, following again
	pick = { "enter" }, -- with the pointer over the picker: play the instrument under its cursor
	-- either may be empty, not both; "ctrl-c" names a key pressed with ctrl
	quit = { "ctrl-q" }, -- quit after a y/n prompt
	quit_now = { "ctrl-c", "ctrl-d" }, -- quit without asking
	-- note length when the terminal cannot report key release
	gate = 200, -- ms
	-- when the terminal cannot report key release, a press of a key this
	-- soon after its last press, repeats included, is taken as OS
	-- autorepeat and ignored. Longer than the OS repeat interval (GNOME
	-- 30ms, X11 40ms), shorter than a hand repeats one key: a held key
	-- sounds once, then once more at the OS repeat delay. 0 turns it off.
	autorepeat_threshold = 60, -- ms
	-- a second press of a key this soon after the first is a double tap.
	-- The first press acts at once and never waits for a second. A double
	-- tap of stop cuts the sound, skipping the release. 0 to 1000; 0 off.
	doubletap_threshold = 400, -- ms
	-- a key has no depth to time, so every note gets this velocity; 1 to 127
	velocity = 100,
	-- the octave shift to start at; 0 plays the layout as written
	octave = -1,
	-- how many octaves octave_down and octave_up may move from the start
	octave_low = 2,
	octave_high = 3,
}

-- `octave_up`, `octave_down`, and `help` on the keyboard replace the
-- layout's. The layout is copied first, so a shared one such as
-- `require("keyboard.qwerty")` is left alone.
override = function(out)
	local layout
	for _, key in ipairs({ "octave_up", "octave_down", "help" }) do
		-- a layout that is not a table is left for Rust to name
		if out[key] ~= nil and type(out.layout) == "table" then
			if layout == nil then
				layout = {}
				for k, v in pairs(out.layout) do
					layout[k] = v
				end
			end
			layout[key] = out[key]
			out[key] = nil
		end
	end
	out.layout = layout or out.layout
	return out
end

-- An input played on the computer keyboard.
---@class synth.Keyboard: synth.KeyboardOpts, synth.Input

return keyboard
