#if 052uL != 42 || 0X2Allu != 42 || 2147483647L + 1 != 2147483648
#error Integer constants use intmax_t or uintmax_t
#endif
#if -1 < 0U || -1 > 0xffffffff || -1 != 0xffffffffffffffff
#error Wrong signedness in comparison
#endif
#if 18446744073709551615ULL + 1 != 0 || ~0u * ~0u != 1
#error Unsigned arithmetic must wrap at 64 bits
#endif
#if (1ULL << 63) / 2 != (1LL << 62) || (-4 >> 1U) != -2
#error A shift keeps the left operand type
#endif
int main(void) { return 7; }
