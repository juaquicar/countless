from typing import Any

from flamapy.core.manifest import OperationCapability, PluginManifest
from flamapy.core.models.language_level import LanguageLevel, MajorLevel, MinorLevel

# Costs are estimated milliseconds from flamapy's 2026-12-20 calibration, so they are comparable
# with those of its own plugins: flamapy-countless 0.2.0 on 1,597 models (the SoSyM benchmark
# corpus plus betty synthetic models, 3-18,616 features) on Linux, 300 s and 8 GB per model
# (https://github.com/flamapy/flamapy/issues/7). Each value is the 90th percentile of its size
# bin, counting a failure as the 300 s cap, and never decreases with the size.
# Compiling the circuit (FmToCountless) is the wall: every model of up to 2,000 features
# compiled, but not 19% of those of 2,001-5,000 nor 27% of those of 5,001-10,000. Once compiled,
# every query is one or two linear passes over the circuit.
# There is no plugin-wide ceiling, because the number of features predicts failures poorly: the
# cost at the cap and the failure curve make the planner prefer the backends that finish more.
# countless 0.3.0 compiles more models, and faster, so these values are pessimistic until the next
# calibration.
_CAP = 300000

# flamapy 3.0 uses the share of the models that did not finish to order the backends whose
# estimates reach the cap; the manifest of 2.9 has no such field.
_FAILURES: dict[str, Any] = {}
if 'transformation_failure_curve' in PluginManifest.__dataclass_fields__:
    _FAILURES['transformation_failure_curve'] = ((2000, 0.0), (5000, 0.19), (10000, 0.27))

MANIFEST = PluginManifest(
    name='countless',
    calibration='2026-12-20',
    extension='countless',
    supported_level=LanguageLevel(MajorLevel.BOOLEAN, {MinorLevel.GROUP_CARDINALITY}),
    transformation_cost_curve=((100, 2), (200, 4), (500, 19), (1000, 130), (2000, 2100),
                               (10000, _CAP)),
    operations={
        'satisfiable': OperationCapability(
            cost_curve=((100, 1), (200, 2), (500, 14), (1000, 57), (2000, 88), (5000, 170),
                        (10000, 590))),
        'satisfiable_configuration': OperationCapability(
            cost_curve=((1000, 1), (5000, 10), (10000, 82))),
        'configurations_number': OperationCapability(
            cost_curve=((1000, 1), (5000, 10), (10000, 83))),
        # Two counts: all the products and those that extend the configuration.
        'commonality': OperationCapability(
            cost_curve=((1000, 1), (5000, 19), (10000, 170))),
        # One pass up and one down the circuit give the count of every feature at once.
        'core_features': OperationCapability(
            cost_curve=((500, 1), (1000, 2), (5000, 46), (10000, 470))),
        'dead_features': OperationCapability(
            cost_curve=((500, 1), (1000, 2), (5000, 46), (10000, 460))),
        'false_optional_features': OperationCapability(
            cost_curve=((200, 1), (500, 20), (1000, 32), (5000, 49), (10000, 480))),
        'sampling': OperationCapability(
            cost_curve=((100, 1), (200, 2), (500, 3), (1000, 4), (5000, 23), (10000, 180))),
    },
    **_FAILURES,
)
