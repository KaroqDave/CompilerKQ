// expect-error: 2:27: error: variable length array requires automatic storage
int f(int n) { static int a[n]; return sizeof a; }
