struct Flags { unsigned a : 3; signed b : 5; unsigned c : 7; };
union Payload { long number; struct Flags flags; };
struct Record { int tag; union Payload data; };
struct Record records[] = {
    {1, {23}},
    [1].data.flags = {.b = -7, .a = 3},
    [1].data.flags.c = 91,
};

int twice(int x) { return x * 2; }

int main(void) {
    if (records[0].data.number != 23 || records[1].tag) return 1;
    struct Flags source = records[1].data.flags;
    if (source.a != 3 || source.b != -7 || source.c != 91) return 2;
    int n = {4};
    struct Record local[] = {
        records[0],
         {.tag = twice(source.a + 1), .data.flags = source},
        {.data.flags = {n++, -1}},
    };
    if (local[0].tag != 1 || local[0].data.number != 23) return 3;
    if (local[1].tag != 8 || local[1].data.flags.b != -7) return 4;
    if (local[2].tag || local[2].data.flags.c || local[2].data.flags.b != -1) return 5;
    return local[2].data.flags.a != 4 || n != 5;
}
