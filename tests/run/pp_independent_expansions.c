// Each invocation is small enough on its own. Together they exceed 64 MiB
// of rescan work, even though the final output is tiny.
#define A
#define B A A A A A A A A A A
#define C B B B B B B B B B B
#define D C C C C C C C C C C
#define E D D D D D D D D D D
#define ENTRY E 1,
int table[] = {
    ENTRY ENTRY ENTRY ENTRY ENTRY ENTRY ENTRY ENTRY ENTRY ENTRY
    ENTRY ENTRY ENTRY ENTRY ENTRY ENTRY ENTRY ENTRY ENTRY ENTRY
};
int main(void) { return sizeof table / sizeof table[0]; }
