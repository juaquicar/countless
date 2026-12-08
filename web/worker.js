// Runs the countless engine off the main thread.
let ex = null, mem = null;
const enc = new TextEncoder(), dec = new TextDecoder();

async function init() {
  const r = await fetch('countless.wasm');
  const { instance } = await WebAssembly.instantiate(await r.arrayBuffer(), {});
  ex = instance.exports;
}
const ready = init();

function call(fn, str, ...rest) {
  const b = enc.encode(str || '');
  const p = ex.cl_alloc(b.length);
  new Uint8Array(ex.memory.buffer, p, b.length).set(b);
  const ok = ex[fn](p, b.length, ...rest);
  ex.cl_free(p, b.length);
  const out = dec.decode(new Uint8Array(ex.memory.buffer, ex.cl_out_ptr(), ex.cl_out_len()).slice());
  return { ok, out };
}

onmessage = async (e) => {
  await ready;
  const { id, op, text, assume, n, seed } = e.data;
  const t0 = performance.now();
  let res;
  try {
    if (op === 'load') {
      const { ok, out } = call('cl_load', text, 0);
      res = ok ? { ...JSON.parse(out), ms: performance.now() - t0 } : { error: out };
    } else if (op === 'query') {
      res = JSON.parse(call('cl_query', assume).out);
      res.ms = performance.now() - t0;
    } else if (op === 'sample') {
      res = JSON.parse(call('cl_sample', assume, n, seed).out);
    } else if (op === 'filter') {
      res = { mask: call('cl_filter', assume).out };
    } else if (op === 'digits') {
      res = { digits: call('cl_digits', assume).out };
    } else if (op === 'one') {
      res = { on: JSON.parse(call('cl_one', assume, seed).out) };
    }
  } catch (err) {
    res = { error: String(err) };
  }
  postMessage({ id, ...res });
};
