#define __attribute__(first)
#define __attribute__(second) /* ignored */
#define CHECK __attribute__((__format__(printf, 1, 2), unused))
int report(const char *, ...) CHECK;

#undef __attribute__
#define __attribute__(value) value
int main(void) { return __attribute__(42); }
