from typing import Any, Iterable, Optional

from flamapy.core.exceptions import FlamaException
from flamapy.core.models import VariabilityModel
from flamapy.metamodels.configuration_metamodel.models import Configuration

from flamapy.metamodels.countless_metamodel._native import Circuit


class CountlessModel(VariabilityModel):
    """A feature model compiled by countless into a d-DNNF circuit.

    Compilation happens once (in :class:`FmToCountless`); every query afterwards is one or two
    linear passes over the circuit, with exact (arbitrary-precision) integers.
    """

    @staticmethod
    def get_extension() -> str:
        return 'countless'

    def __init__(self, circuit: Optional[Circuit] = None,
                 original_model: Optional[Any] = None) -> None:
        self.circuit = circuit
        self.original_model = original_model
        self.features: list[str] = list(circuit.features) if circuit is not None else []
        self.index: dict[str, int] = {name: i for i, name in enumerate(self.features)}

    @classmethod
    def from_uvl(cls, text: str, original_model: Optional[Any] = None,
                 max_nodes: Optional[int] = None,
                 max_memory: Optional[int] = None) -> 'CountlessModel':
        """Compile a UVL (or DIMACS) text directly (``max_memory`` in MiB)."""
        try:
            circuit = Circuit(text, max_nodes, max_memory)
        except ValueError as error:
            raise FlamaException(f'countless could not compile the model: {error}') from error
        return cls(circuit, original_model)

    @property
    def skipped_constraints(self) -> list[str]:
        """Non-Boolean constraints that countless ignored."""
        return list(self.circuit.skipped) if self.circuit is not None else []

    def assumptions(self, configuration: Optional[Configuration]) -> list[tuple[int, bool]]:
        """A (partial) configuration as (feature index, selected) pairs.

        Undecided features stay free; with a full configuration they are deselected, as in
        the other flamapy backends.
        """
        if configuration is None:
            return []
        picks: dict[int, bool] = {}
        for element, value in configuration.elements.items():
            name = getattr(element, 'name', element)
            if name not in self.index:
                raise FlamaException(f"Feature '{name}' is not in the model.")
            picks[self.index[name]] = configuration.is_selected(element) if not isinstance(
                value, bool) else value
        if configuration.is_full:
            for i in range(len(self.features)):
                picks.setdefault(i, False)
        return list(picks.items())

    def configuration(self, values: Iterable[bool]) -> Configuration:
        """A full configuration from one bool per feature."""
        config = Configuration(dict(zip(self.features, values)))
        config.set_full(True)
        return config

    def __str__(self) -> str:
        if self.circuit is None:
            return 'CountlessModel(empty)'
        clauses, nodes, edges, *_ = self.circuit.stats
        return (f'CountlessModel({len(self.features)} features, {clauses} clauses, '
                f'circuit of {nodes} nodes / {edges} edges)')
