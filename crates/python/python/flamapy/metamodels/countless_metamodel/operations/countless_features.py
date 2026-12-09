"""Feature-level analysis from one pass up and one pass down the circuit.

A single ``analyze`` call gives, for every feature at once, the exact number of valid
configurations that contain it; core, dead and false-optional features, and the inclusion
probability of every feature, all follow from those counts without any further solving.
"""
from typing import Any, Optional, cast

from flamapy.core.exceptions import FlamaException
from flamapy.core.models import VariabilityModel
from flamapy.core.operations import (
    CoreFeatures,
    DeadFeatures,
    FalseOptionalFeatures,
    Operation,
)
from flamapy.metamodels.configuration_metamodel.models import Configuration
from flamapy.metamodels.countless_metamodel.models import CountlessModel


def feature_counts(model: CountlessModel,
                   configuration: Optional[Configuration] = None) -> tuple[int, dict[str, int]]:
    """``(total, {feature: configurations that contain it})``."""
    total, with_feature = model.circuit.analyze(model.assumptions(configuration))
    return int(total), dict(zip(model.features, (int(w) for w in with_feature)))


def backbone(model: CountlessModel,
             configuration: Optional[Configuration] = None) -> dict[str, list[str]]:
    """Core (in every configuration) and dead (in none) features. On a void model (or a
    configuration no product extends) every feature is dead and none core, as in the SAT and
    BDD backends."""
    total, counts = feature_counts(model, configuration)
    if total == 0:
        return {'core': [], 'dead': list(model.features)}
    return {'core': [f for f, n in counts.items() if n == total],
            'dead': [f for f, n in counts.items() if n == 0]}


class CountlessCoreFeatures(CoreFeatures):
    """Features selected in every valid configuration."""

    def __init__(self) -> None:
        self._result: list[Any] = []
        self._partial_configuration: Optional[Configuration] = None

    def set_partial_configuration(self, partial_configuration: Optional[Configuration]) -> None:
        self._partial_configuration = partial_configuration

    def execute(self, model: VariabilityModel) -> 'CountlessCoreFeatures':
        self._result = backbone(cast(CountlessModel, model), self._partial_configuration)['core']
        return self

    def get_result(self) -> list[Any]:
        return self._result

    def get_core_features(self) -> list[Any]:
        return self.get_result()


class CountlessDeadFeatures(DeadFeatures):
    """Features selected in no valid configuration."""

    def __init__(self) -> None:
        self._result: list[Any] = []
        self._partial_configuration: Optional[Configuration] = None

    def set_partial_configuration(self, partial_configuration: Optional[Configuration]) -> None:
        self._partial_configuration = partial_configuration

    def execute(self, model: VariabilityModel) -> 'CountlessDeadFeatures':
        self._result = backbone(cast(CountlessModel, model), self._partial_configuration)['dead']
        return self

    def get_result(self) -> list[Any]:
        return self._result

    def get_dead_features(self) -> list[Any]:
        return self.get_result()


class CountlessFalseOptionalFeatures(FalseOptionalFeatures):
    """Optional features that their parent implies.

    A child is only selected with its parent, so the parent implies it exactly when both appear
    in the same number of configurations. A feature whose parent is dead is implied vacuously,
    as in the SAT, BDD and Z3 backends.
    """

    def __init__(self) -> None:
        self._result: list[Any] = []

    def execute(self, model: VariabilityModel) -> 'CountlessFalseOptionalFeatures':
        countless_model = cast(CountlessModel, model)
        feature_model = countless_model.original_model
        if feature_model is None:
            raise FlamaException("The transformation didn't attach the source model, "
                                 "which is required for this operation.")
        _, counts = feature_counts(countless_model)
        self._result = [
            feature.name for feature in feature_model.get_features()
            if not feature.is_root() and not feature.is_mandatory()
            and counts[feature.name] == counts[feature.get_parent().name]
        ]
        return self

    def get_result(self) -> list[Any]:
        return self._result

    def get_false_optional_features(self) -> list[Any]:
        return self.get_result()


class CountlessFeatureCounts(Operation):
    """For every feature, the exact number of valid configurations that contain it
    (``{feature: count}``), optionally under a partial configuration. Not a facade operation:
    use it directly on a :class:`CountlessModel`."""

    def __init__(self) -> None:
        self._result: dict[str, int] = {}
        self._partial_configuration: Optional[Configuration] = None

    def set_partial_configuration(self, partial_configuration: Optional[Configuration]) -> None:
        self._partial_configuration = partial_configuration

    def execute(self, model: VariabilityModel) -> 'CountlessFeatureCounts':
        _, self._result = feature_counts(cast(CountlessModel, model), self._partial_configuration)
        return self

    def get_result(self) -> dict[str, int]:
        return self._result


class CountlessFeatureInclusionProbability(Operation):
    """For every feature, the share of the valid configurations that contain it
    (``{feature: probability}``), the same numbers as the BDD plugin's
    ``feature_inclusion_probability``, from one pass over the circuit."""

    def __init__(self) -> None:
        self._result: dict[str, float] = {}
        self._partial_configuration: Optional[Configuration] = None

    def set_partial_configuration(self, partial_configuration: Optional[Configuration]) -> None:
        self._partial_configuration = partial_configuration

    def execute(self, model: VariabilityModel) -> 'CountlessFeatureInclusionProbability':
        total, counts = feature_counts(cast(CountlessModel, model), self._partial_configuration)
        self._result = {f: (n / total if total else 0.0) for f, n in counts.items()}
        return self

    def get_result(self) -> dict[str, float]:
        return self._result
