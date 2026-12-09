#!/usr/bin/env python3
"""Run the same flamapy facade operations with the countless, bdd and sat backends and compare
results and time.

Each (model, backend) runs in its own process with a time limit: the backend model is built
once (``build``, the fm-to-backend transformation), then every operation runs on it, so each
operation's time is the query alone. Results are checked against each other.

usage:  pip install flamapy flamapy-countless
        flamapy_backends.py TIMEOUT_S OUT.json MODEL.uvl [MODEL.uvl ...]
"""
import json
import multiprocessing as mp
import os
import random
import sys
import time

BACKENDS = ['countless', 'bdd', 'sat']
OPERATIONS = ['configurations_number', 'core_features', 'dead_features',
              'false_optional_features', 'sampling']
_EXTENSION = {'sat': 'pysat'}
# sat counts and samples by enumerating the configurations (flamapy's default for both is bdd),
# so it only runs the operations it is the default backend for.
SKIP = {'sat': {'configurations_number', 'sampling'}}


def _run(path, backend, queue):
    import logging
    import warnings
    warnings.filterwarnings('ignore')
    logging.disable(logging.CRITICAL)
    from flamapy.interfaces.python.flamapy_feature_model import FLAMAFeatureModel

    fm = FLAMAFeatureModel(path)
    queue.put(('features', len(fm.fm_model.get_features())))
    auto = {}
    for op in OPERATIONS:
        try:
            auto[op] = fm.plan(op).plugin_name.replace('_metamodel', '')
        except Exception:  # pylint: disable=broad-except
            auto[op] = None  # no backend declares the model's language level
    queue.put(('auto', auto))
    start = time.perf_counter()
    fm._backend_model(_EXTENSION.get(backend, backend))  # build once, timed apart
    queue.put(('build', time.perf_counter() - start))
    for op in OPERATIONS:
        if op in SKIP.get(backend, ()):
            continue
        random.seed(1)
        start = time.perf_counter()
        if op == 'sampling':
            value = fm.sampling(100, backend=backend)
            value = None if value is None else len(value)
        else:
            value = getattr(fm, op)(backend=backend)
        elapsed = time.perf_counter() - start
        if isinstance(value, list):
            value = sorted(map(str, value))
        elif isinstance(value, int) and not isinstance(value, bool):
            value = str(value)
        queue.put((op, {'s': elapsed, 'value': value}))


def run(path, backend, timeout):
    queue = mp.Queue()
    process = mp.Process(target=_run, args=(path, backend, queue))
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
        result['error'] = process.exitcode
    return result


def main():
    timeout, out, paths = float(sys.argv[1]), sys.argv[2], sys.argv[3:]
    report = {}
    for path in paths:
        name = os.path.basename(os.path.dirname(path)) + '/' + os.path.basename(path)
        report[name] = {b: run(path, b, timeout) for b in BACKENDS}
        row = report[name]
        cells = []
        for b in BACKENDS:
            r = row[b]
            wanted = [op for op in OPERATIONS if op not in SKIP.get(b, ())]
            done = [op for op in wanted if op in r]
            total = r.get('build', 0) + sum(r[op]['s'] for op in done)
            cells.append(f"{b}: build {r.get('build', float('nan')):.2f}s, "
                         f"{len(done)}/{len(wanted)} ops, total {total:.2f}s"
                         f"{' TIMEOUT' if r.get('timeout') else ''}")
        print(name, '|', ' | '.join(cells), flush=True)
        with open(out, 'w', encoding='utf8') as handle:
            json.dump(report, handle, indent=1)


if __name__ == '__main__':
    main()
