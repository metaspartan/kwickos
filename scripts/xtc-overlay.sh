#!/bin/sh
set -eu
X=${1:?xtc tarball}
D=${XTC_DIR:-/opt/xtc}
apk add --no-cache build-base >/dev/null
T=$(gcc -dumpmachine)
GV=$(apk list -I gcc 2>/dev/null | awk '$1 ~ /^gcc-[0-9]/ {print substr($1, 5)}')
BV=$(apk list -I binutils 2>/dev/null | awk '$1 ~ /^binutils-[0-9]/ {print substr($1, 10)}')
GB=${GV%-r*}
want=$(printf 'gcc %s\nbinutils %s\ntarget %s' "$GV" "$BV" "$T")
have=$(tar -xzOf "$X" ./xtc-version 2>/dev/null || true)
if [ "$want" != "$have" ]; then
  echo "::warning::xtc-overlay: the native toolchain is for $(echo $have) but this container has $(echo $want); compiling under emulation"
  exit 0
fi
rm -rf "$D"; mkdir -p "$D"
tar -xzf "$X" -C "$D"
cp "$D/lib/ld-musl-x86_64.so.1" /lib/ld-musl-x86_64.so.1
ln -sf ld-musl-x86_64.so.1 /lib/libc.musl-x86_64.so.1
L=/usr/libexec/gcc/$T/$GB
TOOLS="as ld.bfd ar ranlib nm objcopy objdump strip readelf"
P=/tmp/xtc-probe
rm -rf "$P"; mkdir -p "$P/emul" "$P/native"
cat > "$P/p.c" <<'EOF'
#include <stdarg.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <pthread.h>
static _Thread_local int tl = 3;
static atomic_long counter;
struct s { char name[24]; double v; long n; };
static int cmp(const void *a, const void *b) { const struct s *x = a, *y = b; return (x->v > y->v) - (x->v < y->v); }
static int sum(int n, ...) { va_list ap; int t = 0; va_start(ap, n); while (n--) t += va_arg(ap, int); va_end(ap); return t; }
static const char *kind(int c) { switch (c) { case 0: return "zero"; case 1: return "one"; case 2: return "two"; case 3: return "three"; case 4: return "four"; case 5: return "five"; default: return "many"; } }
static void *work(void *a) { for (int i = 0; i < 1000; i++) atomic_fetch_add(&counter, (long)(size_t)a); tl++; return 0; }
int main(int argc, char **argv)
{
	struct s v[8];
	char buf[64];
	pthread_t th;
	for (int i = 0; i < 8; i++) { snprintf(v[i].name, sizeof v[i].name, "%s-%d", kind(i), i); v[i].v = sin(i * 0.7) * 100.0; v[i].n = i * 37L; }
	qsort(v, 8, sizeof v[0], cmp);
	pthread_create(&th, 0, work, (void *)2);
	pthread_join(th, 0);
	strncpy(buf, argc > 1 ? argv[1] : "kwick", sizeof buf - 1);
	buf[sizeof buf - 1] = 0;
	printf("%s %s %.3f %ld %d %d\n", buf, v[0].name, v[7].v, (long)atomic_load(&counter), sum(4, 1, 2, 3, 4), tl);
	return memcmp(buf, "x", 1) == 0;
}
EOF
cat > "$P/q.cc" <<'EOF'
#include <algorithm>
#include <map>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>
struct shape { virtual ~shape() = default; virtual double area() const = 0; };
struct sq : shape { double s; explicit sq(double v) : s(v) {} double area() const override { return s * s; } };
std::string report(const std::vector<int> &in)
{
	std::map<int, std::string> m;
	std::vector<std::unique_ptr<shape>> v;
	for (int i : in) { m[i] = std::to_string(i * 3); v.push_back(std::make_unique<sq>(i)); }
	std::sort(v.begin(), v.end(), [](auto &a, auto &b) { return a->area() > b->area(); });
	std::string r;
	for (auto &[k, s] : m) r += s + ":" + std::to_string(k) + ";";
	try { if (r.empty()) throw std::runtime_error("empty"); } catch (const std::exception &e) { r = e.what(); }
	return r + std::to_string(v.empty() ? 0.0 : v.front()->area());
}
EOF
cat > "$P/probe.sh" <<'EOF'
o=$1
F="-Os -pipe -fPIC -fstack-protector-strong -fstack-clash-protection -D_FORTIFY_SOURCE=2 -fno-asynchronous-unwind-tables -ffunction-sections -fdata-sections"
ld --verbose > "$o/ld-verbose"
as --version > "$o/as-version"
gcc -E -v -x c /dev/null 2>&1 | sed -n '/search starts here/,/End of search/p' > "$o/c-include"
g++ -E -v -x c++ /dev/null 2>&1 | sed -n '/search starts here/,/End of search/p' > "$o/cxx-include"
gcc $F -dM -E -x c /dev/null | sort > "$o/c-macros"
g++ -O2 -dM -E -x c++ /dev/null | sort > "$o/cxx-macros"
gcc $F -c p.c -o "$o/p.o"
gcc $F -S p.c -o "$o/p.s"
gcc -O2 -g -c p.c -o "$o/pg.o"
g++ -O2 -fPIC -c q.cc -o "$o/q.o"
gcc $F -o "$o/p-static" "$o/p.o" -static-pie -Wl,--gc-sections -Wl,-O1 -Wl,-z,relro,-z,now -Wl,-z,noexecstack -Wl,-z,pack-relative-relocs -lm
gcc -o "$o/p-dyn" "$o/pg.o" -lm
g++ -shared -o "$o/q.so" "$o/q.o"
gcc -r -nostdlib -o "$o/pr.o" "$o/p.o" "$o/q.o"
ar rcs "$o/l.a" "$o/p.o" "$o/q.o"
cp "$o/p-static" "$o/p-strip"
strip --strip-all "$o/p-strip"
objcopy --redefine-sym main=kwick_main "$o/p.o" "$o/p-ren.o"
"$o/p-static" probe > "$o/p-static.out"
EOF
cd "$P"
if ! sh -e "$P/probe.sh" "$P/emul" 2>"$P/err"; then
  cat "$P/err" | head -20
  echo "::warning::xtc-overlay: the probe does not build with the emulated toolchain; compiling under emulation"
  exit 0
