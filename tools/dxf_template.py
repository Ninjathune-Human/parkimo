"""Génère src/dxf_template.dxf : squelette AutoCAD 2010 (DXF UTF-8) (en-tête, tables, calques, blocs
d'habillage), produit par ezdxf. Le moteur Rust y insère les entités. Usage : python3 tools/dxf_template.py
Les blocs véhicules et arbres sont construits depuis src/symbols.json (python3 tools/symbols.py)."""
import io
import json
import pathlib

import ezdxf

# Nom, couleur ACI, type de ligne, épaisseur (1/100 mm), description
LAYERS = [
    ("EMPRISE", 8, "DASHED", 13, "Emprise importee"),
    ("INFO", 7, "Continuous", 18, "Systeme de coordonnees et sources"),
    ("CAD_PARCELLES", 30, "Continuous", 18, "Cadastre : parcelles"),
    ("CAD_NUMEROS", 30, "Continuous", 13, "Cadastre : numeros de parcelle"),
    ("CAD_FEUILLES", 211, "DASHED", 35, "Cadastre : feuilles et sections"),
    ("CAD_COMMUNES", 170, "DASHDOT", 50, "Cadastre : limites communales"),
    ("OCC_VOIRIE", 9, "Continuous", 13, "Occupation du sol : voirie (domaine non cadastre)"),
    ("OCC_BATI", 8, "Continuous", 25, "Occupation du sol : bati"),
    ("OCC_VEGETATION", 94, "Continuous", 13, "Occupation du sol : vegetation"),
    ("TER_COURBES", 33, "Continuous", 13, "Relief : courbes de niveau, a leur altitude"),
    ("TER_COURBES_MAITRESSES", 32, "Continuous", 25, "Relief : courbes maitresses, a leur altitude"),
    ("TER_ALTITUDES", 32, "Continuous", 13, "Relief : altitude des courbes maitresses (m NGF)"),
    ("PRJ_PARCELLE", 7, "Continuous", 50, "Projet : parcelle d'etude"),
    ("PRJ_RECUL", 40, "DASHED", 18, "Projet : limites de recul"),
    ("PRJ_VOIRIE", 8, "Continuous", 35, "Projet : limite des surfaces enrobees"),
    ("PRJ_PIETONS", 7, "Continuous", 18, "Projet : bandes et passages pietons"),
    ("PRJ_PLACES", 7, "Continuous", 18, "Projet : places standard"),
    ("PRJ_PLACES_PMR", 150, "Continuous", 18, "Projet : places PMR"),
    ("PRJ_PLACES_IRVE", 3, "Continuous", 18, "Projet : places pre-equipees IRVE"),
    ("PRJ_PLACES_IRVE_EQ", 83, "Continuous", 18, "Projet : places IRVE equipees (borne installee)"),
    ("PRJ_VOIRIE_BAS", 8, "DASHED", 25, "Projet : voie du niveau bas (parc en pente)"),
    ("PRJ_PLACES_BAS", 7, "DASHED", 13, "Projet : places standard du niveau bas"),
    ("PRJ_PLACES_IRVE_BAS", 3, "DASHED", 13, "Projet : places pre-equipees IRVE du niveau bas"),
    ("PRJ_PLACES_IRVE_EQ_BAS", 83, "DASHED", 13, "Projet : places IRVE equipees du niveau bas"),
    ("PRJ_ILOTS", 92, "Continuous", 18, "Projet : ilots plantes"),
    ("PRJ_BATIMENTS", 7, "Continuous", 50, "Projet : batiments"),
    ("PRJ_ESPACES_VERTS", 92, "Continuous", 18, "Projet : espaces verts"),
    ("PRJ_NOUES", 94, "Continuous", 18, "Projet : noues entre rangees"),
    ("PRJ_BASSIN_TALUS_HAUT", 94, "Continuous", 35, "Projet : bassin de retention, haut de talus"),
    ("PRJ_BASSIN_TALUS_BAS", 94, "Continuous", 18, "Projet : bassin de retention, pied de talus"),
    ("PRJ_SERVITUDES", 6, "Continuous", 25, "Projet : servitudes"),
    ("PRJ_SIGNALISATION", 7, "Continuous", 13, "Projet : signalisation horizontale (sens de circulation)"),
    ("PRJ_RAMPES", 7, "Continuous", 25, "Projet : rampes entre niveaux (voie, sens de parcours, pente)"),
    ("PRJ_GIRATIONS", 5, "Continuous", 13, "Projet : epures de giration des rampes (NF P 91-100, 3.3)"),
    ("PRJ_NOYAUX", 7, "Continuous", 25, "Projet : escaliers et ascenseurs (PS 13)"),
    ("PRJ_PLATEFORME", 1, "Continuous", 25, "Projet : cote de la plate-forme (m NGF)"),
    ("PRJ_SURFACE", 8, "Continuous", 35, "Projet : voie de surface et rampe d'acces (parc enterre)"),
    ("PRJ_VENTILATION", 4, "Continuous", 25, "Projet : gaines et locaux de desenfumage (PS 18)"),
    ("STR_DALLE", 7, "Continuous", 35, "Structure : contour de dalle (parc en ouvrage)"),
    ("STR_POTEAUX", 7, "Continuous", 35, "Structure : poteaux"),
    ("STR_POUTRES", 7, "DASHED", 18, "Structure : poutres et solives (sous la dalle)"),
    ("STR_AXES", 1, "DASHDOT", 13, "Structure : files de la trame"),
    ("STR_REPERES", 1, "Continuous", 18, "Structure : reperes des files"),
    ("STR_DALLE_BAS", 7, "DASHED", 35, "Structure : contour du plateau bas (parc en pente)"),
    ("STR_MUR", 7, "Continuous", 50, "Structure : voiles, et mur sous la route d'un parc en pente"),
    ("STR_FACADES", 8, "Continuous", 25, "Facades : ventelles ou murs de remplissage"),
    ("COU_TERRAIN", 32, "Continuous", 25, "Coupes : sol fini, terre sous la route elargie"),
    ("COU_NATUREL", 33, "DASHED", 13, "Coupes : terrain naturel"),
    ("COU_OUVRAGE", 7, "Continuous", 25, "Coupes : route, plateaux, mur, poteaux"),
    ("COU_COTES", 1, "Continuous", 13, "Coupes : cotes, altitudes, limite de la parcelle"),
    ("HAB_VEHICULES", 8, "Continuous", 13, "Habillage : vehicules"),
    ("HAB_ARBRES", 94, "Continuous", 13, "Habillage : arbres"),
    ("GIR_TRAJECTOIRE", 7, "DASHED", 18, "Giration : trajectoire tracee (point guide)"),
    ("GIR_ROUES", 4, "Continuous", 13, "Giration : traces des roues (bords des pneus)"),
    ("GIR_CARROSSERIE", 30, "Continuous", 25, "Giration : enveloppe balayee par la carrosserie"),
    ("GIR_MARGE", 40, "DASHED", 13, "Giration : marge de securite autour de la carrosserie"),
    ("GIR_VEHICULE", 8, "Continuous", 13, "Giration : vehicule aux positions cles"),
    ("GIR_CONFLITS", 1, "Continuous", 35, "Giration : conflits et alertes"),
]

