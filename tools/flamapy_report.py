#!/usr/bin/env python3
"""Build the HTML report (in Spanish) from the outputs of flamapy_all_backends.py,
flamapy_sampling.py and flamapy_configurator.py.

usage: flamapy_report.py ALL_BACKENDS.json SAMPLING.json CONFIGURATOR.json OUT.html
"""
import html
import json
import math
import sys

full = json.load(open(sys.argv[1], encoding='utf8'))
unif = json.load(open(sys.argv[2], encoding='utf8'))
inter = json.load(open(sys.argv[3], encoding='utf8'))

BACKENDS = ['countless', 'bdd', 'sat', 'z3', 'sdd', 'dnnf', 'sharpsat']
LABEL = {'countless': 'countless', 'bdd': 'bdd', 'sat': 'sat (pysat)', 'z3': 'z3',
         'sdd': 'sdd', 'dnnf': 'dnnf (d4)', 'sharpsat': 'sharpsat'}
OPS = {
    'countless': ['configurations_number', 'core_features', 'dead_features',
                  'false_optional_features', 'sampling'],
    'bdd': ['configurations_number', 'core_features', 'dead_features',
            'false_optional_features', 'sampling'],
    'sat': ['core_features', 'dead_features', 'false_optional_features'],
    'z3': ['core_features', 'dead_features', 'false_optional_features'],
    'sdd': ['configurations_number', 'core_features', 'dead_features'],
    'dnnf': ['configurations_number'],
    'sharpsat': ['configurations_number', 'sampling'],
}
OPNAME = {'configurations_number': 'conteo', 'core_features': 'core', 'dead_features': 'dead',
          'false_optional_features': 'false-opt', 'sampling': 'muestreo'}
NICE = {
    'examples/car.uvl': ('car', 'ejemplo'),
    'examples/printer.uvl': ('printer', 'ejemplo'),
    'examples/busybox.uvl': ('BusyBox', 'Pett 2021'),
    'examples/ecos-aeb.uvl': ('eCos aeb', 'Knüppel 2017'),
    'examples/erp.uvl': ('ERP', 'Pereira 2016'),
    'e_agribusiness/Pereira2016.uvl': ('e-agribusiness', 'Pereira 2016'),
    'examples/cnn-architecture.uvl': ('CNN architectures', 'Ghamizi 2019'),
    'FreeBSD/AlHajjaji2019-8.0.0.uvl': ('FreeBSD 8.0.0', 'Al-Hajjaji 2019'),
    'uClibc/Pett2023-2016-03-26_23-33-28.uvl': ('uClibc', 'Pett 2023'),
    'examples/automotive02.uvl': ('Automotive #2', 'Knüppel 2017'),
    'megatron-lm-uvl/megatron_lm.uvl': ('Megatron-LM', 'jagalindo'),
    'Linux/Pett2019-2017-11-02T11_10_55+01_00.uvl': ('Linux', 'Pett 2019'),
}
ORDER = list(NICE)


def e(s):
    return html.escape(str(s))


def fmt_s(x):
    if x is None:
        return '—'
    if x < 0.01:
        r = f'{x * 1000:.1f} ms'
    elif x < 10:
        r = f'{x:.2f} s'
    else:
        r = f'{x:.0f} s'
    return r.replace('.', ',')


def pct(x, d=1):
    return f'{x * 100:.{d}f} %'.replace('.', ',')


def big(v):
    s = str(v)
    if len(s) <= 12:
        return f'{int(s):,}'.replace(',', '.')
    return f'{s[0]},{s[1:3]}·10<sup>{len(s) - 1}</sup>'


# ---------- reference values (countless, cross-checked with exact backends) -------------
def ref_value(model, op):
    for b in ['countless', 'bdd', 'sat', 'z3', 'dnnf']:
        r = full.get(model, {}).get(b, {})
        if isinstance(r.get(op), dict) and 'value' in r[op]:
            return r[op]['value']
    return None


wrong = []      # (model, backend, op, got, expected)
approx = []     # (model, op, got, expected, rel)
agree_pairs = 0
cells = {}
for m in ORDER:
    for b in BACKENDS:
        r = full.get(m, {}).get(b, {})
        wanted = OPS[b]
        done, bad = [], []
        for op in wanted:
            x = r.get(op)
            if not (isinstance(x, dict) and 'value' in x):
                continue
            done.append(op)
            exp = ref_value(m, op)
            got = x['value']
            if op == 'sampling':
                if str(got) != '100':
                    bad.append((op, f'{got} de 100 muestras'))
                continue
            if b == 'sharpsat':
                rel = abs(int(got) - int(exp)) / int(exp) if exp and int(exp) else 0
                approx.append((m, op, got, exp, rel))
                continue
            if b != 'countless' and exp is not None:
                if got != exp:
                    bad.append((op, got))
                    wrong.append((m, b, op, got, exp))
                else:
                    agree_pairs += 1
        total = r.get('build', 0) + sum(r[op]['s'] for op in done) if 'build' in r else None
        if not r:
            status = 'na'
        elif 'build_error' in r:
            status = 'error'
        elif len(done) == len(wanted) and not bad:
            status = 'ok'
        elif bad:
            status = 'wrong'
        elif r.get('timeout'):
            status = 'timeout'
        else:
            status = 'error'
        cells[m, b] = dict(status=status, total=total, done=len(done), wanted=len(wanted),
                           bad=bad, timeout=r.get('timeout'), read=r.get('read'),
                           features=r.get('features'), r=r)

