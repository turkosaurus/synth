-- expect: {file}:4: undefined variable 'setfenv'
-- either one reaches the full globals from a sandboxed function
---@diagnostic disable-next-line: deprecated
return { setfenv(print, {}) }
