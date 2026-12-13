long big(void) { return 1L << 41; }
int main(void) { return big() >> 40; }