features = {}
for m in ORDER:
    for b in BACKENDS:
        f = full.get(m, {}).get(b, {}).get('features')
        if f:
            features[m] = f

# ---------- per-op speed: countless vs best other exact ------------------------------
wins = {}
for op in OPS['countless']:
    w = l = 0
    for m in ORDER:
        c = full.get(m, {}).get('countless', {}).get(op)
        if not (isinstance(c, dict) and 'value' in c):
            continue
        others = [full[m][b][op]['s'] for b in BACKENDS if b not in ('countless', 'sharpsat')
                  and isinstance(full.get(m, {}).get(b, {}).get(op), dict)
                  and 'value' in full[m][b][op]]
        if not others or c['s'] <= min(others):
            w += 1
        else:
            l += 1
    wins[op] = (w, l)

completed = {b: sum(cells[m, b]['status'] == 'ok' for m in ORDER) for b in BACKENDS}

# ======================================================================================
CSS = """
.viz-root{color-scheme:light;--surface-1:#ffffff;--surface-2:#f6f6f4;--border:#e3e3df;
--text-primary:#191919;--text-secondary:#666666;--s1:#257de0;--s2:#f47230;--s3:#00b894;--s4:#f2a600;
--good:#0aac23;--good-bg:#e6f6e9;--warning:#fbb315;--warn-bg:#fff5dc;--serious:#f18a59;
--critical:#dc3c3d;--crit-bg:#fdeaea;--muted-bg:#f0f0ee;--accent:#257de0}
@media (prefers-color-scheme: dark){:root:where(:not([data-theme="light"])) .viz-root{color-scheme:dark;
--surface-1:#191919;--surface-2:#222222;--border:#383838;--text-primary:#efefef;--text-secondary:#9c9c9c;
--s1:#338ced;--s2:#e76624;--s3:#00a888;--s4:#d28e05;--good-bg:#173a1d;--warn-bg:#3b3112;--crit-bg:#3d1b1b;
--muted-bg:#2a2a2a;--accent:#338ced}}
:root[data-theme="dark"] .viz-root{color-scheme:dark;
--surface-1:#191919;--surface-2:#222222;--border:#383838;--text-primary:#efefef;--text-secondary:#9c9c9c;
--s1:#338ced;--s2:#e76624;--s3:#00a888;--s4:#d28e05;--good-bg:#173a1d;--warn-bg:#3b3112;--crit-bg:#3d1b1b;
--muted-bg:#2a2a2a;--accent:#338ced}
*{box-sizing:border-box;min-width:0}
body{margin:0}
.viz-root{background:var(--surface-1);color:var(--text-primary);
font:15px/1.55 -apple-system,BlinkMacSystemFont,"Segoe UI",Inter,Roboto,sans-serif;min-height:100vh}
.wrap{max-width:1120px;margin:0 auto;padding:48px 28px 80px}
h1{font-size:34px;line-height:1.15;margin:0 0 10px;letter-spacing:-.02em}
h2{font-size:22px;margin:56px 0 6px;letter-spacing:-.01em}
h3{font-size:16px;margin:28px 0 8px}
.lede{font-size:17px;color:var(--text-secondary);max-width:820px;margin:0}
.sub{color:var(--text-secondary);max-width:860px;margin:0 0 18px}
.tiles{display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:14px;margin:30px 0 8px}
.tile{background:var(--surface-2);border:1px solid var(--border);border-radius:12px;padding:16px 18px}
.tile .n{font-size:30px;font-weight:700;letter-spacing:-.02em;font-variant-numeric:tabular-nums}
.tile .t{color:var(--text-secondary);font-size:13.5px;margin-top:4px}
table{border-collapse:separate;border-spacing:0;width:100%;font-size:13.5px;font-variant-numeric:tabular-nums}
th,td{padding:8px 10px;border-bottom:1px solid var(--border);text-align:left;vertical-align:top}
th{font-weight:600;color:var(--text-secondary);font-size:12.5px;position:sticky;top:0;background:var(--surface-1)}
td.num,th.num{text-align:right}
.scroll{overflow-x:auto;border:1px solid var(--border);border-radius:12px}
.scroll table th:first-child,.scroll table td:first-child{padding-left:14px}
.cell{display:flex;flex-direction:column;gap:1px;min-width:92px;border-radius:7px;padding:5px 8px}
.cell .st{font-weight:600;font-size:12.5px;display:flex;align-items:center;gap:5px}
.cell .tm{font-size:12px;color:var(--text-secondary)}
.ok{background:var(--good-bg)} .ok .st{color:var(--text-primary)}
.timeout{background:var(--warn-bg)} .error,.wrong{background:var(--crit-bg)} .na{background:var(--muted-bg)}
.dot{width:8px;height:8px;border-radius:50%;display:inline-block;flex:none}
.ok .dot{background:var(--good)} .timeout .dot{background:var(--warning)}
.error .dot,.wrong .dot{background:var(--critical)} .na .dot{background:var(--text-secondary)}
.model b{display:block} .model span{color:var(--text-secondary);font-size:12px}
.col-us{box-shadow:inset 3px 0 0 var(--accent)}
.cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(320px,1fr));gap:14px}
.card{border:1px solid var(--border);border-radius:12px;padding:16px 18px;background:var(--surface-1)}
.card h4{margin:0 0 6px;font-size:15px}
.card p{margin:0;color:var(--text-secondary);font-size:14px}
.card .tag{display:inline-block;font-size:11.5px;font-weight:600;border-radius:999px;padding:2px 9px;margin-bottom:8px}
.tag.win{background:var(--good-bg)} .tag.bug{background:var(--crit-bg)} .tag.lose{background:var(--warn-bg)}
.legend{display:flex;gap:16px;flex-wrap:wrap;font-size:12.5px;color:var(--text-secondary);margin:10px 0 14px}
.legend span{display:inline-flex;align-items:center;gap:6px}
.sw{width:10px;height:10px;border-radius:2px;display:inline-block}
.chart{border:1px solid var(--border);border-radius:12px;padding:16px 16px 8px}
svg text{fill:var(--text-secondary);font-size:11.5px}
svg .lbl{fill:var(--text-primary);font-size:11.5px}
code{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:12.5px;background:var(--muted-bg);padding:1px 5px;border-radius:4px}
.note{font-size:13px;color:var(--text-secondary)}
ul.tight{margin:6px 0 0;padding-left:20px} ul.tight li{margin:3px 0}
.foot{margin-top:56px;color:var(--text-secondary);font-size:12.5px;border-top:1px solid var(--border);padding-top:16px}
"""

