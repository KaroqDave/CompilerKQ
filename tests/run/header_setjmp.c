#include <setjmp.h>
struct Context { jmp_buf env; };

static void resume(struct Context *ctx) { longjmp(ctx->env, 1); }

int main(void) {
    struct Context ctx;
    if (!setjmp(ctx.env)) resume(&ctx);
    return 42;
}
