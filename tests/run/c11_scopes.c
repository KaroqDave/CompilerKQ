typedef unsigned long Size;
enum Op { ADD = 3, SUB = ADD + 4, NEXT, };
static int number;
static inline void add(int amount) { number += amount; }
int main(void) {
    enum Op op = NEXT;
    Size n = sizeof(Size);
    { int Size = 5; add(Size); }
    { typedef short Size; add(sizeof(Size)); }
    { enum { NEXT = 4 }; add(NEXT); }
    return number + n + op;
}
