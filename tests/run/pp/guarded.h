/* A nested alternative belongs to the guarded body. */
#ifndef GUARDED_H
#define GUARDED_H
#ifdef SECOND
enum { second = 22 };
#else
enum { first = 20 };
#endif
#endif /* GUARDED_H */
