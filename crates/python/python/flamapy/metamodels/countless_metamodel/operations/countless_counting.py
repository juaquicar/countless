"""Counting operations: the number of configurations, satisfiability and commonality."""
from typing import Optional, cast

from flamapy.core.models import VariabilityModel
from flamapy.core.operations import (
    Commonality,
    ConfigurationsNumber,
    Satisfiable,
    SatisfiableConfiguration,
)
from flamapy.metamodels.configuration_metamodel.models import Configuration
from flamapy.metamodels.countless_metamodel.models import CountlessModel


def configurations_number(model: CountlessModel,
                          configuration: Optional[Configuration] = None) -> int:
    """Exact number of configurations (that extend ``configuration``, if given)."""
    return int(model.circuit.count(model.assumptions(configuration)))


class CountlessConfigurationsNumber(ConfigurationsNumber):
    """Exact number of valid configurations: one bottom-up pass over the circuit.

    It also counts the configurations that extend a partial configuration.
    """

    def __init__(self) -> None:
        self._result: int = 0
        self._partial_configuration: Optional[Configuration] = None

    def set_partial_configuration(self, partial_configuration: Optional[Configuration]) -> None:
        self._partial_configuration = partial_configuration

    def execute(self, model: VariabilityModel) -> 'CountlessConfigurationsNumber':
        self._result = configurations_number(cast(CountlessModel, model),
                                             self._partial_configuration)
        return self

    def get_result(self) -> int:
        return self._result

    def get_configurations_number(self) -> int:
        return self.get_result()


class CountlessSatisfiable(Satisfiable):
    """Whether the model has at least one valid configuration."""

    def __init__(self) -> None:
        self._result: bool = False

    def execute(self, model: VariabilityModel) -> 'CountlessSatisfiable':
        self._result = configurations_number(cast(CountlessModel, model)) > 0
        return self

    def get_result(self) -> bool:
        return self._result

    def is_satisfiable(self) -> bool:
        return self.get_result()


class CountlessSatisfiableConfiguration(SatisfiableConfiguration):
    """Whether some valid configuration extends the given one (a full configuration must be
    valid itself)."""

    def __init__(self) -> None:
        self._result: bool = False
        self._configuration: Optional[Configuration] = None

    def set_configuration(self, configuration: Configuration) -> None:
        self._configuration = configuration

    def execute(self, model: VariabilityModel) -> 'CountlessSatisfiableConfiguration':
        self._result = configurations_number(cast(CountlessModel, model),
                                             self._configuration) > 0
        return self

    def get_result(self) -> bool:
        return self._result

    def is_satisfiable(self) -> bool:
        return self.get_result()


class CountlessCommonality(Commonality):
    """The share of the valid configurations that extend the (partial) configuration: two
    counts, both exact, divided once."""

    def __init__(self) -> None:
        self._result: float = 0.0
        self._configuration: Configuration = Configuration(elements={})

    def set_configuration(self, configuration: Configuration) -> None:
        self._configuration = configuration

    def execute(self, model: VariabilityModel) -> 'CountlessCommonality':
        countless_model = cast(CountlessModel, model)
        total = configurations_number(countless_model)
        part = configurations_number(countless_model, self._configuration)
        self._result = part / total if total else 0.0
        return self

    def get_result(self) -> float:
        return self._result

    def get_commonality(self) -> float:
        return self.get_result()
