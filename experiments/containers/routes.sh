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
        ./cerune "$command" calls.ceru "$@" > "out/$route.calls"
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
