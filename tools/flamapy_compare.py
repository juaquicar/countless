#!/usr/bin/env python3
"""Count the same models with flamapy (default backend) and with countless, and
compare results and time.

usage: flamapy_compare.py TIMEOUT_S MODEL.uvl [MODEL.uvl ...]   (needs `pip install flamapy`)
"""
import json, os, subprocess, sys, time, multiprocessing as mp

exe = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "target", "release", "countless")

def flama(path, q):
    try:
        from flamapy.interfaces.python.flamapy_feature_model import FLAMAFeatureModel
        t = time.perf_counter()
        fm = FLAMAFeatureModel(path)
        n = fm.configurations_number()
        q.put((str(n), time.perf_counter() - t))
    except Exception as e:
        q.put(("error", 0))

timeout = float(sys.argv[1])
print("model,features,countless_count,countless_s,flamapy_count,flamapy_s,agree")
for p in sys.argv[2:]:
    t = time.perf_counter()
    out = subprocess.run([exe, "count", p, "--json"], capture_output=True, text=True)
    ct = time.perf_counter() - t
    j = json.loads(out.stdout.replace("-inf", "null"))
    q = mp.Queue(); pr = mp.Process(target=flama, args=(p, q)); pr.start(); pr.join(timeout)
    if pr.is_alive():
        pr.kill(); fc, ft = "timeout", timeout
    else:
        fc, ft = q.get()
    agree = "yes" if fc == j["count"] else ("-" if not fc[:1].isdigit() else "NO")
    print(f"{os.path.basename(p)},{j['features']},{j['count'] if len(j['count'])<40 else '~1e'+str(int(j['log10']))},{ct:.3f},{fc if len(fc)<40 else '~1e'+str(len(fc)-1)},{ft:.3f},{agree}", flush=True)
