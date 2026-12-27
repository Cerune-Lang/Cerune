# The other system supplies the images. Each includes its own source table.
echo stage=replay >&3
for sample in generic stop; do
    test ! -e "$sample.ceru"
    for kind in ir vm; do
        image="$sample.$kind"
        status=0
        ./cerune run-image "$kind" "$image" --diagnostic-format runtime-v1 \
            >"out/$image.stdout" 2>"out/$image.stderr" || status=$?
        echo "$status" >"out/$image.exit"
    done
done