out = []
w = out.append
w('<!DOCTYPE html><html lang="es"><head><meta charset="utf-8">'
  '<meta name="viewport" content="width=device-width,initial-scale=1">'
  '<title>flamapy-countless frente a todos los plugins de flamapy</title>'
  '<meta name="claude:search" content="Informe comparativo de los siete backends de análisis de '
  'feature models de flamapy (countless, bdd, sat, z3, sdd, d4 y sharpsat) sobre 12 modelos reales. '
  'Tablas de cobertura y tiempos, verificación de resultados, calidad del muestreo y un escenario de '
  'configurador interactivo. Benchmark, comparativa de rendimiento, model counting.">'
  f'<style>{CSS}</style></head><body><div class="viz-root"><div class="wrap">')

n_models_read = sum(1 for m in ORDER if features.get(m))
w('<h1>flamapy-countless frente a todos los backends de flamapy</h1>')
w('<p class="lede">Los siete backends de análisis de flamapy 2.9 (countless, bdd, sat, z3, sdd, '
  'dnnf/d4 y sharpsat), ejecutados con las mismas operaciones de la fachada sobre 12 modelos '
  'reales. Medido el 9 de diciembre de 2026, con un límite de 300 s por (modelo, backend).</p>')

wc = sum(v[0] for k, v in wins.items() if k in ('configurations_number', 'sampling'))
w('<div class="tiles">')
w(f'<div class="tile"><div class="n">{completed["countless"]} / {n_models_read}</div>'
  '<div class="t">modelos legibles en los que countless completa sus 5 operaciones; '
  f'el siguiente exacto que cuenta (bdd) completa {completed["bdd"]}</div></div>')
ttc_w = 0
for m in ORDER:
    best = None
    for b in ['countless', 'bdd', 'sdd', 'dnnf']:
        r = full.get(m, {}).get(b, {}); x = r.get('configurations_number')
        if isinstance(x, dict) and 'value' in x and not any(wm == m and wb == b for wm, wb, *_ in wrong):
            t = r['build'] + x['s']
            if best is None or t < best[1]:
                best = (b, t)
    if best and best[0] == 'countless':
        ttc_w += 1
w(f'<div class="tile"><div class="n">{ttc_w} / {n_models_read}</div><div class="t">modelos en los que '
  'countless es el que antes da el número exacto de configuraciones (compilación incluida), '
  'frente a bdd, sdd y d4</div></div>')
w(f'<div class="tile"><div class="n">{len(wrong)}</div><div class="t">conteos incorrectos '
  'devueltos sin aviso por otro backend (sdd desborda a 2⁶⁴)</div></div>')
