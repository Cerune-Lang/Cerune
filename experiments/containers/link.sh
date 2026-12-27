echo stage=link >&3
cc -dumpfullversion >out/gcc
ld --version | head -n 1 >out/ld
cc -O2 program.c -lm -o out/from-c
# GNU ld records the input object name in .strtab. Avoid a random cc*.o on each run.
cc -c program.s -o assembled.o
cc assembled.o -lm -o out/from-asm
cc program.o -lm -o out/from-obj
if test -f tests/fixtures/ffi/probe.c; then
    cc -fPIC -shared tests/fixtures/ffi/probe.c -o out/libprobe.so
fi
for file in from-c from-asm from-obj; do
    readelf -lW "out/$file" | sed -n 's/.*Requesting program interpreter: \(.*\)\]/\1/p' > "out/$file.loader"
    readelf -dW "out/$file" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' > "out/$file.libs"
done
