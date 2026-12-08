-- expect: {file}:2: undefined variable 'dofile'
return { dofile("/etc/passwd") }
