"""flamapy-countless against flamapy's own backends, through the public facade."""
import os
import random
import warnings
from collections import Counter

import pytest

from flamapy.core.discover import DiscoverMetamodels
from flamapy.core.exceptions import FlamaException
from flamapy.core.manifest import PluginManifest
from flamapy.interfaces.python.flamapy_feature_model import FLAMAFeatureModel
from flamapy.metamodels.configuration_metamodel.models import Configuration
from flamapy.metamodels.countless_metamodel import MANIFEST
from flamapy.metamodels.countless_metamodel.models import CountlessModel
from flamapy.metamodels.countless_metamodel.operations import (
    CountlessFeatureCounts,
    CountlessFeatureInclusionProbability,
)
from flamapy.metamodels.countless_metamodel.transformations import FmToCountless
from flamapy.metamodels.fm_metamodel.transformations import UVLReader

warnings.filterwarnings('ignore')
EXAMPLES = os.path.join(os.path.dirname(__file__), '..', '..', '..', 'examples')

PHONE = '''features
    Phone
        mandatory
            Screen
                alternative
                    Basic
                    Color
                    "High resolution"
        optional
            GPS
            Media
                or
                    Camera
                    MP3
        [1..2]
            Wifi
            "4G"
            "5G"
constraints
    Camera => "High resolution"
    GPS => !Basic
    "5G" => "4G"
'''

VOID = '''features
    Root
        mandatory
            A
        optional
            B
constraints
    A => !A
'''


@pytest.fixture(params=['phone', 'car', 'printer'])
def model_path(request, tmp_path):
    if request.param == 'phone':
        path = tmp_path / 'phone.uvl'
        path.write_text(PHONE)
        return str(path)
    return os.path.join(EXAMPLES, f'{request.param}.uvl')


class Facade:
    """The facade with the bare values of 2.9: in 3.0 its operations return an envelope."""

    def __init__(self, path):
        self._fm = FLAMAFeatureModel(path)

    def __getattr__(self, name):
        def call(*args, **kwargs):
            result = getattr(self._fm, name)(*args, **kwargs)
            return getattr(result, 'value', result)
        return call


def facade(path):
    return Facade(path)


def test_plugin_is_discovered():
    names = [plugin.name for plugin in DiscoverMetamodels.instance().plugins]
    # The entry-point name since 3.0, the package name before.
    assert 'countless' in names or 'countless_metamodel' in names


def test_manifest_curves_grow_and_declare_the_failures():
    curves = [MANIFEST.transformation_cost_curve,
              *(capability.cost_curve for capability in MANIFEST.operations.values())]
    for curve in curves:
        sizes, costs = zip(*curve)
        assert list(sizes) == sorted(set(sizes)) and list(costs) == sorted(costs)
    if 'transformation_failure_curve' in PluginManifest.__dataclass_fields__:  # flamapy 3.0
        assert MANIFEST.transformation_failure_at(2000) == 0
        assert MANIFEST.transformation_failure_at(5000) == 0.19


@pytest.mark.parametrize('operation', [
    'configurations_number', 'satisfiable', 'core_features', 'dead_features',
    'false_optional_features'])
def test_same_result_as_bdd_and_sat(model_path, operation):
    fm = facade(model_path)
    ours = getattr(fm, operation)(backend='countless')
    for backend in ('bdd', 'sat'):
        if operation == 'configurations_number' and backend == 'sat':
            continue
        theirs = getattr(fm, operation)(backend=backend)
        if isinstance(ours, list):
            assert sorted(ours) == sorted(str(f) for f in theirs), backend
        else:
            assert ours == theirs, backend


def test_count_is_exact_python_int(model_path):
    fm = facade(model_path)
    count = fm.configurations_number(backend='countless')
    assert isinstance(count, int) and count == fm.configurations_number(backend='bdd')


def test_partial_and_full_configurations(tmp_path):
    path = tmp_path / 'phone.uvl'
    path.write_text(PHONE)
    fm = facade(str(path))
    for config in ({'GPS': True}, {'Camera': True, 'Basic': True}, {'5G': True, '4G': False},
                   {'Media': False, 'Wifi': True}):
        assert (fm.commonality(config, backend='countless')
                == pytest.approx(fm.commonality(config, backend='bdd'))), config
        assert (fm.satisfiable_configuration(config, backend='countless')
                == fm.satisfiable_configuration(config, backend='sat')), config
    full = {'Phone': True, 'Screen': True, 'Color': True, 'Wifi': True}
    assert fm.satisfiable_configuration(full, True, backend='countless')
    assert fm.satisfiable_configuration(full, True, backend='sat')
    assert not fm.satisfiable_configuration({**full, 'GPS': True, 'Color': False, 'Basic': True},
                                            True, backend='countless')


