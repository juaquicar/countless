#!/usr/bin/env python3
"""Assemble the film.

    python3 make.py es timings   # synthesise the narration, write timings_es.json
    node record.mjs URL frames_es es timings_es.json
    python3 make.py es video     # cut the footage to the narration and join everything

Needs piper (with the voices in ./voices), ffmpeg and node with puppeteer-core.
"""
import json, os, subprocess as sp, sys, wave

lang, mode = sys.argv[1], (sys.argv[2] if len(sys.argv) > 2 else "video")
S = os.path.dirname(os.path.abspath(__file__))
OUT = f"{S}/build_{lang}"
os.makedirs(OUT, exist_ok=True)
VOICE = {"es": "es_ES-davefx-medium", "en": "en_US-ryan-high"}[lang]
FPS = 25
FACTS = json.load(open(f"{S}/facts.json"))

# (scene, kind, [(subtitle, spoken or None)])
ES = [
 ("title", "slide", [
  ("Tu coche, tu router, el sistema operativo de tu móvil: casi todo el software se configura.", None),
  ("Pero, ¿de cuántas formas distintas se puede configurar?", None),
 ]),
 ("count", "footage", [
  ("Este es el modelo real de una línea de productos de automoción: 18.616 opciones, unidas por reglas de qué exige qué y qué excluye qué.",
   "Este es el modelo real de una línea de productos de automoción: dieciocho mil seiscientas dieciséis opciones, unidas por reglas de qué exige qué, y qué excluye qué."),
  ("countless cuenta exactamente sus configuraciones válidas. Un número de 1.535 cifras. En menos de un segundo, dentro de tu navegador.",
   "cáuntles cuenta exactamente sus configuraciones válidas. Un número de mil quinientas treinta y cinco cifras. En menos de un segundo, dentro de tu navegador."),
 ]),
 ("digits", "footage", [
  ("No es una estimación. Son todas y cada una de sus cifras.", None),
 ]),
 ("how", "slide", [
  ("Contarlas una a una es imposible: no bastaría la edad del universo.", None),
  ("Así que countless compila las reglas en un circuito lógico, un d-DNNF.", "Así que cáuntles compila las reglas en un circuito lógico, un de de ene ene efe."),
  ("Ramifica, parte el problema en piezas independientes y recuerda las que ya ha resuelto. Sobre ese circuito, contar es solo sumar y multiplicar.", None),
 ]),
 ("galaxy", "footage", [
  ("Esto es BusyBox, la navaja suiza del Linux embebido. Cada estrella es una configuración válida, elegida al azar entre 10^141, todas con la misma probabilidad.",
   "Esto es bisi box, la navaja suiza del línux embebido. Cada estrella es una configuración válida, elegida al azar entre diez elevado a ciento cuarenta y uno, todas con la misma probabilidad."),
  ("Los brazos son las tres opciones que mejor parten el espacio por la mitad. La distancia al centro, el tamaño del producto.", None),
 ]),
 ("collapse", "footage", [
  ("Elige una opción y el universo colapsa: la mitad de los brazos se apaga, y el contador te dice exactamente cuánto has recortado.", None),
  ("Cada decisión te mete en un universo más pequeño. Lo que pasa a ser obligatorio se ilumina en dorado; lo que se vuelve imposible, se tacha.", None),
 ]),
 ("neural", "footage", [
  ("Funciona con cualquier modelo escrito en UVL, el lenguaje estándar de variabilidad. Por ejemplo, el espacio de arquitecturas de redes neuronales convolucionales: 10^630.",
   "Funciona con cualquier modelo escrito en u uve ele, el lenguaje estándar de variabilidad. Por ejemplo, el espacio de arquitecturas de redes neuronales convolucionales: diez elevado a seiscientos treinta."),
  ("Y puedes sacar una configuración al azar, con garantía de uniformidad: justo lo que necesitas para probar software sin sesgos.", None),
 ]),
 ("proof", "slide", [
  ("{PROOF_ES}", "{PROOF_ES_SPOKEN}"),
  ("Y cuando no coincide, el error está en la tabla publicada: flamapy, la herramienta de referencia de la Universidad de Sevilla, da el mismo número que countless.",
   "Y cuando no coincide, el error está en la tabla publicada: flamapái, la herramienta de referencia de la Universidad de Sevilla, da el mismo número que cáuntles."),
 ]),
 ("cta", "slide", [
  ("Es código abierto, escrito en Rust y compilado a WebAssembly. Pruébalo con tus propios modelos.", "Es código abierto, escrito en Rast y compilado a güeb asémbli. Pruébalo con tus propios modelos."),
  ("El enlace está en la descripción.", None),
 ]),
]
EN = [
 ("title", "slide", [
  ("Your car, your router, your phone's operating system: almost all software is configurable.", None),
  ("But in how many different ways?", None),
 ]),
 ("count", "footage", [
  ("This is the real model of an automotive product line: 18,616 options, tied together by rules about what requires what, and what excludes what.",
   "This is the real model of an automotive product line: eighteen thousand six hundred and sixteen options, tied together by rules about what requires what, and what excludes what."),
  ("countless counts its valid configurations exactly. A number with 1,535 digits. In under a second, inside your browser.",
   "Countless counts its valid configurations exactly. A number with one thousand five hundred and thirty five digits. In under a second, inside your browser."),
 ]),
 ("digits", "footage", [
  ("Not an estimate. Every single digit.", None),
 ]),
 ("how", "slide", [
  ("Counting them one by one is impossible: the age of the universe would not be enough.", None),
  ("So countless compiles the rules into a logic circuit, a d-DNNF.", "So countless compiles the rules into a logic circuit, a D D N N F."),
  ("It branches, splits the problem into independent pieces, and remembers the ones it has already solved. On that circuit, counting is just adding and multiplying.", None),
 ]),
 ("galaxy", "footage", [
  ("This is BusyBox, the Swiss-army knife of embedded Linux. Every star is one valid configuration, drawn at random from 10^141, all equally likely.",
   "This is BusyBox, the Swiss army knife of embedded Linux. Every star is one valid configuration, drawn at random from ten to the hundred and forty one, all equally likely."),
  ("The arms are the three options that split the space most evenly. The distance from the core is the size of the product.", None),
 ]),
 ("collapse", "footage", [
  ("Pick an option and the universe collapses: half the arms go dark, and the counter tells you exactly how much you cut.", None),
  ("Every decision drops you into a smaller universe. What becomes mandatory lights up in gold; what becomes impossible is struck out.", None),
 ]),
 ("neural", "footage", [
  ("It works with any model written in UVL, the standard variability language. For example, the space of convolutional neural-network architectures: 10^630.",
   "It works with any model written in U V L, the standard variability language. For example, the space of convolutional neural network architectures: ten to the six hundred and thirty."),
  ("And you can draw a configuration at random, guaranteed uniform: exactly what you need to test software without bias.", None),
 ]),
 ("proof", "slide", [
  ("{PROOF_EN}", "{PROOF_EN_SPOKEN}"),
  ("And where it disagrees, the published table is wrong: flamapy, the reference tool from the University of Seville, returns the same number as countless.",
   "And where it disagrees, the published table is wrong: flamapy, the reference tool from the University of Seville, returns the same number as countless."),
 ]),
 ("cta", "slide", [
  ("It is open source, written in Rust and compiled to WebAssembly. Try it with your own models.", None),
  ("The link is in the description.", None),
 ]),
]

