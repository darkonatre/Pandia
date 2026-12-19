#!/usr/bin/env python3
"""Génère packaging/NOTICES-TIERS.txt, de façon déterministe.

Inventaire = graphe de dépendances normales réellement compilé
pour Windows (`cargo tree --target x86_64-pc-windows-msvc
--edges normal`), licences lues dans `cargo metadata`, textes
de licence et lignes de copyright relus dans les sources des
crates du registre Cargo local (aucun réseau, aucun texte
inventé). Une crate qui ne livre aucun fichier de licence
(AccessKit notamment) reçoit le texte canonique de sa licence,
repris d'une autre crate du même graphe, et c'est dit.

Relancer après tout changement de dépendances :
    python generer-notices.py
Le fichier produit est versionné et livré dans le paquet.
"""

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys

ICI = os.path.dirname(os.path.abspath(__file__))
RACINE = os.path.dirname(ICI)
SORTIE = os.path.join(ICI, "NOTICES-TIERS.txt")


def cargo():
    exe = shutil.which("cargo")
    if exe:
        return exe
    candidat = os.path.expanduser("~/.cargo/bin/cargo")
    if os.path.isfile(candidat):
        return candidat
    sys.exit("cargo introuvable (PATH ou ~/.cargo/bin)")


def lancer(args):
    return subprocess.run(
        [cargo()] + args, cwd=RACINE, capture_output=True,
        text=True, check=True).stdout


def paquets_windows():
    sortie = lancer([
        "tree", "--target", "x86_64-pc-windows-msvc",
        "--edges", "normal", "--prefix", "none",
        "--format", "{p}", "--offline"])
    noms = set()
    for ligne in sortie.splitlines():
        champs = ligne.split()
        if len(champs) >= 2 and champs[1].startswith("v"):
            noms.add((champs[0], champs[1][1:]))
    return noms


def fichiers_licence(dossier):
    trouves = []
    for nom in sorted(os.listdir(dossier)):
        chemin = os.path.join(dossier, nom)
        if os.path.isdir(chemin) and nom.upper() in ("LICENSES", "LICENCES"):
            for sous in sorted(os.listdir(chemin)):
                trouves.append(os.path.join(chemin, sous))
        elif nom.upper().startswith(("LICENSE", "LICENCE", "NOTICE", "COPYING")):
            trouves.append(chemin)
    return [c for c in trouves if os.path.isfile(c)]


def lire(chemin):
    with open(chemin, "rb") as f:
        brut = f.read()
    for encodage in ("utf-8", "latin-1"):
        try:
            return brut.decode(encodage)
        except UnicodeDecodeError:
            continue
    return brut.decode("utf-8", "replace")


def normaliser(texte):
    texte = texte.replace("\r\n", "\n").replace("\r", "\n")
    lignes = [l.rstrip() for l in texte.split("\n")]
    while lignes and not lignes[0].strip():
        lignes.pop(0)
    while lignes and not lignes[-1].strip():
        lignes.pop()
    return "\n".join(lignes)


def sans_copyright(texte):
    return "\n".join(
        l for l in texte.split("\n")
        if not re.match(r"\s*(copyright|\(c\)|©)", l, re.IGNORECASE))


BRUIT = ("[yyyy]", "{yyyy}", "copyright license",
         "copyright notice", "you must retain",
         "derivative works", "name of copyright owner")


def lignes_copyright(texte):
    return [l.strip() for l in texte.split("\n")
            if re.match(r"\s*(copyright|\(c\)|©)", l, re.IGNORECASE)
            and len(l.strip()) > 12
            and not any(b in l.lower() for b in BRUIT)]


# Textes canoniques reconnus par leur contenu, pour les crates
# sans fichier de licence livré.
SIGNATURES = {
    "MIT": "Permission is hereby granted, free of charge",
    "Apache-2.0": "Apache License",
    "BSL-1.0": "Boost Software License",
    "ISC": "Permission to use, copy, modify",
    "Zlib": "This software is provided 'as-is'",
    "Unlicense": "This is free and unencumbered software",
}