doc = ezdxf.new("R2010", setup=False, units=6)
doc.header["$MEASUREMENT"] = 1
doc.header["$LTSCALE"] = 1.0
doc.header["$PSLTSCALE"] = 1
doc.linetypes.add("DASHED", [1.5, 1.0, -0.5], description="Tirets __ __ __")
doc.linetypes.add("DASHDOT", [3.0, 2.0, -0.5, 0.0, -0.5], description="Mixte __ . __ .")
for name, color, lt, lw, desc in LAYERS:
    layer = doc.layers.add(name, color=color, linetype=lt, lineweight=lw)
    layer.description = desc
# Blocs d'habillage : entités sur le calque 0, couleur DUBLOC (elles prennent le calque de l'insertion).
# Les vitres des véhicules sont remplies en gris (couleur 8), les flèches au sol en plein.
root = pathlib.Path(__file__).resolve().parent.parent
sym = json.loads((root / "src" / "symbols.json").read_text(encoding="utf-8"))
BY = {"layer": "0", "color": 0}
for s in sym["vehicules"] + sym["arbres"] + sym["marquages"]:
    blk = doc.blocks.new(s["bloc"], base_point=(0, 0))
    for p in s["prims"]:
        if "c" in p:
            blk.add_circle(p["c"], p["r"], dxfattribs=BY)
            continue
        if p["k"] in ("glass", "paint"):
            # Vitres en gris ; peinture au sol pleine, couleur DUBLOC.
            h = blk.add_hatch(color=8 if p["k"] == "glass" else 0, dxfattribs={"layer": "0"})
            h.paths.add_polyline_path(p["p"], is_closed=True)
        blk.add_lwpolyline(p["p"], close=not p.get("o"), dxfattribs=BY)

buf = io.StringIO()
doc.write(buf)
out = pathlib.Path(__file__).resolve().parent.parent / "src" / "dxf_template.dxf"
out.write_text(buf.getvalue(), encoding="utf-8", newline="\n")
print(out, len(buf.getvalue()), "octets,", len(LAYERS), "calques")
