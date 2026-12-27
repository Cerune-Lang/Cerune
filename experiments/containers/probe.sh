echo stage=kit >&3
. /etc/os-release
echo "$PRETTY_NAME" > out/os
uname -m > out/arch
ldd --version 2>&1 | head -n 2 > out/ldd
for file in /etc/debian_version /etc/alpine-release; do
    if test -f "$file" && test "$ID" != ubuntu; then cat "$file" >out/release; fi
done
test -x ./cerune
status=0
./cerune --version >out/version 2>error || status=$?
echo "$status" >out/status
if test -e /lib64/ld-linux-x86-64.so.2; then
    echo yes >out/gnu
    sha256sum /lib64/ld-linux-x86-64.so.2 /lib/x86_64-linux-gnu/libc.so.6 /lib/x86_64-linux-gnu/libm.so.6 >out/libs
else
    echo no >out/gnu
    sha256sum /lib/ld-musl-x86_64.so.1 >out/libs
fi
if test "$status" != 0; then exit 0; fi
test ! -s error
echo stage=emit >&3
target=x86_64-unknown-linux-gnu
for kind in c wat; do
    ./cerune "emit-$kind" calls.ceru -o "out/program.$kind"
done
for kind in llvm qbe; do
    ./cerune "emit-$kind" calls.ceru --target "$target" -o "out/program.$kind"
done
./cerune emit-asm calls.ceru --target "$target" -o out/program.s
./cerune emit-obj calls.ceru --target "$target" -o out/program.o

echo stage=save >&3
for kind in ir vm; do
    for sample in generic stop; do
        ./cerune build "$kind" "$sample.ceru" --include-sources -o "out/$sample.$kind"
    done
done