def fill(s):
    for k, v in FACTS.items():
        s = s.replace("{" + k + "}", str(v))
    return s

SCENES = [(sid, kind, [(fill(a), fill(b) if b else None) for a, b in lines]) for sid, kind, lines in {"es": ES, "en": EN}[lang]]
run = lambda *a, **k: sp.run(a, check=True, stdout=sp.DEVNULL, stderr=sp.PIPE, **k)

def wav_len(p):
    with wave.open(p) as w: return w.getnframes() / w.getframerate()

def tts(text, out):
    stamp = out + ".txt"
    if os.path.exists(out) and os.path.exists(stamp) and open(stamp).read() == text: return
    sp.run([os.path.expanduser("~/.local/bin/piper"), "-m", f"{S}/voices/{VOICE}.onnx", "-f", out, "--length-scale", "1.04"],
           input=text.encode(), check=True, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
    open(stamp, "w").write(text)

def chunks(text, limit=58):
    words, out, cur = text.split(), [], ""
    for w in words:
        if cur and len(cur) + 1 + len(w) > limit: out.append(cur); cur = w
        else: cur = (cur + " " + w).strip()
    if cur: out.append(cur)
    if len(out) > 1 and len(out[-1]) < 14:
        last = out.pop(); out[-1] += " " + last
    return out

LEAD, GAP, TAIL = 0.5, 0.38, 0.9
# breathing room after the narration, so the pictures can finish what they are doing
EXTRA = {"count": 1.5, "digits": 1.0, "galaxy": 1.5, "collapse": 2.5, "neural": 2.0}
plan = []
for sid, kind, lines in SCENES:
    t, starts, wavs = LEAD, [], []
    for i, (sub, spoken) in enumerate(lines):
        w = f"{OUT}/{sid}_{i}.wav"; tts(spoken or sub, w); d = wav_len(w)
        starts.append(round(t, 2)); wavs.append((w, t, d, sub)); t += d + GAP
    dur = round((t - GAP + TAIL + EXTRA.get(sid, 0)) * FPS) / FPS
    plan.append((sid, kind, wavs, dur, starts))
if mode == "timings":
    json.dump({sid: {"dur": dur, "lines": starts} for sid, kind, _, dur, starts in plan if kind == "footage"}, open(f"{S}/timings_{lang}.json", "w"), indent=1)
    for sid, kind, _, dur, starts in plan: print(f"{sid:8} {kind:8} {dur:5.1f} s  lines at {starts}")
    print("total", round(sum(p[3] for p in plan), 1), "s")
    sys.exit()

ts = lambda t: f"{int(t // 3600)}:{int(t % 3600 // 60):02d}:{t % 60:05.2f}"
parts, srt, clock, chapters = [], [], 0.0, []
for sid, kind, wavs, dur, starts in plan:
    chapters.append((sid, clock))
    flt = "".join(f"[{i}:a]adelay={int(st * 1000)}:all=1[a{i}];" for i, (_, st, _, _) in enumerate(wavs))
    flt += "".join(f"[a{i}]" for i in range(len(wavs))) + f"amix=inputs={len(wavs)}:normalize=0,apad=whole_dur={dur},aresample=48000,pan=stereo|c0=c0|c1=c0[a]"
    cmd = ["ffmpeg", "-y", "-loglevel", "error"]
    for w, *_ in wavs: cmd += ["-i", w]
    run(*cmd, "-filter_complex", flt, "-map", "[a]", "-t", f"{dur}", f"{OUT}/{sid}.wav")
    cues = []
    for w, st, d, sub in wavs:
        cs = chunks(sub); total = sum(len(c) for c in cs); a = st
        for c in cs:
            b = a + d * len(c) / total; cues.append((a, b, c)); a = b
    ml, mr = (372, 30) if kind == "footage" else (140, 140)
    ass = f"""[Script Info]
ScriptType: v4.00+
PlayResX: 1920
PlayResY: 1080
WrapStyle: 0

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: S,Noto Sans,46,&H00FFFFFF,&H00FFFFFF,&H000F0805,&HA00F0805,1,0,0,0,100,100,0,0,3,10,0,2,{ml},{mr},58,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
"""
    for a, b, c in cues:
        ass += f"Dialogue: 0,{ts(a)},{ts(b)},S,,0,0,0,,{c}\n"
        srt.append((clock + a, clock + b, c))
    open(f"{OUT}/{sid}.ass", "w").write(ass)
    fade = f"fade=t=in:st=0:d=0.3,fade=t=out:st={dur - 0.3:.2f}:d=0.3"
    sub = f"subtitles={OUT}/{sid}.ass"
    if kind == "slide":
        png = f"{OUT}/{sid}.png"
        run("node", f"{S}/slide.mjs", f"{S}/slides.html", sid, lang, png)
        nf = int(dur * FPS)
        vf = f"scale=3840:2160:flags=lanczos,zoompan=z='1+0.03*on/{nf}':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d={nf}:s=1920x1080:fps={FPS},{sub},{fade},format=yuv420p"
        vin = ["-i", png]
    else:
        frames = f"{S}/frames_{lang}/{sid}"
        have = len(os.listdir(frames)) / FPS
        if have + 0.05 < dur: print(f"  note: {sid} footage is {have:.1f} s, narration needs {dur:.1f} s (last frame held)")
        vf = f"tpad=stop_mode=clone:stop_duration={dur},{sub},{fade},format=yuv420p"
        vin = ["-framerate", str(FPS), "-i", f"{frames}/f%05d.jpg"]
    run("ffmpeg", "-y", "-loglevel", "error", *vin, "-i", f"{OUT}/{sid}.wav", "-vf", vf, "-t", f"{dur}", "-r", str(FPS),
        "-c:v", "libx264", "-preset", "medium", "-crf", "18", "-c:a", "aac", "-b:a", "160k", "-shortest", f"{OUT}/{sid}.mp4")
    parts.append(f"{OUT}/{sid}.mp4"); clock += dur
    print(f"{sid}: {dur:.1f} s", flush=True)

open(f"{OUT}/list.txt", "w").write("".join(f"file '{p}'\n" for p in parts))
os.makedirs(f"{S}/../../out", exist_ok=True)
final = os.path.abspath(f"{S}/../../out/countless_{lang}.mp4")
run("ffmpeg", "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", f"{OUT}/list.txt", "-c", "copy", "-movflags", "+faststart", final)
st = lambda t: f"{int(t // 3600):02d}:{int(t % 3600 // 60):02d}:{int(t % 60):02d},{int(t * 1000 % 1000):03d}"
open(final[:-4] + ".srt", "w").write("".join(f"{i + 1}\n{st(a)} --> {st(b)}\n{c}\n\n" for i, (a, b, c) in enumerate(srt)))
json.dump([{"scene": s, "at": round(t, 1)} for s, t in chapters], open(final[:-4] + ".chapters.json", "w"))
print("total", f"{clock:.1f} s ->", final)