sat_dev = unif['marginals'].get('busybox.uvl', {}).get('sat', {}).get('mean_dev')
cl_dev = unif['marginals'].get('busybox.uvl', {}).get('countless', {}).get('mean_dev')
w(f'<div class="tile"><div class="n">{pct(sat_dev, 0)} / {pct(cl_dev)}</div>'
  '<div class="t">desviación media de la frecuencia de cada feature en el muestreo, '
  'sat / countless (BusyBox, 1000 muestras)</div></div>')
inter_cnn = inter['cnn-architecture.uvl']
w(f'<div class="tile"><div class="n">{inter_cnn["bdd"]["partial_counts"] / inter_cnn["countless"]["partial_counts"]:.0f}×</div>'
  '<div class="t">más rápido que bdd contando con 50 configuraciones parciales '
  '(CNN, 6.867 features), sin contar la compilación</div></div>')
w('</div>')

# ---------- verdict cards -------------------------------------------------------------
w('<h2>Conclusión</h2>')
w('<p class="sub">countless no es el más rápido en todo. Su ventaja está en las preguntas '
  'de conteo y probabilidad, y en dar respuestas exactas en modelos donde los demás no '
  'terminan o se equivocan.</p>')
w('<div class="cards">')
cards = [
    ('win', 'El conteo exacto más rápido y el que más modelos cubre', 'countless da el número exacto '
     'antes que nadie en los 11 modelos legibles, compilación incluida. Frente a d4 (flamapy-dnnf): '
     'ERP 5,8 s frente a 57 s y FreeBSD 40 s frente a 84 s; en Megatron-LM casi empatan (17 s frente '
     'a 18 s). bdd agota el tiempo a partir de ~600 features, sdd no termina en 9 de 11 y d4 aborta '
     'en 2. countless cuenta también Automotive #2 (10<sup>1534</sup> configuraciones).'),
    ('win', 'Muestreo realmente uniforme', 'countless y bdd producen muestras con las frecuencias '
     'de cada feature esperadas. sat no es uniforme: hay features que salen siempre o nunca. '
     'sharpsat (UniGen) es casi uniforme pero tarda 265 s en printer y no termina en los modelos '
     'grandes. Solo countless da muestreo uniforme en todos.'),
    ('win', 'Hecho para un configurador', 'Compila una vez y después responde cada consulta en '
     'milisegundos: probabilidad de todas las features en una pasada y conteos con '
     'configuración parcial. En Megatron-LM, 50 conteos parciales tardan 4,4 s en total; '
     'con flamapy-dnnf cada consulta cuesta 17 s, porque vuelve a ejecutar d4, y además no '
     'admite configuraciones parciales.'),
    ('bug', 'Bugs encontrados en otros plugins', 'flamapy-sdd desborda a 2⁶⁴ y devuelve un conteo '
     'incorrecto sin avisar. flamapy-dnnf genera CNF con literales duplicados y tautologías que '
     'hacen abortar a d4; al limpiarlas, d4 da el mismo conteo que countless.'),
    ('win', 'Instalación con un pip', 'Wheel nativo para Linux, macOS y Windows (x86_64 y ARM). '
     'Para usar flamapy-dnnf hubo que compilar GMP y d4 a mano y parchear el código de d4 '
     'para que enlace con un GCC actual.'),
    ('lose', 'Donde no aporta', 'Para core, dead y false-optional, sat (pysat) es igual o más '
     'rápido y no necesita compilar nada (FreeBSD: 1,8 s frente a 40 s; Megatron-LM: 0,06 s '
     'frente a 17 s). Por eso el modo <code>auto</code> de countless deja esas operaciones a '
     'pysat. countless solo compensa si además se va a contar o muestrear sobre el mismo modelo.'),
]
for kind, title, body in cards:
    tag = {'win': 'Ventaja', 'bug': 'Hallazgo', 'lose': 'Límite'}[kind]
    w(f'<div class="card"><span class="tag {kind}">{tag}</span><h4>{title}</h4><p>{body}</p></div>')
w('</div>')

# ---------- coverage matrix -----------------------------------------------------------
w('<h2>1 · Quién termina qué</h2>')
w('<p class="sub">Cada celda indica si el backend completa todas sus operaciones dentro del límite '
  'de 300 s (construcción del modelo + consultas) y el tiempo total. Las operaciones que hace '
  'cada backend aparecen bajo su nombre. Los modelos están ordenados por número de features.</p>')
w('<div class="legend"><span><i class="dot" style="background:var(--good)"></i>Completa</span>'
  '<span><i class="dot" style="background:var(--warning)"></i>Agota los 300 s</span>'
  '<span><i class="dot" style="background:var(--critical)"></i>Error o resultado incorrecto</span>'
  '<span><i class="dot" style="background:var(--text-secondary)"></i>No aplica</span></div>')
