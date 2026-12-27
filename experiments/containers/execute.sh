echo stage=linked >&3
for file in from-c from-asm from-obj; do
    "./bin/$file" >"out/$file"
done
status=0
test -x ./bin/ubuntu
./bin/ubuntu >out/ubuntu 2>error || status=$?
echo "$status" >out/status
if test "$status" = 0; then test ! -s error; fi
