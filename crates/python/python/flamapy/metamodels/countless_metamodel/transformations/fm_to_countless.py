import os
from typing import Optional, cast

from flamapy.core.transformations import ModelToModel
from flamapy.metamodels.fm_metamodel.models import FeatureModel
from flamapy.metamodels.fm_metamodel.transformations import UVLWriter
from flamapy.metamodels.fm_metamodel.transformations.constraint_support import (
    warn_non_boolean_constraints,
)
from flamapy.metamodels.countless_metamodel.models import CountlessModel


class FmToCountless(ModelToModel):
    """Compile a feature model into a countless d-DNNF circuit.

    The model is serialised as UVL and handed to countless, which encodes it as CNF (every
    auxiliary variable fully defined, so the CNF has exactly as many models as the feature model
    has configurations) and compiles it in native code. ``max_nodes`` (or the environment
    variable ``FLAMAPY_COUNTLESS_MAX_NODES``) bounds the size of the circuit, and ``max_memory``
    (``FLAMAPY_COUNTLESS_MAX_MEMORY``), in MiB, the memory of the compiler and of each query.
    Past either limit the transformation raises a FlamaException.
    """

    @staticmethod
    def get_source_extension() -> str:
        return 'fm'

    @staticmethod
    def get_destination_extension() -> str:
        return 'countless'

    def __init__(self, source_model: FeatureModel, max_nodes: Optional[int] = None,
                 max_memory: Optional[int] = None) -> None:
        self.source_model = source_model
        env = os.environ.get('FLAMAPY_COUNTLESS_MAX_NODES')
        self.max_nodes = max_nodes if max_nodes is not None else (int(env) if env else None)
        env = os.environ.get('FLAMAPY_COUNTLESS_MAX_MEMORY')
        self.max_memory = max_memory if max_memory is not None else (int(env) if env else None)

    def transform(self) -> CountlessModel:
        feature_model = cast(FeatureModel, self.source_model)
        warn_non_boolean_constraints(feature_model, 'countless encoding')
        text = UVLWriter(None, feature_model).transform()  # type: ignore[arg-type]
        return CountlessModel.from_uvl(text, original_model=feature_model,
                                       max_nodes=self.max_nodes,
                                       max_memory=self.max_memory)
