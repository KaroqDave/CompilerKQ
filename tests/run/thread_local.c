#include <errno.h>
#include <pthread.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>

struct pair { char tag; long value; const char *name; int *target; };

int shared = 7;
extern __thread int counter;
static int bump(void) { return ++counter; }
__thread int counter = 40;
_Thread_local int tentative;
__thread int tentative;
extern __thread int modelled __attribute__((tls_model("initial-exec")));
__thread int __attribute__((__tls_model__("initial-exec"))) modelled = 1;
static __thread struct pair pair = {'p', sizeof pair, "pair", &shared};
static __thread const char *names[] = {"zero", "one", [3] = "three"};
static _Thread_local char text[] = "thread";
__thread unsigned short bits __attribute__((aligned(16))) = 0xfff0;
__thread long double wide = 2.5L;
__thread double real = 1.25;
static __thread struct { unsigned low : 3, high : 5; } field = {5, 9};
_Thread_local _Atomic int atomic = 3;

static int calls(void) {
    static __thread int count = 10;
    static _Thread_local char *last;
    char here;
    last = last ? last : &here;
    return ++count + (last != NULL);
}

static int other(void) {
    static __thread int count;
    extern __thread int tentative;
    return count += 2 + tentative;
}

static void *run(void *arg) {
    int id = *(int *)arg;
    counter += id;
    tentative = id * 2;
    text[0] = 'a' + id;
    pair.value += id;
    *pair.target += id;
    names[2] = names[id];
    bits += id;
    wide *= id;
    real += id;
    field.high -= id;
    atomic += id;
    __atomic_add_fetch(&atomic, id, __ATOMIC_SEQ_CST);
    for (int i = 0; i < id; i++) { calls(); other(); bump(); }
    errno = id;
    printf("%d %d %s %ld %s %s\n", counter, tentative, text, pair.value, pair.name, names[2]);
    printf("%d %g %g %d %d %d\n", bits, (double)wide, real, field.low, field.high, atomic);
    int called = calls(), others = other();
    printf("%d %d %d %d\n", called, others, errno, (int)((uintptr_t)&bits % 16));
    printf("%d %d\n", (int)sizeof names, (int)sizeof text);
    return &counter;
}

int main(void) {
    int ids[] = {1, 3, 1}, *mine = &counter;
    for (int i = 0; i < 3; i++) {
        pthread_t thread;
        void *theirs;
        if (pthread_create(&thread, NULL, run, &ids[i])) return 1;
        if (pthread_join(thread, &theirs)) return 1;
        if (theirs == mine || counter != 40) return 2;
    }
    run(ids);
    return *mine + shared + modelled;
}
