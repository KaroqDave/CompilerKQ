// expect-error: 2:22: error: flexible array must be the last member of a nonempty struct
union U { int n; int a[]; };
