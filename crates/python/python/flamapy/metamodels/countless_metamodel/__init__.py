from typing import Any

from flamapy.core.manifest import OperationCapability, PluginManifest
from flamapy.core.models.language_level import LanguageLevel, MajorLevel, MinorLevel

# Costs are estimated milliseconds from flamapy's 2026-12-25 calibration, so they are comparable
# with those of its own plugins: flamapy-countless 0.3.0 on 1,575 models (the SoSyM benchmark
# corpus plus betty synthetic models, 3-18,616 features) on Linux, 300 s and 8 GB per model
# (https://github.com/flamapy/flamapy/issues/7). Each value is the 90th percentile of its size
# bin, counting a failure as the 300 s cap, and never decreases with the size.
# Compiling the circuit (FmToCountless) is the wall: every model of up to 2,000 features
# compiled, but not 2 of the 21 of 2,001-5,000 nor 4 of the 22 of 5,001-10,000. The five of more
# than 10,000 features (the automotive ones) compiled in less than 3 s; their estimate is the cap
# only because the curves never decrease. Once compiled, every query is one or two linear passes
# over the circuit.
# There is no plugin-wide ceiling, because the number of features predicts failures poorly: the
# cost at the cap and the failure curve make the planner prefer the backends that finish more.
_CAP = 300000

# flamapy 3.0 uses the share of the models that did not finish to order the backends whose
# estimates reach the cap; the manifest of 2.9 has no such field.
_FAILURES: dict[str, Any] = {}
if 'transformation_failure_curve' in PluginManifest.__dataclass_fields__:
    _FAILURES['transformation_failure_curve'] = ((2000, 0.0), (5000, 0.1), (18616, 0.18))

MANIFEST = PluginManifest(
    name='countless',
    calibration='2026-12-25',
    extension='countless',
    supported_level=LanguageLevel(MajorLevel.BOOLEAN, {MinorLevel.GROUP_CARDINALITY}),
    transformation_cost_curve=((25, 1), (100, 2), (200, 4), (500, 20), (1000, 110),
                               (2000, 710), (5000, 160000), (18616, _CAP)),
    operations={
        'satisfiable': OperationCapability(
            cost_curve=((100, 1), (200, 3), (500, 14), (1000, 58), (2000, 86), (5000, 1000),
                        (10000, 1200), (18616, 1300))),
        'satisfiable_configuration': OperationCapability(
            cost_curve=((1000, 1), (2000, 7), (18616, 880))),
        'configurations_number': OperationCapability(
            cost_curve=((1000, 1), (2000, 7), (18616, 860))),
        # Two counts: all the products and those that extend the configuration.
        'commonality': OperationCapability(
            cost_curve=((1000, 1), (2000, 13), (18616, 1700))),
        # One pass up and one down the circuit give the count of every feature at once.
        'core_features': OperationCapability(
            cost_curve=((500, 1), (1000, 2), (2000, 31), (5000, 4900), (18616, 7000))),
        'dead_features': OperationCapability(
            cost_curve=((500, 1), (1000, 2), (2000, 31), (5000, 4700), (18616, 6900))),
        'false_optional_features': OperationCapability(
            cost_curve=((200, 1), (500, 20), (1000, 31), (2000, 35), (5000, 4700),
                        (18616, 6900))),
        'sampling': OperationCapability(
            cost_curve=((200, 1), (1000, 3), (2000, 18), (18616, 1800))),
    },
    **_FAILURES,
)
