"""Compare Sashimi objects and Symnexa's linked bytes using only public examples."""

import os
import struct
from pathlib import Path

import engine
import projects
from checks import expect


FILES = {
    "Sashimi/cerune": ("object_pair.ceru", "object.ceru", "x64.ceru", "labels.ceru"),
    "Symnexa/examples/pc32": ("pair.ceru", "lib/pair_link.ceru", "lib/elf.ceru",
                              "lib/pc32.ceru", "lib/image.ceru"),
}


def collect(root: Path):
    root = Path(os.path.abspath(root))
    try:
        return {f"{project}/{name}": projects.read_input(root, f"{project}/{name}")
                for project, names in FILES.items() for name in names}
    except (OSError, RuntimeError):
        raise ValueError("Cannot read the public Sashimi and Symnexa examples") from None


GENERATE = """\
for route in hir mir ssa vm; do
    set --
    case "$route" in
        hir) program=run ;;
        mir) program=run-mir ;;
        ssa) program=run-mir; set -- --ssa ;;
        vm) program=run-vm ;;
    esac
    echo stage=sashimi-$route >&3
    mkdir pair-$route
    ./cerune "$program" Sashimi/cerune/object_pair.ceru "$@" --file-root pair-$route > "out/$route-report"
    for file in first.o second.o; do
        cp "pair-$route/$file" "out/$route-$file"
    done
    for order in forward reverse; do
        echo stage=symnexa-$route-$order >&3
        dir=$route-$order
        mkdir "$dir"
        if test "$order" = forward; then a=first; b=second; else a=second; b=first; fi
        cp "pair-$route/$a.o" "$dir/first.o"
        cp "pair-$route/$b.o" "$dir/second.o"
        ./cerune "$program" Symnexa/examples/pc32/pair.ceru "$@" --file-root "$dir" > "out/$dir-entry"
        cp "$dir/text.bin" "out/$dir-text"
    done
done
"""

# Only pass these two reviewed ELF objects and their exact linked instructions to cc.
OBJECTS = {
    "first.o": "a7ef32cc572c041941606509d6e67949cc7675b30c0cefbaf51a669e456f93d7",
    "second.o": "4dfc835253249f7de806a3066724fd7962d39999cd6c49c7595e2c505ccd6a85",
}
TEXT_BASE = 0xFFFFFFFF80001000
# movabs $37, %rax / jmp over movabs $1, %rax / ret
ANSWER = bytes.fromhex("48 b8 25 00 00 00 00 00 00 00 e9 0a 00 00 00 48 b8 01 00 00 00 00 00 00 00 c3")
# Order -> offsets of main and ribune_answer, both 16-byte aligned.
LAYOUT = {"forward": (0, 16), "reverse": (32, 0)}


def verify(out):
    files = {}
    observations = {}
    for route in projects.ROUTES:
        for name, digest in OBJECTS.items():
            data = out[f"{route}-{name}"]
            expect(engine.sha(data), digest, f"{route} {name}")
            files[name] = data
        expect(out[route + "-report"], out["hir-report"], route + " Sashimi report")
        for order, (entry, target) in LAYOUT.items():
            key = f"{route}-{order}"
            displacement = target - (entry + 5)
            expect(out[key + "-entry"], f"{TEXT_BASE + entry}\n{displacement}\n".encode(), key + " entry")
            expected = bytearray(max(entry + 5, target + len(ANSWER)))
            expected[target:target + len(ANSWER)] = ANSWER
            struct.pack_into("<Bi", expected, entry, 0xE9, displacement)
            data = out[key + "-text"]
            expect(data, bytes(expected), key + " linked text")
            files[order + ".bin"] = data
            observations[order] = {"entry_offset": entry, "displacement": displacement,
                                   "text_sha256": engine.sha(data)}
    return files, {"objects": OBJECTS, "report_sha256": engine.sha(out["hir-report"]), "orders": observations}


# objcopy names the public function inside the relocated section. The input
# contains only relative branches, so cc can place the entire section anywhere.
LINK = """\
echo stage=object-pair-link >&3
for order in forward reverse; do
    if test "$order" = forward; then
        set -- first.o second.o
        entry=0
    else
        set -- second.o first.o
        entry=32
    fi
    cc -Wl,-z,noexecstack "$@" -o "out/cc-$order"
    objcopy -I binary -O elf64-x86-64 --rename-section .data=.text,alloc,load,readonly,code,contents \\
        --add-symbol "main=.text:$entry,global,function" "$order.bin" "$order.o"
    nm -P -t d "$order.o" | awk '/^main T / {print $3}' >"out/main-$order"
    objcopy -O binary --only-section=.text "$order.o" check.bin
    cmp "$order.bin" check.bin
    cc -Wl,-z,noexecstack "$order.o" -o "out/symnexa-$order"
done
"""

EXECUTE = """\
for program in cc-forward cc-reverse symnexa-forward symnexa-reverse; do
    echo "stage=run-$program" >&3
    status=0
    "./bin/$program" || status=$?
    echo "$status" > "out/$program"
done
"""

PROGRAMS = ("cc-forward", "cc-reverse", "symnexa-forward", "symnexa-reverse")


def check_entries(linked):
    # The reverse layout would also return 37 if main incorrectly named the provider.
    for order, (entry, _) in LAYOUT.items():
        expect(linked["main-" + order], f"{entry}\n".encode(), order + " public main")


def check_exits(ran):
    expect(ran, {name: b"37\n" for name in PROGRAMS}, "object pair exits")


def link_and_run(name, builder, files):
    linked = engine.run(builder, files, LINK, name + " object-pair link")
    check_entries(linked)
    binaries = {"bin/" + key: linked[key] for key in PROGRAMS}
    ran = engine.run(engine.BASES[name], binaries, EXECUTE, name + " object-pair execution")
    check_exits(ran)
    return {key: {"sha256": engine.sha(linked[key]), "exit": int(ran[key])} for key in PROGRAMS}