def main():
    meta = json.loads(lancer(
        ["metadata", "--format-version", "1", "--offline"]))
    windows = paquets_windows()
    paquets = [p for p in meta["packages"]
               if (p["name"], p["version"]) in windows
               and p["name"] != "pandia-neuf"]
    paquets.sort(key=lambda p: (p["name"].lower(), p["version"]))
    if not paquets:
        sys.exit("aucun paquet Windows trouvé, génération refusée")

    textes = {}       # empreinte -> texte complet (sans copyright)
    textes_par = {}   # (nom, version) -> [empreintes]
    copyrights = {}   # (nom, version) -> [lignes]
    canoniques = {}   # licence -> empreinte du texte canonique

    for p in paquets:
        cle = (p["name"], p["version"])
        dossier = os.path.dirname(p["manifest_path"])
        empreintes, droits = [], []
        for chemin in fichiers_licence(dossier):
            texte = normaliser(lire(chemin))
            if not texte:
                continue
            droits += lignes_copyright(texte)
            corps = normaliser(sans_copyright(texte))
            empreinte = hashlib.sha256(corps.encode()).hexdigest()[:16]
            textes.setdefault(empreinte, corps)
            if empreinte not in empreintes:
                empreintes.append(empreinte)
            for licence, signature in SIGNATURES.items():
                if signature in corps and licence not in canoniques:
                    # Texte canonique seulement s'il est complet,
                    # jamais un extrait qui porterait la signature.
                    complet = {
                        "MIT": "THE SOFTWARE IS PROVIDED",
                        "Apache-2.0": "END OF TERMS AND CONDITIONS",
                        "BSL-1.0": "machine-executable object code",
                        "ISC": "THE SOFTWARE IS PROVIDED",
                        "Zlib": "altered source versions",
                        "Unlicense": "public domain",
                    }[licence]
                    if complet in corps:
                        canoniques[licence] = empreinte
        textes_par[cle] = empreintes
        copyrights[cle] = sorted(set(droits))

    # Crates sans fichier livré : texte canonique de chaque
    # licence de leur expression, si on l'a dans le graphe.
    sans_fichier = []
    for p in paquets:
        cle = (p["name"], p["version"])
        if textes_par[cle]:
            continue
        expression = p.get("license") or ""
        jointes = [canoniques[l] for l in SIGNATURES
                   if re.search(r"(?<![\w-])" + re.escape(l) + r"(?![\w-])",
                                expression) and l in canoniques]
        textes_par[cle] = jointes
        sans_fichier.append((cle, expression, bool(jointes)))

    references = {}
    for cle, empreintes in textes_par.items():
        for e in empreintes:
            references.setdefault(e, []).append(cle)

    lignes = []
    lignes.append("Pandia — notices des composants tiers")
    lignes.append("======================================")
    lignes.append("")
    lignes.append(
        "Inventaire généré depuis le graphe de dépendances "
        "réellement")
    lignes.append(
        "compilé pour Windows (cargo tree, cible "
        "x86_64-pc-windows-msvc,")
    lignes.append(
        "dépendances normales seulement : ni les outils de "
        "compilation,")
    lignes.append(
        "ni les crates des autres systèmes). Textes relus dans "
        "les")
    lignes.append(
        "sources des crates ; régénérer avec "
        "packaging/generer-notices.py")
    lignes.append("après tout changement de dépendances.")
    lignes.append("")
    lignes.append(
        "La licence de Pandia lui-même n'est pas encore choisie "
        "(voir")
    lignes.append(
        "LICENCES.txt) : ce fichier ne la remplace pas et ne "
        "vaut pas")
    lignes.append("avis juridique.")
    lignes.append("")
    lignes.append(f"Composants tiers du graphe Windows : "
                  f"{len(paquets)}")
    # Empreinte FNV-1a 64 du Cargo.lock : le test de garde la
    # recalcule, donc tout changement de dependances sans
    # regeneration fait echouer les tests au lieu de deriver.
    # Normalisation CRLF/CR -> LF avant empreinte : un
    # checkout Windows (autocrlf) ne change pas les
    # dependances, il ne doit pas faire echouer le test de
    # garde ni changer l'empreinte annoncee. Meme regle
    # cote Rust (install::empreinte_verrou) et .gitattributes
    # (Cargo.lock eol=lf).
    verrou = open(os.path.join(RACINE, "Cargo.lock"), "rb").read()
    verrou = verrou.replace(b"\r\n", b"\n").replace(b"\r", b"\n")
    empreinte = 0xCBF29CE484222325
    for octet in verrou:
        empreinte ^= octet
        empreinte = (empreinte * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    lignes.append(f"Empreinte Cargo.lock (FNV-1a 64) : "
                  f"{empreinte:016x}")
    lignes.append("")

    for p in paquets:
        cle = (p["name"], p["version"])
        lignes.append(f"- {p['name']} {p['version']} — "
                      f"{p.get('license') or 'licence non déclarée'}")
        for droit in copyrights[cle]:
            lignes.append(f"    {droit}")
    lignes.append("")

    if sans_fichier:
        lignes.append("Crates sans fichier de licence livré dans leur "
                      "paquet")
        lignes.append("-" * 55)
        lignes.append(
            "Le texte canonique de leur licence déclarée, repris "
            "d'une")
        lignes.append(
            "autre crate du même graphe, est joint ci-dessous "
            "comme pour")
        lignes.append("les autres ; aucune ligne de copyright n'était "
                      "livrée.")
        for (nom, version), expression, joint in sans_fichier:
            etat = "texte joint" if joint else "TEXTE INTROUVABLE"
            lignes.append(f"- {nom} {version} — {expression} : {etat}")
        lignes.append("")

    lignes.append("Textes de licence complets")
    lignes.append("--------------------------")
    lignes.append(
        "Chaque texte distinct une seule fois, lignes de copyright "
        "retirées")
    lignes.append(
        "(elles sont sous chaque composant ci-dessus). Les "
        "composants")
    lignes.append("couverts par chaque texte sont nommés en tête.")
    lignes.append("")
    for empreinte in sorted(references,
                            key=lambda e: references[e][0][0].lower()):
        couverts = ", ".join(f"{n} {v}" for n, v in
                             sorted(references[empreinte]))
        lignes.append(f"--- Texte {empreinte} — couvre : {couverts}")
        lignes.append("")
        lignes.append(textes[empreinte])
        lignes.append("")

    contenu = "\n".join(lignes).rstrip() + "\n"
    with open(SORTIE, "w", encoding="utf-8", newline="\n") as f:
        f.write(contenu)
    print(f"{SORTIE} : {len(paquets)} composants, "
          f"{len(references)} textes distincts, "
          f"{len(sans_fichier)} crates sans fichier livré, "
          f"{len(contenu.encode())} octets")


if __name__ == "__main__":
    main()
