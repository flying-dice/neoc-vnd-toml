"""Warm paired HTTP request timings; validation happens after the timed response.

The timings are reported, never asserted: shared CI runners vary too much from run to run for a
fixed ratio to gate a pull request."""
import http.client
import json
import os
from pathlib import Path
import statistics
import sys
import time
import tomllib
from urllib.parse import urlsplit

def trial(connection, payload, expected, count, encoded=False):
    elapsed = 0
    for _ in range(count):
        start = time.perf_counter_ns()
        connection.request("POST", "/rpc", payload, {"Content-Type": "application/json"})
        response = connection.getresponse()
        body = response.read()
        elapsed += time.perf_counter_ns() - start
        reply = json.loads(body)
        if encoded:
            reply["result"] = tomllib.loads(reply["result"])
        if response.status != 200 or reply != expected:
            raise ValueError("Unexpected response to timed RPC")
    return elapsed / count

def main(native, resty, text, jobs, operation):
    urls = [urlsplit(url) for url in (native, resty)]
    connections = [http.client.HTTPConnection(url.hostname, url.port, timeout=10) for url in urls]
    queue = dict(jobs=json.loads(jobs))
    encoded = operation in {"encode", "encode_to", "encode_pretty"}
    params = dict(value=queue) if encoded else dict(text=text)
    def request(method, params):
        return json.dumps(dict(jsonrpc="2.0", id=1, method=method, params=params)).encode()
    full = dict(jsonrpc="2.0", id=1, result=queue)
    one = dict(jsonrpc="2.0", id=1, result=1)
    requests = {
        "emptyReturnOne": (request("bench.return_one", {}), one, False),
        "fullReturnOne": (request("bench.return_one", params), one, False),
        "cachedResult": (request("bench.cached", params), full, encoded),
        operation: (request("toml." + operation, params), full, encoded),
    }
    samples = {name: [] for name in requests}
    names = list(requests)
    try:
        for conn in connections:
            trial(conn, request("bench.prime." + operation, params), full, 1, encoded)
            for payload, expected, parse_text in requests.values():
                trial(conn, payload, expected, 10, parse_text)
        for i in range(8):
            # Rotate the workloads and alternate the runtime that measures each first.
            start = i % len(names)
            for name in names[start:] + names[:start]:
                payload, expected, parse_text = requests[name]
                pair = [0, 0]
                for side in ((0, 1) if i % 2 == 0 else (1, 0)):
                    pair[side] = trial(connections[side], payload, expected, 25, parse_text)
                samples[name].append(dict(nativeNs=pair[0], openRestyNs=pair[1], ratio=pair[0] / pair[1]))
    finally:
        for conn in connections:
            conn.close()
    median_ratio = statistics.median(p["ratio"] for p in samples[operation])
    # Subtract each side's cached-result control from the same trial: what remains is the TOML
    # codec and its Luau conversion, without the HTTP server and JSON handling on either side.
    net = []
    for op, cached in zip(samples[operation], samples["cachedResult"]):
        native_ns = op["nativeNs"] - cached["nativeNs"]
        resty_ns = op["openRestyNs"] - cached["openRestyNs"]
        net.append(dict(nativeNs=native_ns, openRestyNs=resty_ns,
                        ratio=native_ns / resty_ns if native_ns > 0 and resty_ns > 0 else None))
    ratios = [p["ratio"] for p in net if p["ratio"] is not None]
    net_ratio = statistics.median(ratios) if len(ratios) > len(net) // 2 else None
    # The reporting band from the repository's performance-baseline convention; not a gate.
    if net_ratio is None:
        verdict = "inconclusive"
    elif 0.85 <= net_ratio <= 1.15:
        verdict = "within 15%"
    else:
        verdict = "native faster" if net_ratio < 0.85 else "OpenResty faster"
    result = json.dumps(dict(operation=operation, callsPerTrial=25, workloads=samples, codecNetOfCachedResult=net,
                             medianNativeOverOpenResty=median_ratio, medianCodecNativeOverOpenResty=net_ratio,
                             verdict=verdict))
    if directory := os.environ.get("TOML_TRIAL_RESULTS"):
        (Path(directory) / f"{operation}.json").write_text(result)
    print(result)

if __name__ == "__main__":
    main(*sys.argv[1:])
