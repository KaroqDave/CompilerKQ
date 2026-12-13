// expect-error: 2:1: error: #pragma ms_struct is not supported
_Pragma("ms_struct on")
int main(void) { return 0; }
