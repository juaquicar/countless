#!/usr/bin/env bash
# Build the browser app into docs/app: the WebAssembly engine, the page, the
# worker and the bundled example models.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release -p countless-wasm --target wasm32-unknown-unknown
mkdir -p docs/app/models
cp target/wasm32-unknown-unknown/release/countless_wasm.wasm docs/app/countless.wasm
cp web/worker.js docs/app/
python3 - <<'PY'
import json, pathlib, shutil
ex = json.loads(pathlib.Path("examples/index.json").read_text())
for e in ex:
    if "file" in e:
        shutil.copy("examples/" + e["file"], "docs/app/models/" + e["file"])
page = pathlib.Path("web/index.html").read_text()
assert "[/*__EXAMPLES__*/]" in page
pathlib.Path("docs/app/index.html").write_text(page.replace("[/*__EXAMPLES__*/]", json.dumps(ex, ensure_ascii=False)))
print("docs/app: %d examples" % len(ex))
PY
touch docs/.nojekyll
