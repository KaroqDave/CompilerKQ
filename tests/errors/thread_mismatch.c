// expect-error: 3:5: error: 'n' is not thread-local in every declaration
extern __thread int n;
int n;
