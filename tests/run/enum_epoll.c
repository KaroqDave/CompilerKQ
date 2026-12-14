#include <sys/epoll.h>

_Static_assert(_Generic(+EPOLLET, unsigned int: 1, default: 0), "unsigned flag");
_Static_assert(EPOLLET == 2147483648L, "flag value");
// Older gcc releases keep the smaller constants as int.
#if defined(__KQCC__) || __GNUC__ >= 16
_Static_assert(_Generic(EPOLLIN, unsigned int: 1, default: 0), "completed enum");
_Static_assert(EPOLLIN - 2 > 0, "unsigned subtraction");
#endif

static enum EPOLL_EVENTS events = EPOLLET | EPOLLIN;

int main(void) {
    if (events < 0 || events >= -1 || (long)events != 2147483649L) return 1;
    if ((events >> 31) != 1 || EPOLLET <= -1L) return 2;
    switch (events & ~EPOLLIN) {
    case EPOLLET: return 0;
    default: return 3;
    }
}