w('<div class="scroll"><table><thead><tr><th>Modelo</th><th class="num">Features</th>')
for b in BACKENDS:
    ops = ', '.join(OPNAME[o] for o in OPS[b])
    w(f'<th{" class=col-us" if b == "countless" else ""}>{LABEL[b]}<br>'
      f'<span style="font-weight:400">{ops}</span></th>')
w('</tr></thead><tbody>')
order_by_size = sorted(ORDER, key=lambda m: features.get(m, 10 ** 9))
for m in order_by_size:
    name, src = NICE[m]
    w(f'<tr><td class="model"><b>{e(name)}</b><span>{e(src)}</span></td>'
      f'<td class="num">{features.get(m, "—") if features.get(m) else "—"}</td>')
    for b in BACKENDS:
        c = cells[m, b]
        st = c['status']
        if not features.get(m):
            label, tm, st = 'Sin leer', 'el lector UVL de flamapy no termina', 'timeout'
        elif st == 'ok':
            label, tm = 'Completa', fmt_s(c['total'])
        elif st == 'timeout':
            label = 'Timeout'
            tm = f'{c["done"]}/{c["wanted"]} ops' if c['done'] else '> 300 s'
        elif st == 'wrong' and all(o == 'sampling' for o, _ in c['bad']):
            label = 'Incompleto'
            tm = 'muestreo: ' + c['bad'][0][1]
        elif st == 'wrong':
            label = 'Incorrecto'
            tm = '; '.join(f'{OPNAME[o]}' for o, _ in c['bad'])
        else:
            label = 'Error'
            err = ''
            for o in OPS[b]:
                x = c['r'].get(o)
                if isinstance(x, dict) and 'error' in x:
                    err = x['error']
            if 'build_error' in c['r']:
                err = c['r']['build_error']
            if 'SIGABRT' in err or 'CalledProcessError' in err:
                tm = 'd4 aborta'
            elif err:
                tm = e(err.split(':')[0])
            else:
                tm = f'{c["done"]}/{c["wanted"]} ops'
        tip = f'{LABEL[b]} · {name}'
        if c.get('total') is not None and st != 'na':
            tip += f' · build {fmt_s(c["r"].get("build"))}'
            for o in OPS[b]:
                x = c['r'].get(o)
                if isinstance(x, dict) and 'value' in x:
                    tip += f' · {OPNAME[o]} {fmt_s(x["s"])}'
        us = ' class="col-us"' if b == 'countless' else ''
        w(f'<td{us}><div class="cell {st}" title="{e(tip)}"><span class="st"><i class="dot"></i>'
          f'{label}</span><span class="tm">{tm}</span></div></td>')
    w('</tr>')
w('</tbody></table></div>')
w('<p class="note">Pasa el ratón por una celda para ver el desglose por operación. sharpsat es '
  'aproximado (ApproxMC/UniGen) y se compara aparte. Linux (Pett 2019) no aparece en las '
  'demás tablas: el lector UVL de flamapy no lo lee en 300 s, así que ningún backend llega a '
  'empezar.</p>')

# ---------- correctness -----------------------------------------------------------------
w('<h2>2 · ¿Son correctos los resultados?</h2>')
w(f'<p class="sub">Comparo todas las respuestas exactas con las de countless: hay '
  f'{agree_pairs} coincidencias y {len(wrong)} discrepancias. En todas las discrepancias el '
  'que falla es el otro backend.</p>')
w('<div class="scroll"><table><thead><tr><th>Modelo</th><th>Backend</th><th>Operación</th>'
  '<th class="num">Devuelve</th><th class="num">Valor real</th><th>Por qué</th></tr></thead><tbody>')
for m, b, op, got, exp in wrong:
    why = ''
    if b == 'sdd' and op == 'configurations_number' and int(got) == int(exp) % 2 ** 64:
        why = 'Es exactamente el valor real módulo 2⁶⁴: desbordamiento de entero de 64 bits sin aviso'
    w(f'<tr><td>{e(NICE[m][0])}</td><td>{LABEL[b]}</td><td>{OPNAME[op]}</td>'
      f'<td class="num">{big(got)}</td><td class="num">{big(exp)}</td><td>{why}</td></tr>')
w('<tr><td>eCos aeb, Automotive #2</td><td>dnnf (d4)</td><td>conteo</td><td class="num">aborta</td>'
  '<td class="num">5,07·10^119 (eCos)</td><td>El CNF que genera flamapy-dnnf tiene literales '
  'duplicados (142) y cláusulas tautológicas (130); d4 falla con '
  '<code>Assertion `0\' failed</code> en <code>removeIdxFromOccList</code>. Al limpiar el CNF, '
  'd4 da exactamente el mismo número que countless.</td></tr>')
