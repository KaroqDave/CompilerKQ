#if 0 /* keep the rest of the condition
       */ || 1
#define VALUE 40 /* retain
                    this sum */ + 2
#else
#define VALUE 7
#endif
int main(void) { return VALUE; }
