#!/usr/bin/env python3
"""Configurator-style workload: after building the backend model once,
(a) the inclusion probability of every feature, and
(b) 50 counts under random partial configurations (2 features fixed each).

countless: one circuit pass per query (feature_counts / configurations_number with partial).
bdd: the facade's feature_inclusion_probability (bdd) and configurations_number(partial).
dnnf: only (b) without partial support -> re-runs d4 per query on the whole model, reported
as the cost of one query x 50.

usage: flamapy_configurator.py OUT.json MODEL.uvl [...]
"""
import json
import logging
import multiprocessing as mp
import random
import sys
import time
import warnings

TIMEOUT = 300
N_QUERIES = 50


def job(path, backend, queue):
    warnings.filterwarnings('ignore')
    logging.disable(logging.CRITICAL)
    from flamapy.interfaces.python.flamapy_feature_model import FLAMAFeatureModel
    from flamapy.metamodels.configuration_metamodel.models import Configuration
    fm = FLAMAFeatureModel(path)
    names = sorted(f.name for f in fm.fm_model.get_features())
    rnd = random.Random(42)
    partials = [{f: rnd.random() < 0.5 for f in rnd.sample(names, 2)} for _ in range(N_QUERIES)]
    t = time.perf_counter()
    model = fm._backend_model(backend)
    queue.put(('build', time.perf_counter() - t))
    fm.fm_model.canonical_hash()  # facade overhead, untimed
    if backend == 'countless':
        from flamapy.metamodels.countless_metamodel.operations.countless_features import \
            feature_counts
        t = time.perf_counter()
        total, with_f = feature_counts(model)
        queue.put(('all_probs', time.perf_counter() - t))
    elif backend == 'bdd':
        t = time.perf_counter()
        fm.feature_inclusion_probability()
        queue.put(('all_probs', time.perf_counter() - t))
    if backend == 'dnnf':
        t = time.perf_counter()
        fm.configurations_number(backend='dnnf')
        queue.put(('one_query', time.perf_counter() - t))
        return
    if backend == 'countless':
        from flamapy.metamodels.countless_metamodel.operations.countless_counting import \
            CountlessConfigurationsNumber as Op
    else:
        from flamapy.metamodels.bdd_metamodel.operations import BDDConfigurationsNumber as Op
    t = time.perf_counter()
    for p in partials:
        op = Op()
        op.set_partial_configuration(Configuration(p))
        op.execute(model)
    queue.put(('partial_counts', time.perf_counter() - t))


def run(path, backend):
    queue = mp.Queue()
    proc = mp.Process(target=job, args=(path, backend, queue))
    proc.start()
    deadline = time.time() + TIMEOUT
    res = {}
    while proc.is_alive() and time.time() < deadline:
        proc.join(0.2)
        while not queue.empty():
            k, v = queue.get()
            res[k] = v
    while not queue.empty():
        k, v = queue.get()
        res[k] = v
    if proc.is_alive():
        proc.kill()
        res['timeout'] = True
    return res


def main():
    out, paths = sys.argv[1], sys.argv[2:]
    report = {}
    for path in paths:
        name = path.rsplit('/', 1)[-1]
        report[name] = {b: run(path, b) for b in ['countless', 'bdd', 'dnnf']}
        print(name, report[name], flush=True)
        json.dump(report, open(out, 'w'), indent=1)


if __name__ == '__main__':
    main()
