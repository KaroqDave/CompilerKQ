// Names sharing a filter bit must remain independent after #undef.
#define FIRST 20
#define FIFTH 22
#undef FIRST
#define A_name_longer_than_thirty_two_characters(x) (x)

int main(void) {
    int FIRST = 20;
    return FIFTH + A_name_longer_than_thirty_two_characters(FIRST);
}
