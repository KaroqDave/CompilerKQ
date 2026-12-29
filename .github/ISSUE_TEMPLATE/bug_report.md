---
name: Bug report
about: Wrong code, a crash, or a misleading error message
labels: bug
---

**The C source**

The smallest file that shows the problem.

```c

```

**What I ran**

```console
$ kqcc file.c -o file
```

For an incremental build, include the initial command, the exact edit
and the rebuild command. Does a clean build behave differently? If
available, include the relevant `--stats` or `--ripple` lines after
removing private information. Keep the cache directory private.

**What happened**

The output of kqcc, or how the compiled program misbehaves.

**What I expected**

For wrong code, what the same file does when built with gcc.

**Version**

Output of `kqcc --version`, or the commit you built.
