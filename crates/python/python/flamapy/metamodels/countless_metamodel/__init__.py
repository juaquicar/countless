from flamapy.core.manifest import OperationCapability, PluginManifest
from flamapy.core.models.language_level import LanguageLevel, MajorLevel, MinorLevel

# Costs are estimated milliseconds measured by the flamapy team with their own calibration harness,
# so that they compare with the manifests of the other backends (flamapy/flamapy#7, 2026-12-22):
# flamapy-countless 0.2.0 on 1,597 models of 3 to 18,616 features, one process per model, 300 s
# per step and 8 GB of memory. Each bin is the 90th percentile of its models, counting a failure
# as the limit. Operations only cover the models that were built.
_LIMIT = 300_000

# Building the circuit (FmToCountless) is the wall: 19% of the models of 2,001 to 5,000 features
# and 27% of those up to 10,000 were not built, so both bins sit at the limit. There is no
# max_features on purpose: size predicts failure poorly (an 18,616-feature automotive model
# compiles in 0.3 s), and past the last bin the planner keeps growing the cost with the size.
# flamapy 3.0 manifests can also declare those shares, as transformation_failure_curve.
_TRANSFORMATION = ((100, 2), (200, 4), (500, 19), (1000, 130), (2000, 2100), (5000, _LIMIT),
                   (10000, _LIMIT))
_BOUNDS = (100, 200, 500, 1000, 2000, 5000, 10000)


def _measured(*costs: int) -> OperationCapability:
    return OperationCapability(cost_curve=tuple(zip(_BOUNDS, costs, strict=True)))


MANIFEST = PluginManifest(
    name='countless',
    calibration='2026-12-22',
    extension='countless',
    supported_level=LanguageLevel(MajorLevel.BOOLEAN, {MinorLevel.GROUP_CARDINALITY}),
    transformation_cost_curve=_TRANSFORMATION,
    operations={
        'satisfiable': _measured(1, 2, 14, 57, 88, 170, 590),
        'satisfiable_configuration': _measured(1, 1, 1, 1, 10, 10, 82),
        'core_features': _measured(1, 1, 1, 2, 46, 46, 470),
        'dead_features': _measured(1, 1, 1, 2, 46, 46, 460),
        'false_optional_features': _measured(1, 1, 20, 32, 49, 49, 480),
        'configurations_number': _measured(1, 1, 1, 1, 10, 10, 83),
        'commonality': _measured(1, 1, 1, 1, 19, 19, 170),
        'sampling': _measured(1, 2, 3, 4, 23, 23, 180),
    },
)
