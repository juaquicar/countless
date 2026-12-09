#!/usr/bin/env python3
"""Sampling quality per backend.

car.uvl (240 configurations): N single-configuration draws, chi-square against uniform and
number of distinct configurations seen.
Larger models: one sampling(N) call; per-feature selection frequency against the exact
inclusion probability computed by countless (mean and max absolute deviation).

usage: flamapy_sampling.py OUT.json CAR.uvl N_CAR MODEL.uvl [...]
"""
import json
import logging
import multiprocessing as mp
import random
import sys
import time
import warnings

BACKENDS = ['countless', 'bdd', 'sat', 'sharpsat']
TIMEOUT = 300


def _selected(config):
    items = config.items() if isinstance(config, dict) else config.elements.items()
    return frozenset(str(k) for k, v in items if v)


def _fm(path):
    warnings.filterwarnings('ignore')
    logging.disable(logging.CRITICAL)
    from flamapy.interfaces.python.flamapy_feature_model import FLAMAFeatureModel
    return FLAMAFeatureModel(path)


def _kw(backend):
    return {'backend': backend, **({'allow_approximate': True} if backend == 'sharpsat' else {})}


def car_job(path, backend, n, queue):
    fm = _fm(path)
    counts = {}
    start = time.perf_counter()
    for i in range(n):
        random.seed(i)
        sample = fm.sampling(1, **_kw(backend))
        if not sample:
            continue
        key = _selected(sample[0])
        counts[key] = counts.get(key, 0) + 1
    queue.put({'s': time.perf_counter() - start, 'counts': sorted(counts.values(), reverse=True),
               'draws': sum(counts.values())})


def marg_job(path, backend, n, probs, queue):
    fm = _fm(path)
    fm.fm_model.canonical_hash()
    random.seed(7)
    start = time.perf_counter()
    sample = fm.sampling(n, **_kw(backend)) or []
    elapsed = time.perf_counter() - start
    freq = {f: 0 for f in probs}
    distinct = set()
    for config in sample:
        sel = _selected(config)
        distinct.add(sel)
        for f in sel:
            if f in freq:
                freq[f] += 1
    m = len(sample)
    dev = [abs(freq[f] / m - probs[f]) for f in probs] if m else []
    worst = sorted(probs, key=lambda f: -abs(freq[f] / m - probs[f]))[:5] if m else []
    queue.put({'s': elapsed, 'n': m, 'distinct': len(distinct),
               'mean_dev': sum(dev) / len(dev) if dev else None,
               'max_dev': max(dev) if dev else None,
               'worst': [(f, probs[f], freq[f] / m) for f in worst]})


def spawn(target, args):
    queue = mp.Queue()
    proc = mp.Process(target=target, args=(*args, queue))
    proc.start()
    proc.join(TIMEOUT)
    if proc.is_alive():
        proc.kill()
        return {'timeout': True}
    return queue.get() if not queue.empty() else {'error': proc.exitcode}


def main():
    out, car, n_car, models = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4:]
    report = {'car': {}, 'marginals': {}}
    for b in BACKENDS:
        report['car'][b] = r = spawn(car_job, (car, b, n_car))
        if 'counts' in r:
            expected = r['draws'] / 240
            seen = r['counts'] + [0] * (240 - len(r['counts']))
            r['chi2'] = sum((c - expected) ** 2 / expected for c in seen)
            r['distinct'] = len(r['counts'])
        print('car', b, {k: v for k, v in r.items() if k != 'counts'}, flush=True)
    for path in models:
        fm = _fm(path)
        from flamapy.metamodels.countless_metamodel.operations.countless_features import \
            feature_counts
        total, with_f = feature_counts(fm._backend_model('countless'))
        probs = {str(k): v / total for k, v in with_f.items()}
        name = path.rsplit('/', 1)[-1]
        report['marginals'][name] = {}
        for b in BACKENDS:
            r = spawn(marg_job, (path, b, 1000, probs))
            report['marginals'][name][b] = r
            print(name, b, {k: v for k, v in r.items() if k != 'worst'}, flush=True)
        json.dump(report, open(out, 'w'), indent=1)
    json.dump(report, open(out, 'w'), indent=1)


if __name__ == '__main__':
    main()
