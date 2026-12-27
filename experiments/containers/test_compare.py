"""Run on the host with Python's standard library. No Docker daemon required."""

import io
import json
import os
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import checks
import compare
import engine
import object_pair
import projects


class Comparison(unittest.TestCase):
    def test_pair_relocation_rejects_a_single_route_drift(self):
        answer = bytes.fromhex("48b82500000000000000e90a00000048b80100000000000000c3")
        forward = b"\xe9\x0b" + bytes(14) + answer
        reverse = answer + bytes(6) + bytes.fromhex("e9dbffffff")
        out = {}
        for route in projects.ROUTES:
            out.update({
                route + "-first.o": b"caller", route + "-second.o": b"provider",
                route + "-report": b"same report",
                route + "-forward-text": forward, route + "-reverse-text": reverse,
                route + "-forward-entry": b"18446744071562072064\n11\n",
                route + "-reverse-entry": b"18446744071562072096\n-37\n",
            })
        objects = {"first.o": engine.sha(b"caller"), "second.o": engine.sha(b"provider")}
        with patch.object(object_pair, "OBJECTS", objects):
            files, _ = object_pair.verify(out)
            self.assertEqual(files["reverse.bin"], reverse)
            for key, wrong in (("mir-second.o", b"changed"), ("hir-forward-text", forward[:-1]),
                               ("ssa-reverse-entry", out["ssa-forward-entry"]),
                               ("vm-reverse-text", reverse[:-4] + bytes(4))):
                with self.subTest(key=key), self.assertRaises(ValueError):
                    object_pair.verify({**out, key: wrong})

    def test_reverse_entry_must_reach_the_jump_even_when_the_answer_matches(self):
        entries = {"main-forward": b"0\n", "main-reverse": b"32\n"}
        object_pair.check_entries(entries)
        with self.assertRaises(ValueError):
            object_pair.check_entries({**entries, "main-reverse": b"0\n"})
        exits = {key: b"37\n" for key in object_pair.PROGRAMS}
        object_pair.check_exits(exits)
        with self.assertRaises(ValueError):
            object_pair.check_exits({**exits, "symnexa-reverse": b"0\n"})

    def test_array_limits_require_success_and_precise_stop_on_every_route(self):
        manifest = b"""[tests.exports]
stdin = '''
{}
{}
'''
"""
        inputs = projects.array_inputs(manifest)
        self.assertEqual(inputs["exports.stdin"], b"{}\n{}\n")
        self.assertEqual(inputs["array-exports.limit"], b"2032")
        self.assertEqual(json.loads(inputs["array.json"]), [7] * 4096)
        self.assertEqual(inputs["array-keep.limit"], b"196592")
        self.assertEqual(inputs["array-walk.limit"], b"8")
        out = {}
        for mode, (_, origin) in projects.ARRAY_LIMITS.items():
            for route in projects.ROUTES:
                name = f"project-array-{mode}-{route}"
                out[name + ".ok"] = b"match\n2\n" if mode == "exports" else b"4096\n"
                out[name + ".prior"] = b""
                out[name + ".exit"] = b"1\n"
                out[name + ".error"] = f"cerune: runtime-v1 code=allocation-limit-exceeded {origin}\n".encode()
        report = projects.verify_arrays(out)
        self.assertEqual(report["limits"]["keep"]["success_bytes"], 196592)
        self.assertEqual(report["limits"]["walk"]["stop_bytes"], 7)
        self.assertEqual(report["limits"]["exports"]["stop_bytes"], 2031)
        for key in out:
            with self.subTest(key=key):
                missing = out.copy()
                missing.pop(key)
                with self.assertRaises(ValueError):
                    projects.verify_arrays(missing)
                with self.assertRaises(ValueError):
                    projects.verify_arrays({**out, key: out[key] + b"x"})

    def test_exports_probe_requires_two_registered_input_lines(self):
        for manifest in (b"", b"tests.exports.stdin=1", b'tests.exports.stdin="one"', b"unexpected"):
            with self.subTest(manifest=manifest), self.assertRaises(ValueError):
                projects.array_inputs(manifest)

    def test_missing_loader_requires_all_observations(self):
        out = {"arch": b"x86_64\n", "status": b"127\n", "gnu": b"no\n", "version": b""}
        self.assertEqual(checks.startup("alpine", out), "missing-gnu-loader")
        for name, change in (("ubuntu", {}), ("alpine", {"gnu": b"yes\n"}),
                             ("alpine", {"status": b"126\n"}), ("alpine", {"version": b"ok\n"})):
            with self.assertRaises(ValueError):
                checks.startup(name, {**out, **change})

    def test_failure_keeps_earlier_output_and_site(self):
        source = compare.fixtures()["stop.ceru"]
        run = {"calls": checks.NORMAL, "generic": checks.GENERIC, "stop": checks.PRIOR, "exit": b"1\n",
               "error": b"cerune: runtime-v1 code=division-by-zero node=3 bytes=168..183\n",
               "missing-exit": b"1\n", "missing-stdout": b"",
               "missing-error": b"cerune: runtime-v1 code=ffi-load-failed node=1 bytes=75..96\n"}
        data = {f"{route}.{k}": v for route in projects.ROUTES for k, v in run.items()}
        checks.executions(data, source)
        for key, value in (("ssa.generic", checks.GENERIC.replace(b"\0", b"")), ("hir.stop", b""), ("mir.error", run["error"].replace(b"168", b"169")),
                           ("vm.missing-stdout", b"5\n"), ("ssa.missing-exit", b"0\n")):
            with self.assertRaises(ValueError):
                checks.executions({**data, key: value}, source)

    def test_replay_checks_both_formats_including_bytes_before_a_stop(self):
        inputs = compare.fixtures()
        images = {}
        outputs = {}
        for kind in ("ir", "vm"):
            for name, status, stdout, error in (
                ("generic", b"0\n", checks.GENERIC, b""),
                ("stop", b"1\n", checks.PRIOR,
                 b"cerune: runtime-v1 code=division-by-zero node=3 bytes=168..183\n"),
            ):
                key = f"{name}.{kind}"
                field = "format_version" if kind == "ir" else "vm_format_version"
                version = {"generic.ir": 26, "generic.vm": 21, "stop.ir": 11, "stop.vm": 6}[key]
                src = name + ".ceru"
                images[key] = json.dumps({field: version, "source_name": src,
                                          "source_text": inputs[src].decode()}).encode()
                outputs[key + ".exit"] = status
                outputs[key + ".stdout"] = stdout
                outputs[key + ".stderr"] = error
        report = checks.replay(images, outputs, inputs)
        self.assertEqual(set(report), set(images))
        for key, value in images.items():
            self.assertEqual(report[key]["image_sha256"], engine.sha(value))
            image = json.loads(value)
            for field in image:
                with self.subTest(key=key, field=field), self.assertRaises(ValueError):
                    changed = json.dumps({**image, field: None}).encode()
                    checks.replay({**images, key: changed}, outputs, inputs)
        for key, value in outputs.items():
            with self.subTest(key=key), self.assertRaises(ValueError):
                checks.replay(images, {**outputs, key: value + b"!"}, inputs)

    def test_observation_and_release_are_checked(self):
        source = compare.bindings()["bytes.ceru"]
        common = dict(schema="trace-v1", event="ffi-bytes", input=4, capacity=4,
                      node=1, file=1, start=94, end=134)
        first = dict(common, binding=3, owner="cerune", processed=4, written=4, copied=4,
                     code=0, release_code=None, status="ok")
        last = dict(common, binding=4, owner="c", processed=2, written=2, copied=2,
                    code=-7, release_code=0, status="ffi-call-failed")

        def trace(**changes):
            return (json.dumps(first) + "\n" + json.dumps({**last, **changes})).encode()

        out = {}
        for route in projects.ROUTES:
            out[route + ".bytes"] = out[route + ".bytes.observed"] = checks.FFI["bytes"]
            out[route + ".bytes.trace"] = trace()
        checks.ffi(out, "bytes", source)
        for key, value in (("vm.bytes.observed", b""), ("ssa.bytes.trace", trace(node=2))):
            with self.assertRaises(ValueError):
                checks.ffi({**out, key: value}, "bytes", source)
        for change in ({"release_code": None}, {"copied": 4}, {"status": "ok"}):
            with self.assertRaises(ValueError):
                checks.ffi({k: trace(**change) if k.endswith(".trace") else v for k, v in out.items()},
                           "bytes", source)

    def test_identical_count_calls_have_distinct_spans(self):
        calls = [
            dict(schema="trace-v1", event="ffi", file=0, status="ok", binding=binding,
                 node=node, argument_count=n, start=start, end=end)
            for binding, node, n, start, end in (
                (2, 1, 0, 172, 185), (0, 3, 6, 198, 245), (1, 12, 0, 252, 259), (2, 14, 0, 172, 185)
            )
        ]
        out = {}
        for route in projects.ROUTES:
            out[route + ".mixed"] = out[route + ".mixed.observed"] = checks.FFI["mixed"]
            out[route + ".mixed.trace"] = "\n".join(map(json.dumps, calls)).encode()
        with self.assertRaisesRegex(ValueError, "mixed span"):
            checks.ffi(out, "mixed", compare.bindings()["mixed.ceru"])

    def test_empty_emission_is_an_error_even_on_both_hosts(self):
        with self.assertRaises(ValueError):
            checks.artifacts({k: b"" for k in checks.ARTIFACTS})

    def test_invalid_toolchains_cannot_skip_linking(self):
        for text in ("null", "{}", "[]", '{"ubuntu": "foo"}'):
            with patch.object(Path, "read_text", return_value=text), self.assertRaises(ValueError):
                compare.toolchains(Path("links.json"))

    def test_archive_rejects_traversal_links_and_duplicates(self):
        for name in ("../x", "/etc/file", "bin/../file", "a\\b"):
            with self.assertRaises(ValueError):
                engine.pack({name: b"x"})
        for name, kind, count in (("../x", tarfile.REGTYPE, 1), ("link", tarfile.SYMTYPE, 1),
                                  ("out", tarfile.REGTYPE, 2)):
            stream = io.BytesIO()
            with tarfile.open(fileobj=stream, mode="w") as tar:
                for _ in range(count):
                    item = tarfile.TarInfo(name)
                    item.type = kind
                    tar.addfile(item)
            with self.assertRaises(ValueError):
                engine.unpack(stream.getvalue())

    def test_no_remote_engine_or_implicit_image_pull(self):
        with patch.dict(os.environ, {"DOCKER_HOST": "tcp://example.invalid:1234"}, clear=True), \
                patch.object(engine, "docker") as docker:
            with self.assertRaises(ValueError):
                engine.engine()
            docker.assert_not_called()
            docker.return_value = engine.pack({"ok": b"ok"})
            engine.run(engine.BASES["ubuntu"], {}, "true", "test")
            args = docker.call_args.args[0]
            for arg in ("--network=none", "--pull=never", "--user=65534:65534", "--read-only", "--rm"):
                self.assertIn(arg, args)
            self.assertFalse(any(a.startswith(("--mount", "-v", "--volume", "--privileged")) for a in args))

    def test_context_change_cannot_redirect_a_running_comparison(self):
        with patch.dict(os.environ, {"DOCKER_HOST": "unix:///local.sock"}, clear=True), \
                patch.object(engine, "_socket", None), patch("subprocess.run") as run:
            run.return_value.returncode = 0
            run.return_value.stdout = b"29.10.2"
            engine.engine()
            os.environ["DOCKER_CONTEXT"] = "other"
            engine.docker(["image", "inspect", engine.BASES["debian"]])
            self.assertEqual(run.call_args.args[0][1], "--host=unix:///local.sock")
            self.assertNotIn("DOCKER_CONTEXT", run.call_args.kwargs["env"])

    def test_luve_checks_every_route_and_the_complete_reply_stream(self):
        transcript = b'{"id":1}\n{"id":2}\n'
        files = {f"project-luve-exports-{route}.txt": transcript for route in projects.ROUTES}
        expected = engine.sha(transcript)
        with patch.object(projects, "LUVE_REPLIES_SHA256", expected):
            self.assertEqual(projects.verify_replies(files), dict.fromkeys(projects.ROUTES, expected))
            for route in projects.ROUTES:
                key = f"project-luve-exports-{route}.txt"
                changed = files.copy()
                del changed[key]
                with self.assertRaisesRegex(ValueError, route):
                    projects.verify_replies(changed)
                for data in (b'{"id":1}\n', b'{"id":2}\n{"id":1}\n', transcript + b"extra\n"):
                    with self.assertRaisesRegex(ValueError, route):
                        projects.verify_replies({**files, key: data})

    def test_project_inputs_use_explicit_files_and_keep_bytes(self):
        with tempfile.TemporaryDirectory() as folder, patch.object(projects, "FILES", {"App": ("a.ceru",)}):
            root = Path(folder).resolve()
            (root / "App").mkdir()
            (root / "App/.env").write_bytes(b"not an input")
            path = root / "App/a.ceru"
            with self.assertRaises(ValueError):
                projects.collect(root)
            path.write_bytes(b"a\r\n")
            self.assertEqual(projects.collect(root), {"apps/App/a.ceru": b"a\r\n"})
            path.write_bytes(b"x" * (projects.MAX_BYTES + 1))
            with self.assertRaises(ValueError):
                projects.collect(root)
        with self.assertRaisesRegex(ValueError, "luve-lock"):
            projects.verify({"project-luve-lock.txt": b"changed\n"})


if __name__ == "__main__":
    unittest.main()
