// expect-error: 5:58: error: cannot tell whether these types come from the same enum
enum color { RED };
enum shape { ROUND };
struct item { enum color color; } item;
int f = __builtin_types_compatible_p(typeof(item.color), enum shape);
