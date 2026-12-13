#if 8 / 4 / 2 != 1 || 2 + +3 * 4 << 1 != 28 || -7 % 3 != -1
#error Wrong arithmetic precedence
#endif
#if (2 | 3 ^ 6 & 1) != 3 || (12 & 1 == 0) || !(1 < 2 == 1)
#error Wrong bitwise or comparison precedence
#endif
#if 1 || 0 && 0 ? 0 : 1
#error Logical operators bind tighter than the conditional operator
#endif
#if (1 ? 0 : 1 ? 2 : 3) != 0 || (0 ? 1 : 0 ? 2 : 3) != 3
#error Conditional operators associate to the right
#endif
int main(void) { return 19; }
