#define KERNEL_VERSION(a,b,c) (((a) << 16) + ((b) << 8) + (c))
#include <linux/version.h>
#include <linux/random.h>
#include <sys/random.h>
#define STR(x) #x
#define EXPAND(x) STR(x)
#include <stdio.h>
int main(void) {
    puts(EXPAND(KERNEL_VERSION(1,2,300)));
    puts(EXPAND(GRND_NONBLOCK));
    return KERNEL_VERSION(1,2,300) & 255;
}
