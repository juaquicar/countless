from flamapy.core.manifest import OperationCapability, PluginManifest
from flamapy.core.models.language_level import LanguageLevel, MajorLevel, MinorLevel

# Costs are estimated milliseconds from the 2026-12-09 calibration: the 2,199 models of the SoftVarE
# feature-model-benchmark that flamapy's UVLReader parses and countless compiles within 120 s
# (tools: flamapy 2.9, one laptop, six models at a time). Each bin takes the 90th percentile of its
# models, never decreasing with size; the worst cases are far above it, because compilation is
# erratic: up to 0.6 s at 500 features and 54 s for one 1,397-feature FreeBSD model. Compiling the
# circuit (FmToCountless) is the wall; once compiled, every query is one or two linear passes
# over it, and sampling costs one walk down the circuit per configuration (100 here).
# There is no plugin-wide ceiling: compilation stops at max_nodes (4 million nodes by default)
# with a FlamaException instead of exhausting memory; 2 of the CVE models time out at 120 s and the
# largest Linux models do not compile.
_TRANSFORMATION = ((100, 5), (200, 12), (500, 52), (1000, 70), (2000, 4952), (20000, 6340))

MANIFEST = PluginManifest(
    name='countless',
    calibration='2026-12-09',
    extension='countless',
    supported_level=LanguageLevel(MajorLevel.BOOLEAN, {MinorLevel.GROUP_CARDINALITY}),
    transformation_cost_curve=_TRANSFORMATION,
    operations={
        'satisfiable': OperationCapability(cost_curve=((1000, 1), (2000, 21), (20000, 21))),
        'satisfiable_configuration': OperationCapability(
            cost_curve=((1000, 1), (2000, 21), (20000, 21))),
        'configurations_number': OperationCapability(
            cost_curve=((1000, 1), (2000, 19), (20000, 19))),
        # Two counts: all the products and those that extend the configuration.
        'commonality': OperationCapability(cost_curve=((1000, 1), (2000, 41), (20000, 41))),
        # One pass up and one down the circuit give the count of every feature at once.
        'core_features': OperationCapability(
            cost_curve=((200, 1), (500, 1), (1000, 1), (2000, 134), (20000, 134))),
        'dead_features': OperationCapability(
            cost_curve=((200, 1), (500, 1), (1000, 1), (2000, 134), (20000, 134))),
        'false_optional_features': OperationCapability(
            cost_curve=((200, 1), (500, 8), (1000, 20), (2000, 172), (20000, 172))),
        'sampling': OperationCapability(
            cost_curve=((100, 2), (200, 5), (500, 8), (1000, 12), (2000, 105), (5000, 542),
                        (20000, 542))),
    },
)
