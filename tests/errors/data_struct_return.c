// expect-error: 3:10: error: functions must return a scalar type
struct A { int x; };
struct A f(void);
