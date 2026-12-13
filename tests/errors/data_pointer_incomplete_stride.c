// expect-error: 3:19: error: incomplete object type
struct Node *p;
int main(void) { p++; return 0; }
