// expect-error: 2:1: error: #pragma redefine_extname is not supported
_Pragma("redefine_extname old_name new_name")
int old_name(void);
int main(void) { return old_name(); }
