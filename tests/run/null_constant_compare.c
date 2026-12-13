int x;
int equal = 0 == &x;
int different = 0 != &x;
int main(void) { return equal + 2 * different; }
