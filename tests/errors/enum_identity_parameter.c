// expect-error: 4:61: error: cannot tell whether these types come from the same enum
enum color { RED };
enum shape { ROUND };
int f = __builtin_types_compatible_p(void (*)(enum color),  void (*)(enum shape));
