-- expect: {file}:2: undefined variable 'io'
return { io.popen("id") }