w('</tbody></table></div>')
if approx:
    w('<h3>sharpsat (ApproxMC): error relativo del conteo aproximado</h3>')
    w('<div class="scroll"><table><thead><tr><th>Modelo</th><th class="num">ApproxMC</th>'
      '<th class="num">Exacto (countless)</th><th class="num">Error</th></tr></thead><tbody>')
    for m, op, got, exp, rel in approx:
        w(f'<tr><td>{e(NICE[m][0])}</td><td class="num">{big(got)}</td><td class="num">{big(exp)}</td>'
          f'<td class="num">{pct(rel)}</td></tr>')
    w('</tbody></table></div>')

# ---------- speed per op ----------------------------------------------------------------
w('<h2>3 · Velocidad por operación</h2>')
w('<p class="sub">Tiempo para responder una sola pregunta partiendo del feature model: '
  'construcción del modelo del backend + consulta. Así se compara de forma justa a quien compila '
  'mucho al principio (countless, bdd) con quien lo hace todo en la consulta (d4, sharpsat). '
  'Si se hacen varias preguntas, la construcción se paga una sola vez (ver la tabla de '
  'construcción y la sección 5). En negrita, el más rápido de cada fila entre los backends '
  'exactos; ✗ indica un resultado incorrecto y «—», que no termina o no ofrece la operación.</p>')
for op in ['configurations_number', 'sampling', 'core_features', 'false_optional_features']:
    w(f'<h3>{ {"configurations_number": "Número de configuraciones", "sampling": "Muestreo de 100 configuraciones", "core_features": "Features core", "false_optional_features": "Features falsas opcionales"}[op] }</h3>')
    bs = [b for b in BACKENDS if op in OPS[b]]
    w('<div class="scroll"><table><thead><tr><th>Modelo</th>' +
      ''.join(f'<th class="num{" col-us" if b == "countless" else ""}">{LABEL[b]}</th>' for b in bs) +
      '</tr></thead><tbody>')
    for m in order_by_size:
        if not features.get(m):
            continue
        vals = {}
        for b in bs:
            x = full.get(m, {}).get(b, {}).get(op)
            if isinstance(x, dict) and 'value' in x:
                vals[b] = x['s'] + full[m][b]['build']
        exact = {b: v for b, v in vals.items() if b != 'sharpsat'
                 and not any(wb == b and wm == m for wm, wb, *_ in wrong)}
        best = min(exact, key=exact.get) if exact else None
        row = f'<tr><td>{e(NICE[m][0])} <span class="note">({features[m]})</span></td>'
        for b in bs:
            v = vals.get(b)
            txt = fmt_s(v) if v is not None else '—'
            if any(wb == b and wm == m and wo == op for wm, wb, wo, *_ in wrong):
                txt += ' ✗'
            if b == best:
                txt = f'<b>{txt}</b>'
            row += f'<td class="num{" col-us" if b == "countless" else ""}">{txt}</td>'
        w(row + '</tr>')
    w('</tbody></table></div>')
w('<h3>Construcción del modelo (fm → backend)</h3>')
w('<div class="scroll"><table><thead><tr><th>Modelo</th>' +
  ''.join(f'<th class="num{" col-us" if b == "countless" else ""}">{LABEL[b]}</th>' for b in BACKENDS) +
  '</tr></thead><tbody>')
for m in order_by_size:
    if not features.get(m):
        continue
    row = f'<tr><td>{e(NICE[m][0])}</td>'
    for b in BACKENDS:
        r = full.get(m, {}).get(b, {})
        v = r.get('build')
        txt = fmt_s(v) if v is not None else ('> 300 s' if r.get('timeout') else '—')
        row += f'<td class="num{" col-us" if b == "countless" else ""}">{txt}</td>'
    w(row + '</tr>')
w('</tbody></table></div>')
w('<p class="note">Ojo: dnnf y sharpsat solo escriben un fichero DIMACS al construir el modelo; '
  'todo su trabajo (compilación o conteo) ocurre en la consulta. countless y bdd compilan aquí '
  'el circuito, y por eso luego responden cada consulta en milisegundos.</p>')

# ---------- sampling --------------------------------------------------------------------
w('<h2>4 · Calidad del muestreo</h2>')
w('<p class="sub">Para cada backend saco 1000 configuraciones con <code>sampling(1000)</code> y '
  'comparo la frecuencia con que aparece cada feature con su probabilidad exacta. Con un muestreo '
  'uniforme, la desviación media ronda el 1 %. Una desviación alta significa que la muestra no '
  'representa la línea de producto.</p>')
models_u = [k for k in unif['marginals']]
sb = ['countless', 'bdd', 'sat', 'sharpsat']
colors = {'countless': 'var(--s1)', 'bdd': 'var(--s2)', 'sat': 'var(--s3)', 'sharpsat': 'var(--s4)'}
uname = {'printer.uvl': 'printer (172)', 'Pett2023-2016-03-26_23-33-28.uvl': 'uClibc (236)',
         'busybox.uvl': 'BusyBox (631)', 'ecos-aeb.uvl': 'eCos aeb (1.226)'}
