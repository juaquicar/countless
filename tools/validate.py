#!/usr/bin/env python3
"""Count every model of the SoftVarE feature-model benchmark and compare the
result with the published log10 of its number of configurations.

usage: validate.py BENCHMARK_DIR [TIMEOUT_S] > results.csv
"""
import csv, json, os, subprocess, sys, concurrent.futures as cf

root = sys.argv[1]
timeout = float(sys.argv[2]) if len(sys.argv) > 2 else 60
exe = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "target", "release", "countless")
rows = list(csv.DictReader(open(os.path.join(root, "statistics", "Complete.csv")), delimiter=";"))

def uvl_path(r):
    p = r["Path"]
    cands = [os.path.join(root, "feature_models", "uvl", os.path.splitext(p.split("original/", 1)[-1])[0] + ".uvl")]
    for c in cands:
        if os.path.exists(c):
            return c
    return None

def run(r):
    p = uvl_path(r)
    if not p:
        return None
    try:
        out = subprocess.run([exe, "count", p, "--json"], capture_output=True, text=True, timeout=timeout)
        j = json.loads(out.stdout) if out.returncode == 0 else {"error": out.stderr.strip()[:80]}
    except subprocess.TimeoutExpired:
        j = {"error": "timeout"}
    except Exception as e:
        j = {"error": str(e)[:80]}
    return r, p, j

w = csv.writer(sys.stdout)
w.writerow(["path", "features", "published_log10", "our_log10", "seconds", "nodes", "status"])
with cf.ThreadPoolExecutor(os.cpu_count()) as ex:
    for res in ex.map(run, rows):
        if not res:
            continue
        r, p, j = res
        pub = r.get("NumberOfValidConfigurationsLog", "")
        rel = os.path.relpath(p, root)
        if "error" in j:
            w.writerow([rel, r["NumberOfFeatures"], pub, "", "", "", j["error"]])
        else:
            ok = ""
            try:
                ok = "match" if abs(float(pub) - j["log10"]) <= 1.0 else "MISMATCH"
            except ValueError:
                ok = "no-reference"
            w.writerow([rel, j["features"], pub, round(j["log10"], 4), j["seconds"], j["nodes"], ok])
        sys.stdout.flush()
