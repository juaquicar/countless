import random
from typing import Optional, cast

from flamapy.core.exceptions import FlamaException
from flamapy.core.models import VariabilityModel
from flamapy.core.operations import Sampling
from flamapy.metamodels.configuration_metamodel.models import Configuration
from flamapy.metamodels.countless_metamodel.models import CountlessModel


# Without replacement, configurations are drawn in batches until enough of them are distinct
# (the size is capped at the number of configurations, so this ends); a batch is twice what is
# still missing, within these bounds.
_MIN_BATCH = 64
_MAX_BATCH = 100_000


class CountlessSampling(Sampling):
    """Uniform random sampling: every valid configuration has exactly the same probability.

    Each configuration is drawn by walking down the circuit and taking each branch with
    probability proportional to its exact count (Knuth's counting-based sampling, as in the BDD
    plugin after Heradio et al. 2021, but on a d-DNNF). The seed comes from Python's ``random``,
    so ``random.seed`` makes samples reproducible.
    """

    def __init__(self) -> None:
        self._result: list[Configuration] = []
        self._sample_size: int = 0
        self._with_replacement: bool = False
        self._partial_configuration: Optional[Configuration] = None

    def set_sample_size(self, sample_size: int) -> None:
        if sample_size < 0:
            raise FlamaException(f"Sample size {sample_size} cannot be negative.")
        self._sample_size = sample_size

    def set_with_replacement(self, with_replacement: bool) -> None:
        self._with_replacement = with_replacement

    def set_partial_configuration(self, partial_configuration: Configuration) -> None:
        self._partial_configuration = partial_configuration

    def get_result(self) -> list[Configuration]:
        return self._result

    def get_sample(self) -> list[Configuration]:
        return self.get_result()

    def execute(self, model: VariabilityModel) -> 'CountlessSampling':
        countless_model = cast(CountlessModel, model)
        self._result = [countless_model.configuration(values) for values in sample(
            countless_model, self._sample_size, self._with_replacement,
            self._partial_configuration)]
        return self


def sample(model: CountlessModel, size: int, with_replacement: bool = False,
           configuration: Optional[Configuration] = None) -> list[list[bool]]:
    """``size`` uniformly random configurations, one bool per feature. Without replacement they
    are distinct, and there are at most as many as valid configurations."""
    assume = model.assumptions(configuration)
    circuit = model.circuit
    if size == 0:
        return []
    if with_replacement:
        return circuit.sample(size, random.getrandbits(64), assume)
    size = min(size, int(circuit.count(assume)))
    seen: set[tuple[bool, ...]] = set()
    result: list[list[bool]] = []
    while len(result) < size:
        batch = min(max(2 * (size - len(result)), _MIN_BATCH), _MAX_BATCH)
        for values in circuit.sample(batch, random.getrandbits(64), assume):
            key = tuple(values)
            if key not in seen:
                seen.add(key)
                result.append(values)
                if len(result) == size:
                    break
    return result
