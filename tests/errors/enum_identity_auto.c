// expect-error: 7:55: error: cannot tell whether these types come from the same enum
enum color { RED };
enum shape { ROUND };
int f(void) {
    enum color color = RED;
    __auto_type copy = color;
    return __builtin_types_compatible_p(typeof(copy), enum shape);
}
