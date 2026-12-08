#!/usr/bin/env python3
"""Write yt_LANG.json (title, description with chapters, tags) from the film's chapter file."""
import json, sys
lang = sys.argv[1]
ch = json.load(open(f"countless_{lang}.chapters.json"))
NAMES = {
 "en": {"title": "How many ways?", "count": "A 1,535-digit number", "digits": "Every digit", "how": "Knowledge compilation",
        "galaxy": "The configuration galaxy", "collapse": "Every decision collapses the universe", "neural": "Neural-network architectures",
        "proof": "Validated", "cta": "Try it"},
 "es": {"title": "¿De cuántas formas?", "count": "Un número de 1.535 cifras", "digits": "Todas las cifras", "how": "Compilación de conocimiento",
        "galaxy": "La galaxia de configuraciones", "collapse": "Cada decisión colapsa el universo", "neural": "Arquitecturas de redes neuronales",
        "proof": "Validado", "cta": "Pruébalo"},
}[lang]
chapters = "\n".join(f"{int(c['at'] // 60)}:{int(c['at'] % 60):02d} {NAMES[c['scene']]}" for c in ch)
links = """App (in your browser, no install): https://juaquicar.github.io/countless/app/
Code (open source, AGPL-3.0): https://github.com/juaquicar/countless
Dossier: https://juaquicar.github.io/countless/"""
if lang == "en":
    title = "Counting 10^1534 software configurations, exactly | countless (Rust + WebAssembly)"
    desc = f"""A real automotive product line has 18,616 options. Its number of valid configurations has 1,535 digits. countless computes it exactly, in about a second, inside your browser.

{links}

countless is a d-DNNF knowledge compiler for feature models (UVL, the Universal Variability Language, and DIMACS), written in Rust and compiled to WebAssembly. It counts, conditions, finds core and dead features, and draws configurations uniformly at random. The app draws the configuration space as a galaxy that collapses as you decide.

Validated against brute force, the SoftVarE feature-model benchmark and flamapy (University of Seville).

{chapters}

Example models: SoftVarE feature-model benchmark (MIT). Synthetic voice (Piper)."""
    tags = ["Rust", "WebAssembly", "SAT", "#SAT", "model counting", "knowledge compilation", "d-DNNF", "feature models",
            "software product lines", "UVL", "variability", "flamapy", "open source", "computer science"]
else:
    title = "Contar exactamente 10^1534 configuraciones de software | countless (Rust + WebAssembly)"
    desc = f"""Una línea real de productos de automoción tiene 18.616 opciones. Su número de configuraciones válidas tiene 1.535 cifras. countless lo calcula exactamente, en un segundo, dentro de tu navegador.

App (en tu navegador, sin instalar nada): https://juaquicar.github.io/countless/app/
Código (open source, AGPL-3.0): https://github.com/juaquicar/countless
Dossier: https://juaquicar.github.io/countless/

countless es un compilador de conocimiento d-DNNF para modelos de características (UVL, el lenguaje universal de variabilidad, y DIMACS), escrito en Rust y compilado a WebAssembly. Cuenta, condiciona, encuentra opciones obligatorias e imposibles y saca configuraciones al azar de forma uniforme. La app dibuja el espacio de configuraciones como una galaxia que colapsa con cada decisión.

Validado contra fuerza bruta, el benchmark de modelos de SoftVarE y flamapy (Universidad de Sevilla).

{chapters}

Modelos de ejemplo: SoftVarE feature-model benchmark (MIT). Voz sintética (Piper)."""
    tags = ["Rust", "WebAssembly", "SAT", "conteo de modelos", "compilación de conocimiento", "d-DNNF", "modelos de características",
            "líneas de productos software", "UVL", "variabilidad", "flamapy", "código abierto", "informática"]
json.dump({"title": title, "description": desc, "tags": tags, "privacy": "unlisted", "language": lang},
          open(f"yt_{lang}.json", "w"), ensure_ascii=False, indent=1)
print(title, len(title))
