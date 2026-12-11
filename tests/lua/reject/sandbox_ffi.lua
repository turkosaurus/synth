-- expect: {file}:3: undefined variable 'ffi'
---@diagnostic disable-next-line: undefined-global
return { ffi.C }
