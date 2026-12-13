#if 0 && (1 / 0)
#error Unexpected true result
#elif !(1 || (2 % 0))
#error Unexpected false result
#endif
#if (1 ? 7 : 1 / 0) != 7 || (0 ? 1 / 0 : 9) != 9
#error Only one branch is evaluated
#endif
#if (1 ? -1 : 1U / 0) < 0 || (0 ? 0U < 1 : -1) >= 0
#error Both branches determine the result type
#endif
int main(void) { return 29; }