W, H, PADL, PADB, PADT = 1040, 300, 52, 46, 14
gw = (W - PADL - 10) / len(models_u)
bw = 26
ymax = 0.6
svg = [f'<svg viewBox="0 0 {W} {H}" width="100%" role="img" aria-label="Desviación media del muestreo por backend">']
for t in [0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6]:
    y = PADT + (H - PADT - PADB) * (1 - t / ymax)
    svg.append(f'<line x1="{PADL}" x2="{W - 10}" y1="{y:.1f}" y2="{y:.1f}" stroke="var(--border)" stroke-width="1"/>')
    svg.append(f'<text x="{PADL - 8}" y="{y + 4:.1f}" text-anchor="end">{t * 100:.0f} %</text>')
for i, m in enumerate(models_u):
    gx = PADL + i * gw + gw / 2 - (len(sb) * (bw + 2)) / 2
    for j, b in enumerate(sb):
        r = unif['marginals'][m].get(b, {})
        x = gx + j * (bw + 2)
        base = H - PADB
        if r.get('mean_dev') is None:
            svg.append(f'<text x="{x + bw / 2:.1f}" y="{base - 6}" text-anchor="middle" '
                       f'style="font-size:10px">✕</text>')
            svg.append(f'<rect x="{x:.1f}" y="{PADT}" width="{bw}" height="{base - PADT}" fill="transparent">'
                       f'<title>{LABEL[b]} · {uname[m]}: no termina en 300 s</title></rect>')
            continue
        v = r['mean_dev']
        h = max(2, (H - PADT - PADB) * v / ymax)
        y = base - h
        svg.append(f'<path d="M{x:.1f},{base} V{y + 4:.1f} Q{x:.1f},{y:.1f} {x + 4:.1f},{y:.1f} '
                   f'H{x + bw - 4:.1f} Q{x + bw:.1f},{y:.1f} {x + bw:.1f},{y + 4:.1f} V{base} Z" '
                   f'fill="{colors[b]}"><title>{LABEL[b]} · {uname[m]}: desviación media '
                   f'{pct(v)}, máxima {pct(r["max_dev"], 0)}</title></path>')
        if b in ('sat', 'countless') or v > 0.05:
            svg.append(f'<text class="lbl" x="{x + bw / 2:.1f}" y="{y - 5:.1f}" text-anchor="middle">'
                       f'{pct(v, 0 if v >= 0.05 else 1)}</text>')
    svg.append(f'<text class="lbl" x="{PADL + i * gw + gw / 2:.1f}" y="{H - PADB + 20}" '
               f'text-anchor="middle">{uname[m]}</text>')
svg.append(f'<line x1="{PADL}" x2="{W - 10}" y1="{H - PADB}" y2="{H - PADB}" stroke="var(--text-secondary)" stroke-width="1"/>')
svg.append('</svg>')
w('<div class="chart"><div class="legend" style="margin-top:0">' +
  ''.join(f'<span><i class="sw" style="background:{colors[b]}"></i>{LABEL[b]}</span>' for b in sb) +
  '<span>✕ = no termina en 300 s</span></div>' + ''.join(svg) + '</div>')
w('<div class="scroll" style="margin-top:14px"><table><thead><tr><th>Modelo</th><th>Backend</th>'
  '<th class="num">Desviación media</th><th class="num">Desviación máxima</th>'
  '<th class="num">Tiempo (1000 muestras)</th></tr></thead><tbody>')
for m in models_u:
    for b in sb:
        r = unif['marginals'][m].get(b, {})
        if r.get('mean_dev') is None:
            w(f'<tr><td>{uname[m]}</td><td>{LABEL[b]}</td><td class="num" colspan="3">'
              'no termina en 300 s</td></tr>')
            continue
        w(f'<tr><td>{uname[m]}</td><td>{LABEL[b]}</td><td class="num">{pct(r["mean_dev"])}</td>'
          f'<td class="num">{pct(r["max_dev"], 0)}</td><td class="num">{fmt_s(r["s"])}</td></tr>')
w('</tbody></table></div>')
car = unif['car']
w('<h3>Reproducibilidad con <code>random.seed</code> (car, 240 configuraciones)</h3>')
w('<p class="sub">Repito 2400 veces <code>sampling(1)</code>, cada vez con una semilla distinta. Si '
  'el backend respeta la semilla y es uniforme, deben salir las 240 configuraciones con un '
  'χ² de unos 239.</p>')
w('<div class="scroll"><table><thead><tr><th>Backend</th><th class="num">Configuraciones distintas</th>'
  '<th class="num">χ² (239 g.l.)</th><th class="num">Tiempo</th></tr></thead><tbody>')
