// expect-error: 3:1: error: pasting '+' and '*' does not form a preprocessing token
#define CAT(a, b) a ## b
CAT(+, *)
