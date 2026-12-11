-- expect: {file}:2: undefined variable 'package'
return { package.loadlib("libc.so.6", "system") }
