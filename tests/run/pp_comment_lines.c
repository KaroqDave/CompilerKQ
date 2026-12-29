/* One complete comment. */
    // This physical line also contributes no tokens.
#define SUM 19 /* a multiline comment
 * with no closing delimiter here
 * and a close split across a splice *\
/ + 23
/* first */ int value = SUM; /* last */
// The next physical line is part of this comment ??/
#error unexpected directive
int main(void) {
    return __LINE__ == 11 ? value : 0;
}
