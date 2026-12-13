// expect-error: 2:23: error: string padding exceeds 64 MiB
char name[70000000] = "abc";
