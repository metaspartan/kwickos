#!/bin/sh
set -eu
T=${1:?busybox source dir}
HERE=$(cd "$(dirname "$0")" && pwd)

cp -r "$HERE/overlay/." "$T/"
find "$T" -path "$T/coreutils/realpath.c" -exec sed -i 's/\r$//' {} +

grep -q 'KwickOS: GNU date formats' "$T/libbb/time.c" || perl -0pi -e '
s{(\t\t"%b %d %T %Y" "\\0"[^\n]*\n)}{$1\t\t/* KwickOS: GNU date formats */\n\t\t"%a %b %d %T UTC %Y" "\\0"\n\t\t"%a %b %d %T GMT %Y" "\\0"\n\t\t"%a %b %d %T %Y" "\\0"\n\t\t"%a, %d %b %Y %T %z" "\\0"\n\t\t"%Y-%m-%dT%T%z" "\\0"\n\t\t"%Y-%m-%dT%T" "\\0"\n\t\t"%d %b %Y" "\\0"\n}' "$T/libbb/time.c"
grep -q 'KwickOS: GNU date formats' "$T/libbb/time.c"

perl -0pi -e '
s{"color\\0" Optional_argument "\\xff",}{"color\\0" Optional_argument "\\xff"
\t\t"quiet\\0" No_argument "q" "silent\\0" No_argument "q" "invert-match\\0" No_argument "v"
\t\t"ignore-case\\0" No_argument "i" "count\\0" No_argument "c" "line-number\\0" No_argument "n"
\t\t"files-with-matches\\0" No_argument "l" "files-without-match\\0" No_argument "L"
\t\t"no-messages\\0" No_argument "s" "fixed-strings\\0" No_argument "F" "extended-regexp\\0" No_argument "E"
\t\t"word-regexp\\0" No_argument "w" "line-regexp\\0" No_argument "x" "only-matching\\0" No_argument "o"
\t\t"recursive\\0" No_argument "r" "dereference-recursive\\0" No_argument "R"
\t\t"with-filename\\0" No_argument "H" "no-filename\\0" No_argument "h" "text\\0" No_argument "a"
\t\t"regexp\\0" Required_argument "e" "file\\0" Required_argument "f" "max-count\\0" Required_argument "m"
\t\t"after-context\\0" Required_argument "A" "before-context\\0" Required_argument "B" "context\\0" Required_argument "C",}' "$T/findutils/grep.c"
grep -q '"invert-match' "$T/findutils/grep.c"

perl -0pi -e 's{opt = getopt32\(argv, "p:st:", &str_p, &str_t\);}{opt = getopt32long(argv, "p:st:i", "priority\\0" Required_argument "p" "stderr\\0" No_argument "s" "tag\\0" Required_argument "t" "id\\0" No_argument "i", &str_p, &str_t);}' "$T/sysklogd/logger.c"
grep -q '"priority' "$T/sysklogd/logger.c"

