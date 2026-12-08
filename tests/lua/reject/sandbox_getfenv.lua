-- expect: {file}:4: undefined variable 'getfenv'
-- either one reaches the full globals from a sandboxed function
---@diagnostic disable-next-line: deprecated
return { getfenv(print) }