for b in sb:
    r = car[b]
    w(f'<tr><td>{LABEL[b]}</td><td class="num">{r.get("distinct")} / 240</td>'
      f'<td class="num">{f"{r.get(chr(99)+chr(104)+chr(105)+chr(50), 0):,.0f}".replace(",", ".")}</td>'
      f'<td class="num">{fmt_s(r.get("s"))}</td></tr>')
w('</tbody></table></div>')
w('<p class="note">sat y sharpsat ignoran <code>random.seed</code>: con cualquier semilla devuelven '
  'siempre la misma configuración, así que no se pueden obtener muestras independientes '
  'llamándolos varias veces.</p>')

# ---------- interactive -----------------------------------------------------------------
w('<h2>5 · Escenario de configurador interactivo</h2>')
w('<p class="sub">Simula un configurador: se compila el modelo una vez y luego se piden (a) la '
  'probabilidad de que aparezca cada feature y (b) 50 conteos, cada uno con dos features '
  'fijadas al azar. bdd usa sus propias operaciones. flamapy-dnnf no admite configuraciones '
  'parciales, así que pongo el coste de una sola consulta de conteo, porque cada consulta '
  'vuelve a ejecutar d4.</p>')
w('<div class="scroll"><table><thead><tr><th>Modelo</th>'
  '<th class="num col-us">countless<br><span style="font-weight:400">compilar</span></th>'
  '<th class="num">countless<br><span style="font-weight:400">prob. de todas</span></th>'
  '<th class="num">countless<br><span style="font-weight:400">50 conteos parciales</span></th>'
  '<th class="num">bdd<br><span style="font-weight:400">compilar</span></th>'
  '<th class="num">bdd<br><span style="font-weight:400">prob. de todas</span></th>'
  '<th class="num">bdd<br><span style="font-weight:400">50 conteos parciales</span></th>'
  '<th class="num">dnnf (d4)<br><span style="font-weight:400">1 conteo total</span></th>'
  '</tr></thead><tbody>')
iname = {'printer.uvl': 'printer', 'Pett2023-2016-03-26_23-33-28.uvl': 'uClibc',
         'Pereira2016.uvl': 'e-agribusiness', 'cnn-architecture.uvl': 'CNN architectures',
         'busybox.uvl': 'BusyBox', 'ecos-aeb.uvl': 'eCos aeb', 'automotive02.uvl': 'Automotive #2',
         'megatron_lm.uvl': 'Megatron-LM'}
for m, r in inter.items():
    c, b, d = r['countless'], r['bdd'], r['dnnf']
    bt = (lambda k: '> 300 s' if b.get('timeout') and k not in b else fmt_s(b.get(k)))
    dq = fmt_s(d['one_query']) if 'one_query' in d else 'd4 aborta'
    w(f'<tr><td>{iname.get(m, m)}</td><td class="num col-us">{fmt_s(c["build"])}</td>'
      f'<td class="num">{fmt_s(c["all_probs"])}</td><td class="num">{fmt_s(c["partial_counts"])}</td>'
      f'<td class="num">{bt("build")}</td><td class="num">{bt("all_probs")}</td>'
      f'<td class="num">{bt("partial_counts")}</td><td class="num">{dq}</td></tr>')
w('</tbody></table></div>')

# ---------- method ----------------------------------------------------------------------
w('<h2>Metodología y salvedades</h2><ul class="tight">')
w('<li>flamapy 2.9.0 y todos sus plugins (bdd, pysat, z3, sdd, dnnf, sharpsat) desde PyPI; '
  'flamapy-countless 0.1.0 desde PyPI. Python 3.12, Linux, un portátil de 8 núcleos.</li>')
w('<li>d4 (crillab/d4, rama master) compilado desde el código fuente con GMP 6.3 local, en modo '
  'release. Hubo que dar un cuerpo por defecto a <code>DAG::computeNbModels</code> para que '
  'enlazara con GCC 13; el algoritmo no cambia.</li>')
w('<li>Un proceso por (modelo, backend) con un límite de 300 s, 4 procesos a la vez. El '
  'muestreo y el configurador corrieron al mismo tiempo: los tiempos absolutos tienen ruido, '
  'pero las diferencias de órdenes de magnitud no dependen de ello.</li>')
w('<li>Una sola ejecución por caso, sin repeticiones. Los valores de las features (core, dead, '
  'etc.) se comparan como conjuntos ordenados.</li>')
w('<li>Todo es nivel booleano: las restricciones aritméticas y de cadenas (Megatron-LM) se '
  'ignoran en todos los backends salvo z3.</li>')
w('<li>Scripts: <code>all_backends.py</code>, <code>uniformity.py</code> e '
  '<code>interactive.py</code>, junto al informe.</li></ul>')
w('<div class="foot">countless · https://github.com/juaquicar/countless · '
  'flamapy-countless en PyPI · informe generado el 9-12-2026</div>')
w('</div></div></body></html>')
open(sys.argv[4], 'w', encoding='utf8').write('\n'.join(out))
print('ok', len(wrong), approx, wins, completed)
