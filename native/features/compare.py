"""Start both loopback services, run the Karate catalog, and stop them."""
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import tempfile
import time
from contextlib import ExitStack
from sys import platform
from urllib.request import urlopen
from urllib.error import HTTPError, URLError

ROOT = Path(__file__).resolve().parents[1]

def port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]

def stop(process):
    if process.poll() is None:
        process.terminate()
        process.wait(timeout=10)

def start(stack, command, env, number):
    process = subprocess.Popen(command, env=env)
    stack.callback(stop, process)
    url = f"http://127.0.0.1:{number}"
    for _ in range(100):
        if process.poll() is not None:
            raise RuntimeError(f"{command[0]} exited with {process.returncode}")
        try:
            urlopen(url + "/rpc", timeout=0.2).close()
        except HTTPError:
            return url
        except URLError:
            time.sleep(0.05)
        else:
            return url
    raise RuntimeError(f"{command[0]} did not start")

def main():
    jar = Path(os.environ["KARATE_JAR"]).resolve(strict=True)
    resty_toml = Path(os.environ["OPENRESTY_TOML_LIB"]).resolve(strict=True)
    nginx = os.environ.get("OPENRESTY_BIN", "openresty")
    with tempfile.TemporaryDirectory() as tmp, ExitStack() as stack:
        prefix = Path(tmp)
        (prefix / "logs").mkdir()
        ext = "dylib" if platform == "darwin" else "so"
        shutil.copyfile(ROOT / f"target/release/libtoml.{ext}", prefix / f"toml.{ext}")
        host = ROOT / "host/target/release/toml-test-host"
        host_env = dict(os.environ, LUA_CPATH=f"{tmp}/?.{ext}")
        exports = set(subprocess.check_output([host, "--allow-toml", ROOT / "checks/exports.luau"],
                                              env=host_env, text=True).splitlines())
        number = port()
        native = start(stack, [host, "--allow-toml", "--serve", str(number)], host_env, number)
        number = port()
        conf = prefix / "nginx.conf"
        conf.write_text(f'''daemon off;
master_process off;
error_log stderr warn;
env LUA_PATH;
env LUA_CPATH;
env OPENRESTY_TOML_LIB;
events {{ worker_connections 32; }}
http {{
    init_by_lua_block {{
        local path = assert(os.getenv("OPENRESTY_TOML_LIB"))
        local open = assert(package.loadlib(path, "luaopen_toml"))
        local toml = open("toml")
        assert(type(toml.load) == "function" and debug.getinfo(toml.load, "S").what == "C")
        assert(type(toml.dump_pretty) == "function", "build the documented pretty-print reference extension")
        package.loaded.toml = toml
        ngx.log(ngx.WARN, "benchmark loaded native luaopen_toml from ", path)
    }}
    access_log off;
    client_max_body_size 64k;
    client_body_buffer_size 64k;
    server {{
        listen 127.0.0.1:{number};
        location = /rpc {{ content_by_lua_file "{ROOT / 'features/openresty.lua'}"; }}
    }}
}}
''')
        env = dict(os.environ, OPENRESTY_TOML_LIB=str(resty_toml), LUA_PATH=str(ROOT / "features/?.lua") + ";" + os.environ.get("LUA_PATH", ";;"))
        resty = start(stack, [nginx, "-p", tmp + "/", "-c", conf], env, number)
        receipts = prefix / "workloads"
        receipts.mkdir()
        suite = subprocess.run(["java", f"-Dnative.url={native}", f"-Dopenresty.url={resty}", "-jar", jar,
                        "-T", "1", "-o", ROOT / "target/karate", ROOT / "features"], cwd=ROOT,
                       env=dict(os.environ, TOML_TRIAL_RESULTS=str(receipts)))
        results = {p.stem: json.loads(p.read_text()) for p in receipts.glob("*.json")}
        report = dict(exports=sorted(exports), workloads=results, karateExitCode=suite.returncode)
        (ROOT / "target/karate/api-coverage.json").write_text(json.dumps(report, indent=2))
        if not exports or set(results) != exports:
            raise SystemExit(f"Export/workload mismatch: missing {exports - results.keys()}, extra {results.keys() - exports}")
        summary = ["| Operation | Full RPC native/OpenResty | Codec native/OpenResty | Verdict |",
                   "|---|---:|---:|---|"]
        for name, result in sorted(results.items()):
            codec = result["medianCodecNativeOverOpenResty"]
            summary.append(f"| {name} | {result['medianNativeOverOpenResty']:.2f} | "
                           f"{'n/a' if codec is None else f'{codec:.2f}'} | {result['verdict']} |")
        text = "\n".join(["Median paired ratios (lower is faster for native; the story requires full RPC <= 1.0)", "", *summary, ""])
        (ROOT / "target/karate/timings.md").write_text(text)
        if step_summary := os.environ.get("GITHUB_STEP_SUMMARY"):
            with open(step_summary, "a") as out:
                out.write(text)
        print(text)
        suite.check_returncode()
        print(f"Verified an OpenResty workload for every installed export ({len(results)}/{len(exports)})")

if __name__ == "__main__":
    main()
