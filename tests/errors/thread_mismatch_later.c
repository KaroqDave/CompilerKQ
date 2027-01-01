// expect-error: 3:21: error: 'n' is not thread-local in every declaration
int n = 1;
extern __thread int n;
