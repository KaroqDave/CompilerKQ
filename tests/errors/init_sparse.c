// expect-error: 2:5: error: initialized object exceeds 64 MiB
int a[] = {[20000000] = 1};