def test_partial_count_and_backbone_match_bdd(tmp_path):
    path = tmp_path / 'phone.uvl'
    path.write_text(PHONE)
    fm = UVLReader(str(path)).transform()
    ours = FmToCountless(fm).transform()
    from flamapy.metamodels.bdd_metamodel.transformations import FmToBDD
    from flamapy.metamodels.bdd_metamodel.operations import (
        BDDConfigurationsNumber, BDDCoreFeatures, BDDDeadFeatures)
    from flamapy.metamodels.countless_metamodel.operations import (
        CountlessConfigurationsNumber, CountlessCoreFeatures, CountlessDeadFeatures)
    bdd = FmToBDD(fm).transform()
    config = Configuration({'Camera': True})
    for mine, theirs in ((CountlessConfigurationsNumber, BDDConfigurationsNumber),
                         (CountlessCoreFeatures, BDDCoreFeatures),
                         (CountlessDeadFeatures, BDDDeadFeatures)):
        a, b = mine(), theirs()
        a.set_partial_configuration(config)
        b.set_partial_configuration(config)
        ra, rb = a.execute(ours).get_result(), b.execute(bdd).get_result()
        assert (sorted(ra) == sorted(rb)) if isinstance(ra, list) else ra == rb


def test_void_model(tmp_path):
    path = tmp_path / 'void.uvl'
    path.write_text(VOID)
    fm = facade(str(path))
    assert fm.configurations_number(backend='countless') == 0
    assert not fm.satisfiable(backend='countless')
    assert fm.core_features(backend='countless') == []
    assert sorted(fm.dead_features(backend='countless')) == ['A', 'B', 'Root']
    assert fm.sampling(3, backend='countless') == []


def test_unknown_feature_is_an_error(tmp_path):
    path = tmp_path / 'phone.uvl'
    path.write_text(PHONE)
    model = FmToCountless(UVLReader(str(path)).transform()).transform()
    with pytest.raises(FlamaException):
        model.assumptions(Configuration({'Nope': True}))


def test_feature_counts_and_probabilities(tmp_path):
    path = tmp_path / 'phone.uvl'
    path.write_text(PHONE)
    fm = UVLReader(str(path)).transform()
    model = FmToCountless(fm).transform()
    counts = CountlessFeatureCounts().execute(model).get_result()
    probs = CountlessFeatureInclusionProbability().execute(model).get_result()
    total = int(model.circuit.count())
    assert counts['Phone'] == counts['Screen'] == total
    assert probs['Phone'] == 1.0
    for name, n in counts.items():
        config = Configuration({name: True})
        assert n == int(model.circuit.count(model.assumptions(config))), name
        assert probs[name] == pytest.approx(n / total)


def test_sampling_without_replacement_is_distinct_and_valid(tmp_path):
    path = tmp_path / 'phone.uvl'
    path.write_text(PHONE)
    fm = facade(str(path))
    total = fm.configurations_number(backend='countless')
    random.seed(7)
    sample = fm.sampling(total + 10, backend='countless')
    assert len(sample) == total
    assert len({frozenset(c.elements.items()) for c in sample}) == total
    for config in sample:
        assert fm.satisfiable_configuration(config.elements, True, backend='sat')


def test_sampling_is_reproducible_and_uniform(tmp_path):
    path = tmp_path / 'phone.uvl'
    path.write_text(PHONE)
    fm = facade(str(path))
    total = fm.configurations_number(backend='countless')
    random.seed(3)
    first = fm.sampling(50, True, backend='countless')
    random.seed(3)
    assert fm.sampling(50, True, backend='countless') == first
    draws = 200 * total
    random.seed(11)
    freq = Counter(frozenset(c.elements.items())
                   for c in fm.sampling(draws, True, backend='countless'))
    assert len(freq) == total
    expected = draws / total
    chi2 = sum((n - expected) ** 2 / expected for n in freq.values())
    # 99.9% quantile of chi-square with total-1 degrees of freedom, roughly.
    dof = total - 1
    assert chi2 < dof + 3.1 * (2 * dof) ** 0.5 + 10


def test_max_nodes_limit_raises(model_path):
    fm = UVLReader(model_path).transform()
    with pytest.raises(FlamaException):
        FmToCountless(fm, max_nodes=1).transform()


def test_max_memory_limit_raises(model_path, monkeypatch):
    fm = UVLReader(model_path).transform()
    with pytest.raises(FlamaException):
        FmToCountless(fm, max_memory=0).transform()
    monkeypatch.setenv('FLAMAPY_COUNTLESS_MAX_MEMORY', '0')
    with pytest.raises(FlamaException):
        FmToCountless(fm).transform()


def test_model_str():
    fm = UVLReader(os.path.join(EXAMPLES, 'car.uvl')).transform()
    assert 'features' in str(FmToCountless(fm).transform())
    assert isinstance(FmToCountless(fm).transform(), CountlessModel)