fi
for b in cc1 cc1plus liblto_plugin.so; do cp "$L/$b" "$L/$b.emul"; cat "$D$L/$b" > "$L/$b"; done
for t in $TOOLS; do
  for f in "/usr/bin/$t" "/usr/$T/bin/$t"; do [ ! -f "$f" ] || cp "$f" "$f.emul"; done
done
for t in $TOOLS; do
  for f in "/usr/bin/$t" "/usr/$T/bin/$t"; do [ ! -f "$f" ] || cat "$D/usr/bin/$T-$t" > "$f"; done
done
if sh -e "$P/probe.sh" "$P/native" 2>"$P/err" && diff -r "$P/emul" "$P/native" >"$P/diff" 2>&1; then
  for b in cc1 cc1plus liblto_plugin.so; do rm -f "$L/$b.emul"; done
  for t in $TOOLS; do rm -f "/usr/bin/$t.emul" "/usr/$T/bin/$t.emul"; done
  rm -rf "$P"
  echo "xtc-overlay: $T gcc $GV and binutils $BV run natively (probe output identical to the emulated toolchain)"
else
  cat "$P/err" "$P/diff" | head -20
  for b in cc1 cc1plus liblto_plugin.so; do cat "$L/$b.emul" > "$L/$b"; rm -f "$L/$b.emul"; done
  for t in $TOOLS; do
    for f in "/usr/bin/$t" "/usr/$T/bin/$t"; do
      [ -f "$f.emul" ] || continue
      cat "$f.emul" > "$f"; rm -f "$f.emul"
    done
  done
  echo "::warning::xtc-overlay: the native toolchain output differs from the emulated one; compiling under emulation"
fi
