-- expect: {file}:2: undefined variable 'os'
return { os.execute("id") }
