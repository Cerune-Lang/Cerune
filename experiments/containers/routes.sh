# Keep argv and stdin identical when lowering the array allowance by one byte.
check_array() {
    mode=$1
    source=$2
    input=$3
    shift 3
    limit=$(cat "array-$mode.limit")
    result=out/project-array-$mode-$route
    ./cerune "$command" "$source" --array-heap-limit "$limit" "$@" < "$input" > "$result.ok"
    status=0
    ./cerune "$command" "$source" --array-heap-limit "$((limit - 1))" --diagnostic-format runtime-v1 \
        "$@" < "$input" > "$result.prior" 2> "$result.error" || status=$?
    echo "$status" > "$result.exit"
}

# HIR, MIR, SSA and VM use the same inputs. Save stdout before the intentional stop.
echo stage=routes >&3
for route in hir mir ssa vm; do
    case "$route" in
        hir) set -- run ;;
        mir) set -- run-mir ;;
        ssa) set -- run-mir --ssa ;;
        vm)  set -- run-vm ;;
    esac
    command=$1
    shift
    if test -f libprobe.so; then
        cases="mixed bytes"
        config=bindings.json
    else
        if test -f array.json; then
            data=$(cat array.json)
            for mode in keep walk; do
                check_array "$mode" apps/Paletta/examples/array_space.ceru /dev/null "$@" -- "$mode" "$data"
            done
            check_array exports apps/Paletta/tests/exports.ceru exports.stdin "$@"
        fi
        ./cerune "$command" calls.ceru "$@" > "out/$route.calls"
        ./cerune "$command" generic.ceru "$@" > "out/$route.generic"
        status=0
        ./cerune "$command" stop.ceru "$@" --diagnostic-format runtime-v1 > "out/$route.stop" 2>"out/$route.error" || status=$?
        echo "$status" > "out/$route.exit"
        status=0
        ./cerune "$command" hypot.ceru "$@" --ffi-config absent.json --diagnostic-format runtime-v1 \
            > "out/$route.missing-stdout" 2>"out/$route.missing-error" || status=$?
        echo "$status" > "out/$route.missing-exit"
        cases=hypot
        config=math.json
    fi
    for case_name in $cases; do
        source=$case_name.ceru
        result=out/$route.$case_name
        ./cerune "$command" "$source" "$@" --ffi-config "$config" > "$result"
        ./cerune "$command" "$source" "$@" --ffi-config "$config" --trace "$result.trace" > "$result.observed"
    done
done
