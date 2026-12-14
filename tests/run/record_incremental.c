typedef double Value;
struct Box { Value x; };

struct Box copy(struct Box b) { return b; }
int main(void) { return copy((struct Box){42}).x; }
