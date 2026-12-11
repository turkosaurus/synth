-- expect: {file}:2: undefined variable 'loadfile'
return { loadfile("/etc/passwd") }
