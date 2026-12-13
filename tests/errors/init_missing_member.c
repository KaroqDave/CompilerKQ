// expect-error: 3:6: error: no member named 'y'
struct A { int x; } a = {
    .y = 7
};
