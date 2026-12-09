#!/usr/bin/env python3
"""Run the flamapy facade operations with every installed backend and compare results and time.

One process per (model, backend), with a time limit; the backend model is built once (timed
apart), then every operation the backend offers runs on it. Several processes run at once.

usage: flamapy_all_backends.py TIMEOUT_S WORKERS OUT.json MODEL.uvl [...]

needs:  pip install flamapy flamapy-countless (flamapy 2.9 pulls in bdd, sat, z3, sdd, dnnf,
        sharpsat). dnnf needs a d4 binary in FLAMAPY_D4_PATH; building d4 from source needs a
        default body for DAG::computeNbModels in DAG/DAG.hh to link.
Results for 12 models (300 s, 4 workers) in bench/flamapy_all_backends.json; report built
with tools/flamapy_report.py into bench/flamapy_backends_report.html.
"""
import json
import multiprocessing as mp
import os
import random
import sys
import time
import threading
from concurrent.futures import ThreadPoolExecutor

LOCK = threading.Lock()

OPS = {
    'countless': ['configurations_number', 'core_features', 'dead_features',
                  'false_optional_features', 'sampling'],
    'bdd': ['configurations_number', 'core_features', 'dead_features',
            'false_optional_features', 'sampling'],
    'sat': ['core_features', 'dead_features', 'false_optional_features'],
    'z3': ['core_features', 'dead_features', 'false_optional_features'],
    'sdd': ['configurations_number', 'core_features', 'dead_features'],
    'dnnf': ['configurations_number'],
    'sharpsat': ['configurations_number', 'sampling'],
}
EXTENSION = {'sat': 'pysat'}
APPROX = {'sharpsat'}


def _run(path, backend, queue):
    import logging
    import warnings
    warnings.filterwarnings('ignore')
    logging.disable(logging.CRITICAL)
    os.environ['FLAMAPY_RAISE_ERRORS'] = '1'
    from flamapy.interfaces.python.flamapy_feature_model import FLAMAFeatureModel

    start = time.perf_counter()
    fm = FLAMAFeatureModel(path)
    queue.put(('read', time.perf_counter() - start))
    queue.put(('features', len(fm.fm_model.get_features())))
    start = time.perf_counter()
    try:
        fm._backend_model(EXTENSION.get(backend, backend))
    except Exception as exc:  # pylint: disable=broad-except
        queue.put(('build_error', f'{type(exc).__name__}: {exc}'[:300]))
        return
    queue.put(('build', time.perf_counter() - start))
    fm.fm_model.canonical_hash()  # facade overhead charged to the first op; keep it untimed
    kwargs = {'backend': backend}
    if backend in APPROX:
        kwargs['allow_approximate'] = True
    for op in OPS[backend]:
        random.seed(1)
        start = time.perf_counter()
        try:
            if op == 'sampling':
                value = fm.sampling(100, **kwargs)
                value = None if value is None else len(value)
            else:
                value = getattr(fm, op)(**kwargs)
        except Exception as exc:  # pylint: disable=broad-except
            queue.put((op, {'s': time.perf_counter() - start,
                            'error': f'{type(exc).__name__}: {exc}'[:300]}))
            continue
        elapsed = time.perf_counter() - start
        if isinstance(value, list):
            value = sorted(map(str, value))
        elif isinstance(value, (int, float)) and not isinstance(value, bool):
            value = str(value)
        queue.put((op, {'s': elapsed, 'value': value}))


def run(path, backend, timeout):
    ctx = mp.get_context('fork')
    queue = ctx.Queue()
    process = ctx.Process(target=_run, args=(path, backend, queue))
    process.start()
    deadline = time.time() + timeout
    result = {}
    while process.is_alive() and time.time() < deadline:
        process.join(0.2)
        while not queue.empty():
            key, value = queue.get()
            result[key] = value
    while not queue.empty():
        key, value = queue.get()
        result[key] = value
    if process.is_alive():
        process.kill()
        result['timeout'] = True
    elif process.exitcode:
        result['crash'] = process.exitcode
    return result


def main():
    timeout, workers, out, paths = float(sys.argv[1]), int(sys.argv[2]), sys.argv[3], sys.argv[4:]
    report = {}
    if os.path.exists(out):
        report = json.load(open(out, encoding='utf8'))
    tasks = []
    for path in paths:
        name = os.path.basename(os.path.dirname(path)) + '/' + os.path.basename(path)
        for backend in OPS:
            if backend not in report.get(name, {}):
                tasks.append((name, path, backend))

    def job(task):
        name, path, backend = task
        res = run(path, backend, timeout)
        done = [op for op in OPS[backend] if op in res and 'value' in res[op]]
        print(f'{name} {backend}: {len(done)}/{len(OPS[backend])} ops'
              f"{' TIMEOUT' if res.get('timeout') else ''}"
              f"{' BUILD_ERR' if 'build_error' in res else ''}", flush=True)
        with LOCK:
            report.setdefault(name, {})[backend] = res
            with open(out, 'w', encoding='utf8') as handle:
                json.dump(report, handle, indent=1)

    with ThreadPoolExecutor(workers) as pool:
        list(pool.map(job, tasks))


if __name__ == '__main__':
    main()
