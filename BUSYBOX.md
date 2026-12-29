# BusyBox 1.37.0 build log

kqcc compiles all 571 target C files and links BusyBox. All 402 applet
names matched the reference build. See the [build options and smoke
tests](CONTRIBUTING.md#git-redis-and-busybox) and
[shared-header rebuild results](CONTRIBUTING.md#step-58-speed-goals).

This log covers steps 38–45. Each step lists newly compiled files. The first table gives the first
diagnostic for every remaining source. Later tables give only changes.
A source keeps its last diagnostic until it compiles.

## Step 38 (501/571)

`archival/dpkg.c`, `console-tools/reset.c`, `libbb/capability.c`,
`libbb/common_bufsiz.c`, `libbb/get_console.c`, `miscutils/bc.c`,
`miscutils/i2c_tools.c`, `miscutils/man.c`, `modutils/modinfo.c`,
`networking/ifconfig.c`, `networking/interface.c`, `networking/ip.c`,
`networking/libiproute/ipaddress.c`, `networking/libiproute/rt_names.c`,
`networking/netstat.c`, `networking/udhcp/arpping.c`, `networking/udhcp/common.c`,
`networking/udhcp/d6_dhcpc.c`, `networking/udhcp/d6_packet.c`,
`networking/udhcp/d6_socket.c`, `networking/udhcp/dhcpc.c`,
`networking/udhcp/dhcprelay.c`, `networking/udhcp/domain_codec.c`,
`networking/udhcp/packet.c`, `networking/udhcp/signalpipe.c`,
`networking/udhcp/socket.c`, `procps/nmeter.c`, `procps/ps.c`, `util-linux/fdisk.c`,
`util-linux/hexdump.c`, `util-linux/nsenter.c`, `util-linux/unshare.c`,
`util-linux/volume_id/volume_id.c`.

The ten command comparisons passed. GDB hit no external function in
the 33 new objects. The build also exposed a reference to the disabled
SGI partition code in fdisk. A constant left operand now suppresses
unreachable calls inside a larger logical expression.

| Source | First error |
|---|---|
| `archival/bzip2.c` | `archival/libarchive/bz/bzlib_private.h:175:22 expected ';', found '__attribute__'` |
| `archival/libarchive/data_extract_to_command.c` | `84:28 expected an expression, found 'if'` |
| `archival/libarchive/decompress_gunzip.c` | `197:32 expected ';', found '__attribute__'` |
| `archival/libarchive/open_transformer.c` | `112:27 expected an expression, found 'if'` |
| `archival/tar.c` | `588:6 expected an expression, found 'if'` |
| `archival/unzip.c` | `108:18 expected ';', found '__attribute__'` |
| `coreutils/dd.c` | `615:12 call to undeclared function '__bswap_16'` |
| `coreutils/md5_sha1_sum.c` | `184:10 incompatible types in conversion` |
| `coreutils/timeout.c` | `121:8 expected an expression, found 'if'` |
| `debianutils/start_stop_daemon.c` | `569:15 expected an expression, found 'if'` |
| `editors/vi.c` | `791:33 expected an expression, found ':'` |
| `findutils/find.c` | `455:25 macro 'ACTS' expects at least 2 arguments, got 1` |
| `init/bootchartd.c` | `457:15 expected an expression, found 'if'` |
| `libbb/appletlib.c` | `682:59 expected an expression, found 'if'` |
| `libbb/duration.c` | `73:21 call to undeclared function 'typeof'` |
| `libbb/getopt32.c` | `373:23 call to undeclared function 'alloca'` |
| `libbb/hash_md5_sha.c` | `99:9 call to undeclared function '__bswap_64'` |
| `libbb/loop.c` | `/usr/include/linux/version.h:2:9 redefinition of macro 'KERNEL_VERSION'` |
| `libbb/pw_encrypt.c` | `libbb/pw_encrypt_sha.c:41:6 expected ';', found '__attribute__'` |
| `libbb/unicode.c` | `152:13 prefixed literals are not supported yet` |
| `libbb/xconnect.c` | `225:23 call to undeclared function 'alloca'` |
| `libbb/xfuncs_printf.c` | `704:8 expected an expression, found 'if'` |
| `libpwdgrp/uidgid_get.c` | `42:10 call to undeclared function 'alloca'` |
| `loginutils/login.c` | `353:55 expected an expression, found ':'` |
| `loginutils/vlock.c` | `61:17 incomplete object type` |
| `mailutils/mail.c` | `56:8 expected an expression, found 'if'` |
| `miscutils/conspy.c` | `335:12 expected an expression, found 'if'` |
| `miscutils/crontab.c` | `48:8 expected an expression, found 'if'` |
| `miscutils/fbsplash.c` | `182:29 expected an expression, found ':'` |
| `miscutils/hdparm.c` | `1362:4 cannot initialize a flexible array member` |
| `miscutils/seedrng.c` | `/usr/include/sys/random.h:26:9 redefinition of macro 'GRND_NONBLOCK'` |
| `miscutils/time.c` | `416:8 expected an expression, found 'if'` |
| `miscutils/ubi_tools.c` | `120:25 incomplete object type` |
| `networking/dnsd.c` | `77:16 expected ';', found '__attribute__'` |
| `networking/ftpd.c` | `704:27 expected an expression, found 'if'` |
| `networking/httpd.c` | `724:14 call to undeclared function 'alloca'` |
| `networking/ifplugd.c` | `272:15 incomplete object type` |
| `networking/ifupdown.c` | `1238:8 expected an expression, found 'if'` |
| `networking/inetd.c` | `1577:26 call to undeclared function 'alloca'` |
| `networking/libiproute/iplink.c` | `324:13 incomplete object type` |
| `networking/libiproute/ipneigh.c` | `104:29 incomplete object type` |
| `networking/libiproute/iproute.c` | `/usr/include/linux/version.h:2:9 redefinition of macro 'KERNEL_VERSION'` |
| `networking/libiproute/iprule.c` | `/usr/include/linux/version.h:2:9 redefinition of macro 'KERNEL_VERSION'` |
| `networking/nbd-client.c` | `200:18 call to undeclared function '__bswap_64'` |
| `networking/nc.c` | `networking/nc_bloaty.c:420:8 expected an expression, found 'if'` |
| `networking/nslookup.c` | `732:6 call to undeclared function 'ns_initparse'` |
| `networking/tls.c` | `686:24 call to undeclared function '__bswap_64'` |
| `networking/tls_aes.c` | `150:17 expected an initialized integer in statement expression` |
| `networking/tls_aesgcm.c` | `91:24 call to undeclared function '__bswap_64'` |
| `networking/tls_sp_c32.c` | `55:3 expected ';', found '__attribute__'` |
| `networking/traceroute.c` | `383:27 expected ';', found '__attribute__'` |
| `networking/udhcp/dhcpd.c` | `471:15 call to undeclared function '__bswap_64'` |
| `networking/udhcp/dumpleases.c` | `66:15 call to undeclared function '__bswap_64'` |
| `networking/wget.c` | `276:48 expected ';', found '__attribute__'` |
| `procps/top.c` | `1303:43 incompatible types in conversion` |
| `runit/runsv.c` | `runit/runit_lib.h:34:21 expected ';', found '__attribute__'` |
| `runit/runsvdir.c` | `runit/runit_lib.h:34:21 expected ';', found '__attribute__'` |
| `runit/sv.c` | `runit/runit_lib.h:34:21 expected ';', found '__attribute__'` |
| `runit/svlogd.c` | `runit/runit_lib.h:34:21 expected ';', found '__attribute__'` |
| `shell/ash.c` | `2276:38 expected an expression, found ':'` |
| `shell/hush.c` | `7665:27 expected an expression, found 'if'` |
| `shell/math.c` | `679:26 call to undeclared function 'alloca'` |
| `sysklogd/syslogd_and_logger.c` | `53:45 use of undeclared variable 'prioritynames'` |
| `util-linux/acpid.c` | `174:10 incomplete object type` |
| `util-linux/hwclock.c` | `198:2 'return' with a value in a void function` |
| `util-linux/readprofile.c` | `149:11 call to undeclared function '__bswap_16'` |
| `util-linux/script.c` | `133:14 expected an expression, found 'if'` |
| `util-linux/volume_id/cramfs.c` | `55:19 call to undeclared function '__bswap_32'` |
| `util-linux/volume_id/hfs.c` | `199:22 call to undeclared function '__bswap_32'` |
| `util-linux/volume_id/sysv.c` | `105:64 call to undeclared function '__bswap_32'` |

## Step 39 (508/571)

`archival/bzip2.c`, `archival/libarchive/decompress_gunzip.c`, `archival/unzip.c`,
`networking/dnsd.c`, `networking/traceroute.c`, `runit/runsvdir.c`, `runit/svlogd.c`.

Valid and truncated ZIP files matched gcc. GDB entered `unzip_main`
and `inflate_unzip` in the two new archive objects.

| Source | First error |
|---|---|
| `libbb/pw_encrypt.c` | `libbb/pw_encrypt_sha.c:95:12 incompatible types in conversion` |
| `networking/tls_sp_c32.c` | `86:26 call to undeclared function '__bswap_64'` |
| `networking/wget.c` | `696:8 expected an expression, found 'if'` |
| `runit/runsv.c` | `252:21 call to undeclared function '__bswap_64'` |
| `runit/sv.c` | `319:14 call to undeclared function '__bswap_64'` |

## Step 40 (511/571)

`findutils/find.c`, `libbb/loop.c`, `networking/libiproute/iprule.c`.

The find test entered `find_main`. The two Linux header conflicts
cleared. The remaining users now need a declaration or a complete type.

| Source | First error |
|---|---|
| `miscutils/seedrng.c` | `106:8 call to undeclared function 'getrandom'` |
| `networking/libiproute/iproute.c` | `310:49 incomplete object type` |

## Step 41 (531/571)

`archival/libarchive/data_extract_to_command.c`,
`archival/libarchive/open_transformer.c`, `archival/tar.c`, `coreutils/timeout.c`,
`debianutils/start_stop_daemon.c`, `editors/vi.c`, `init/bootchartd.c`,
`libbb/appletlib.c`, `libbb/duration.c`, `libbb/xfuncs_printf.c`,
`loginutils/login.c`, `mailutils/mail.c`, `miscutils/conspy.c`,
`miscutils/crontab.c`, `miscutils/fbsplash.c`, `miscutils/time.c`,
`networking/ftpd.c`, `networking/ifupdown.c`, `networking/nc.c`,
`util-linux/script.c`.

GDB reached `libbb/appletlib.o`, `libbb/xfuncs_printf.o` and
`archival/libarchive/open_transformer.o`. The unaligned AES read now
reaches a byte swap. Two sources exposed GNU comma pasting.

| Source | First error |
|---|---|
| `networking/tls_aes.c` | `150:17 call to undeclared function '__bswap_32'` |
| `networking/wget.c` | `1225:4 pasting ',' and 'target' does not form a preprocessing token` |
| `shell/ash.c` | `2976:2 pasting ',' and 'dest' does not form a preprocessing token` |
| `shell/hush.c` | `11612:13 call to undeclared function 'alloca'` |

## Step 42 (554/571)

`coreutils/dd.c`, `loginutils/vlock.c`, `miscutils/seedrng.c`,
`miscutils/ubi_tools.c`, `networking/ifplugd.c`, `networking/libiproute/ipneigh.c`,
`networking/libiproute/iproute.c`, `networking/nbd-client.c`,
`networking/nslookup.c`, `networking/tls.c`, `networking/tls_aes.c`,
`networking/tls_aesgcm.c`, `networking/tls_sp_c32.c`, `networking/udhcp/dhcpd.c`,
`networking/udhcp/dumpleases.c`, `runit/runsv.c`, `runit/sv.c`,
`sysklogd/syslogd_and_logger.c`, `util-linux/acpid.c`, `util-linux/readprofile.c`,
`util-linux/volume_id/cramfs.c`, `util-linux/volume_id/hfs.c`,
`util-linux/volume_id/sysv.c`.

GDB reached `dd_main` on 769 binary bytes. Swapped bytes, cksum, MD5
and SHA-256 matched gcc. The latter two still use gcc objects. The
remaining incomplete type in iplink is `void` in pointer arithmetic,
not a missing Linux record.

| Source | First error |
|---|---|
| `libbb/hash_md5_sha.c` | `1316:28 use of undeclared variable 'sha1_process_block64_shaNI'` |

## Step 43 (560/571)

`libbb/getopt32.c`, `libbb/xconnect.c`, `libpwdgrp/uidgid_get.c`,
`networking/inetd.c`, `shell/hush.c`, `shell/math.c`.

Shell arithmetic, assignment and division by zero matched gcc. GDB
entered `arith` in `shell/math.o` and both option parsers in
`libbb/getopt32.o`. The shell itself still needs GNU comma pasting.

| Source | First error |
|---|---|
| `networking/httpd.c` | `1177:3 'return' with a value in a void function` |

## Step 44 (571/571)

`coreutils/md5_sha1_sum.c`, `libbb/hash_md5_sha.c`, `libbb/pw_encrypt.c`,
`libbb/unicode.c`, `miscutils/hdparm.c`, `networking/httpd.c`,
`networking/libiproute/iplink.c`, `networking/wget.c`, `procps/top.c`, `shell/ash.c`,
`util-linux/hwclock.c`.

GDB reached `ash_main`, `md5_sha1_sum_main` and the MD5 and SHA code
in `libbb/hash_md5_sha.o`. The unmodified hash source guards a prototype
with `__GNUC__` but references the assembly symbol outside that guard.
The forced-include wrapper supplies only its external declaration.
kqcc takes the portable C hashing path. Kbuild supplies the original
assembly objects.

## Step 45 (571/571)

No new sources or errors. The test required every C object, compared
archive payloads in member order and checked the applet partial link.
All 402 applet names matched. The command suite now also exercises
`ash` pipelines, search success and failure and a compressed tar round
trip. Extraction preserved both binary data and a filename with a space.
