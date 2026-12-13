// expect-error: unfinished.c:81:1: error: expected '}', found end of file
#define OPEN {
#line 80 "unfinished.c"
int main(void) OPEN return 0;
