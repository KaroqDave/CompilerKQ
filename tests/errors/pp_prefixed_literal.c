// expect-error: 3:25: error: prefixed literals are not supported yet
#define WIDE(x) L ## x
int main(void) { return WIDE("text")[0]; }
