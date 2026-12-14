// expect-error: 2:22: error: zero-length array must be the last member of a nonempty struct
union U { int n; int a[0]; };
