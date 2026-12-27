"""Run only reviewed fixtures on a local Docker Engine. No host directories are mounted."""

import hashlib
import io
import json
import os
import re
import subprocess
import tarfile
import uuid
from pathlib import Path

BASES = {
    "ubuntu": "ubuntu@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09",
    "debian": "debian@sha256:09afc6087a444deec19abd798c3329eb75ced50e45e37455e4fe638ef4bc84db",
    "alpine": "alpine@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e"
}
KIT_SHA256 = "b32ede7c739352f6bcb1277ce30f822b61a6e96ad259bb4e296458ab1678b068"
LIBC_DEPS = "apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install --no-install-recommends -y gcc libc6-dev binutils && apt-get clean"
MUSL_DEPS = "apk --repositories-file /dev/null -X https://dl-cdn.alpinelinux.org/alpine/v3.25/main add --no-cache gcc musl-dev binutils"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def compiler(archive: Path) -> bytes:
    if archive.stat().st_size != 25266180:
        raise ValueError("Expected the 0.12.0 x86_64 Linux GNU kit")
    data = archive.read_bytes()
    if sha(data) != KIT_SHA256:
        raise ValueError("Unexpected kit SHA-256")
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
        return tar.extractfile("cerune-kit/cerune").read()


_socket = None


def invoke(args, **options):
    if args[0] == "context":
        return subprocess.run(["docker", *args], **options)
    if not _socket:
        raise ValueError("Check the local Docker endpoint before running a job")
    env = os.environ.copy()
    for key in ("DOCKER_HOST", "DOCKER_CONTEXT", "BUILDX_BUILDER"):
        env.pop(key, None)
    return subprocess.run(["docker", "--host=" + _socket, *args], env=env, **options)


def docker(args, data=b"", seconds=30):
    result = invoke(args, input=data, capture_output=True, timeout=seconds)
    if result.returncode:
        stages = re.findall(rb"^stage=([a-z0-9_-]{1,32})$", result.stderr, re.M)
        stage = f" during {stages[-1].decode()}" if stages else ""
        raise ValueError(f"docker {args[0]} failed{stage} with exit {result.returncode}")
    return result.stdout


def engine():
    global _socket
    _socket = None
    # Refuse implicit transfers to a remote daemon, including via a named context.
    endpoint = os.environ.get("DOCKER_HOST") if not os.environ.get("DOCKER_CONTEXT") else None
    if not endpoint:
        endpoint = docker(["context", "inspect", "--format", "{{.Endpoints.docker.Host}}"]).decode().strip()
    if not endpoint.startswith(("unix:///", "npipe:////./pipe/")):
        raise ValueError("Select a local Docker socket or Windows named pipe")
    _socket = endpoint
    return docker(["version", "--format", "{{.Server.Version}}"]).decode().strip()


def inspect(ref, base):
    if ref != base and not re.fullmatch(r"sha256:[0-9a-f]{64}", ref):
        raise ValueError("Expected a toolchain image ID")
    info = json.loads(docker(["image", "inspect", ref]))[0]
    if info["Config"].get("Volumes") or (info["Os"], info["Architecture"]) != ("linux", "amd64"):
        raise ValueError("Expected linux/amd64 without volumes")
    if ref != base and (info["Id"] != ref or (info["Config"].get("Labels") or {}).get(
            "org.cerune.compare.base") != base):
        raise ValueError("Toolchain image does not match the base")
    return info["Id"]


def prepare():
    # Build from stdin, without a context or any project files.
    ids = {}
    for name, base in BASES.items():
        inspect(base, base)
        packages = MUSL_DEPS if name == "alpine" else LIBC_DEPS
        recipe = f"FROM {base}\nLABEL org.cerune.compare.base={base}\nRUN {packages}\n"
        image = docker(["build", "--platform=linux/amd64", "--pull=false", "--quiet", "-"],
                       recipe.encode(), seconds=360).decode().strip()
        ids[name] = inspect(image, base)
    return ids


def pack(files):
    buf = io.BytesIO()
    with tarfile.open(mode="w", fileobj=buf) as tar:
        for name, data in sorted(files.items()):
            if (not re.fullmatch(r"[a-zA-Z0-9_.-]+(?:/[a-zA-Z0-9_.-]+)*", name)
                    or set(name.split("/")) & {".", ".."}):
                raise ValueError("Invalid input name")
            item = tarfile.TarInfo(name)
            item.mode = 0o755 if name == "cerune" or name.startswith("bin/") else 0o644
            item.size = len(data)
            tar.addfile(item, io.BytesIO(data))
    return buf.getvalue()


def unpack(data):
    outputs = {}
    with tarfile.open(mode="r:", fileobj=io.BytesIO(data)) as tar:
        for item in tar:
            if item.isdir() and item.name == ".":
                continue
            name = item.name.removeprefix("./")
            if (not item.isfile() or not re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9_.-]*", name)
                    or name in outputs or item.size > 8 * 1024 * 1024 or len(outputs) >= 128):
                raise ValueError("Invalid output entry")
            outputs[name] = tar.extractfile(item).read()
    return outputs


def run(ref, files, script, label):
    name = "cerune-compare-" + uuid.uuid4().hex
    # Override Docker CLI proxy defaults for offline runs, including credentials in proxy URLs.
    proxies = [f"--env={key}=" for key in ("HTTP_PROXY", "HTTPS_PROXY", "FTP_PROXY", "NO_PROXY", "ALL_PROXY")]
    args = ["run", *proxies, *(s.lower() for s in proxies), "--rm", "-i", "--name", name, "--platform=linux/amd64", "--pull=never",
            "--network=none", "--read-only", "--cap-drop=ALL", "--security-opt=no-new-privileges",
            "--pids-limit=64", "--memory=768m", "--cpus=1", "--user=65534:65534",
            "--tmpfs", "/work:rw,exec,nosuid,nodev,size=160m,mode=1777",
            "--env", "TMPDIR=/work", "--env", "LC_ALL=C", "--entrypoint=/bin/sh", ref,
            "-ec", "cd /work && tar xf - && mkdir out && "
            "sh -eu task.sh </dev/null 3>&2 >log 2>&1 && test ! -s log && tar cf - -C out ."]
    try:
        return unpack(docker(args, pack({**files, "task.sh": script.encode()}), seconds=150))
    except (subprocess.TimeoutExpired, KeyboardInterrupt):
        invoke(["rm", "-f", name], capture_output=True, timeout=15)
        raise
    except ValueError as error:
        raise ValueError(f"{label}: {error}") from None
