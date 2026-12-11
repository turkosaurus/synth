-- expect: {file}:3: undefined variable 'jit'
---@diagnostic disable-next-line: undefined-global
return { jit.off() }