perl -0pi -e 's~IF_FEATURE_READLINK_FOLLOW\("fvsq"\)~IF_FEATURE_READLINK_FOLLOW("fvsqem")~; s~if \(opt & 2\) \{ /\* -f \*/\n\t\tbuf = xmalloc_realpath_coreutils\(argv\[optind\]\);~if (opt & (2|32|64)) { /* -f -e -m */\n\t\tbuf = xmalloc_realpath_coreutils(argv[optind]);\n\t\tif (!buf && (opt & 64)) { /* -m: missing components are fine */\n\t\t\tchar *cwd = argv[optind][0] == 0x2f ? NULL : xrealloc_getcwd_or_warn(NULL);\n\t\t\tbuf = cwd ? concat_path_file(cwd, argv[optind]) : xstrdup(argv[optind]);\n\t\t\tfree(cwd);\n\t\t}~' "$T/coreutils/readlink.c"
grep -q 'fvsqem' "$T/coreutils/readlink.c"
grep -q 'missing components are fine' "$T/coreutils/readlink.c"
W=$T/networking/wget.c
perl -0pi -e 's{\tif \(!\(option_mask32 & WGET_OPT_NO_CHECK_CERT\)\) \{\n\t\toption_mask32 \|= WGET_OPT_NO_CHECK_CERT;\n\t\tbb_simple_error_msg\("note: TLS certificate validation not implemented"\);\n\t\}\n}{\tif (!(option_mask32 & WGET_OPT_NO_CHECK_CERT))\n\t\tbb_error_msg_and_die("can\x27t verify the TLS certificate of %s: openssl is not installed. Run \x27apt install curl\x27 and use curl, or \x27apt install ca-certificates openssl\x27 so wget can verify it", host);\n}' "$W"
perl -0pi -e 's{(\tchar \*servername;\n\tint sp\[2\];\n\tint pid;\n)}{$1\tconst char *cafile = NULL;\n}; s{(\tstrrchr\(servername, \x27:\x27\)\[0\] = \x27\\0\x27;\n)}{$1\n\tif (!(option_mask32 & WGET_OPT_NO_CHECK_CERT) && executable_exists("openssl")) {\n\t\tcafile = getenv("SSL_CERT_FILE");\n\t\tif (!cafile)\n\t\t\tcafile = "/etc/ssl/certs/ca-certificates.crt";\n\t\tif (access(cafile, R_OK) != 0)\n\t\t\tbb_error_msg_and_die("can\x27t verify the TLS certificate of %s: %s is missing. Run \x27apt install ca-certificates\x27", servername, cafile);\n\t}\n}; s{char \*argv\[13\];}{char *argv[15];}; s{(\t\t\t\*argp\+\+ = \(char\*\)"-verify_return_error"; //\[9\]\n)}{$1\t\t\tif (cafile) {\n\t\t\t\t*argp++ = (char*)"-CAfile";\n\t\t\t\t*argp++ = (char*)cafile;\n\t\t\t}\n}; s{(\*argp\+\+ = \(char\*\)"-verify_ip"; //\[10\]\n\t\t\t\t\*argp\+\+ = \(char\*\))host;}{$1servername;}' "$W"
perl -0pi -e 's{(static char fgets_trim_sanitize\(FILE \*fp, const char \*fmt\)\n)}{static const char *tls_hint = "";\n\n$1}; s{bb_simple_perror_msg_and_die\("error getting response"\);}{bb_perror_msg_and_die("error getting response%s", tls_hint);}; s{(\t\tif \(access\(cafile, R_OK\) != 0\)\n[^\n]*\n)}{$1\t\ttls_hint = xasprintf(" (if %s\x27s TLS certificate was rejected, \x27openssl s_client -connect %s\x27 shows why)", servername, host);\n}' "$W"
patch -s -p1 --no-backup-if-mismatch -d "$T" < "$HERE/wget-https.patch"
perl -0pi -e 's~(\tconst char \*cafile = NULL;\n)~$1\tconst char *helper = "openssl";\n~; s~\tif \(!\(option_mask32 & WGET_OPT_NO_CHECK_CERT\) && executable_exists\("openssl"\)\) \{\n~\tif (!executable_exists("openssl") && access("/usr/lib/kwick/tls-connect", X_OK) == 0)\n\t\thelper = "/usr/lib/kwick/tls-connect";\n\tif (!(option_mask32 & WGET_OPT_NO_CHECK_CERT) && (helper[0] == \x27/\x27 || executable_exists("openssl"))) {\n~; s~\t\ttls_hint = xasprintf\(~\t\ttls_hint = helper[0] == \x27/\x27 ? xasprintf(" (if %s\x27s TLS certificate was rejected, \x27%s -connect %s -verify_return_error -verify_hostname %s </dev/null\x27 shows why)", servername, helper, host, servername) : xasprintf(~; s~argv\[0\] = \(char\*\)"openssl";~argv[0] = (char*)helper;~' "$W"
grep -q 'helper = "/usr/lib/kwick/tls-connect";' "$W"
grep -q 'argv\[0\] = (char\*)helper;' "$W"
grep -q 'helper\[0\] == .\/. ? xasprintf' "$W"
grep -q 'openssl is not installed' "$W"
grep -q 'error getting response%s", tls_hint' "$W"
grep -q 'tls_hint = .*xasprintf' "$W"
grep -q 'validation not implemented' "$W" && exit 1
grep -q '"-CAfile"' "$W"
grep -q 'char \*argv\[17\];' "$W"
grep -q 'bool tunnel' "$W"
grep -q 'bare_hostname(host)' "$W"
grep -q 'is missing. Run' "$W"
grep -q '(char\*)servername;' "$W"
echo "busybox: KwickOS patches applied"
