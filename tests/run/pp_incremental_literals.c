#define BONUS 2
int check(void) { return __LINE__ + "ready"[0] + __func__[0]; }
char *label = "answer";
int answer(void) { return label[0] - 'a' + 40 + BONUS; }
int main(void) { return check() ? answer() : 1; }
