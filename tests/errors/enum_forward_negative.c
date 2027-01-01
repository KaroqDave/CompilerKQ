// expect-error: 3:6: error: an enum used before its definition must have type unsigned int
enum e *p;
enum e { A = -1 };
