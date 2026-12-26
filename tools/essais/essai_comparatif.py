"""Essai du comparatif des types de parc dans Chrome, services de l'IGN simulés : chiffres du plan, choix d'une
ligne, annulation, glisser, tableur, téléphone. Usage : essai_comparatif.py page.html dossier_des_captures"""
import array, json, math, pathlib, sys
from urllib.parse import parse_qs, urlparse
from playwright.sync_api import sync_playwright
html = pathlib.Path(sys.argv[1]).read_bytes()
out = pathlib.Path(sys.argv[2]); out.mkdir(exist_ok=True)
LON, LAT, R = 7.2, 43.8, 6378137
M = lambda lat: R * math.log(math.tan(math.pi / 4 + math.radians(lat) / 2))
K = math.cos(math.radians(LAT))
lidar, panne, errs = True, False, []


def altitude(lat):
    """Versant réglé : 100 m au centre de l'emprise, plat au sud, 9 % au nord."""
    y = (M(lat) - M(LAT)) * K
    return 100 + 0.09 * max(0, y)


def ign(route):
    u = urlparse(route.request.url); q = {k.upper(): v[0] for k, v in parse_qs(u.query).items()}
    cors = {"access-control-allow-origin": "*"}
    if u.path.endswith("/wms-r/wms"):
        if panne: return route.fulfill(status=503, headers=cors, body="indisponible")
        lat0, lon0, lat1, lon1 = map(float, q["BBOX"].split(",")); nx, ny = int(q["WIDTH"]), int(q["HEIGHT"])
        connu = lidar or "LIDAR" not in q["LAYERS"]
        a = array.array("f")
        for j in range(ny): a.extend([altitude(lat1 - (j + 0.5) * (lat1 - lat0) / ny) if connu else -9999] * nx)
        return route.fulfill(status=200, headers={**cors, "content-type": "image/x-bil;bits=32"}, body=a.tobytes())
    if u.path.endswith("/wfs/ows"):
        d = lambda x, y: [LON + x / (R * K) * 180 / math.pi, LAT + y / R * 180 / math.pi]
        f = [{"type": "Feature", "properties": {"idu": "06000000AA0001", "section": "AA", "numero": "0001"}, "geometry": {"type": "Polygon", "coordinates": [[d(-60, -45), d(60, -45), d(60, 45), d(-60, 45), d(-60, -45)]]}}] if q["TYPENAMES"].endswith("parcelle") else []
        return route.fulfill(status=200, headers=cors, content_type="application/json", body=json.dumps({"type": "FeatureCollection", "features": f, "numberMatched": len(f)}))
    route.abort()  # photo aérienne : sans objet ici


IMPORT = f"async () => {{ [mapv.x, mapv.y] = toMerc({LON}, {LAT}); enterMap(); defaultRect(260, 200, ...toMerc({LON}, {LAT})); await importArea(); const m = document.querySelector('#toast').textContent; studyParcel(0, false); fit(); return m; }}"
PRET = "COMP && !COMP.gele && COMP.lignes.every((l) => l.fait)"
LIGNES = "[...document.querySelectorAll('#comparatif button')].map((r) => ({ id: r.dataset.id, choisie: r.getAttribute('aria-checked') === 'true', libre: !r.disabled, nom: r.querySelector('b').textContent, note: r.querySelector('small').textContent, chiffres: [...r.children].slice(1).map((c) => c.textContent) }))"
with sync_playwright() as p:
    b = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=["--no-sandbox"])
    for name, vp in [("pc", {"width": 1440, "height": 900}), ("iphone", {"width": 390, "height": 844})]:
        ctx = b.new_context(viewport=vp, device_scale_factor=2 if name == "iphone" else 1, has_touch=name == "iphone")
        ctx.route("http://parkimo.localhost/", lambda r: r.fulfill(status=200, content_type="text/html; charset=utf-8", body=html))
        ctx.route("https://data.geopf.fr/**", ign)
        pg = ctx.new_page(); pg.on("pageerror", lambda e: errs.append(f"[{name}] {e}"))
        pg.goto("http://parkimo.localhost/"); pg.wait_for_function("typeof layout !== 'undefined' && !document.querySelector('#boot')", timeout=30000)
        # Sans relief : ni terre, ni mur, ni niveaux de surface.
        pg.evaluate("ouvrirPartie('comparatif')"); pg.wait_for_function(PRET, timeout=60000); L = pg.evaluate(LIGNES)
        assert [l["id"] for l in L] == ["surface1", "structure", "enterre", "pente"] and pg.evaluate("[...document.querySelectorAll('#comparatif > *')].every((r) => !r.children[2].offsetWidth && !r.children[3].offsetWidth && r.children[4].offsetWidth)"), L
        assert L[0]["choisie"] and L[0]["chiffres"][0] == pg.inner_text("#s-total"), L[0]
        pg.evaluate("fermerPartie()"); pg.evaluate(IMPORT); pg.wait_for_timeout(1500)
        pg.click("#liste [data-id=comparatif] .nom"); pg.wait_for_function("COMP.lignes.length === 6 && " + PRET, timeout=60000); pg.wait_for_timeout(300); L = pg.evaluate(LIGNES); print(name, json.dumps(L, ensure_ascii=False)); pg.screenshot(path=str(out / f"{name}-comparatif.png"))
        assert [l["id"] for l in L] == ["surface1", "surface2", "surface3", "structure", "enterre", "pente"] and all(l["libre"] or l["note"] in ("Ne tient pas", "Terrain trop plat") for l in L)
        # Rien ne dépasse du panneau, et chaque ligne se touche.
        assert pg.evaluate("(() => { const b = document.querySelector('#rg-corps'); return b.scrollWidth <= b.clientWidth && [...document.querySelectorAll('#comparatif button')].every((r) => r.offsetHeight >= 44); })()")
        # Chaque ligne donne le parc qu'elle annonce ; le comparatif reste le même, sans nouveau calcul.
        pg.evaluate("() => { window.avant = COMP; window.appels = 0; const f = workerCall; workerCall = (...a) => { if (a[0] === 'bilan_json') appels++; return f(...a); }; window.depart = snapshot(); }")
        for l in [l for l in L if l["libre"]][::-1]:
            pg.click(f"#comparatif [data-id={l['id']}]"); pg.wait_for_function(f"!COMP.gele && document.querySelector('#s-total').textContent === '{l['chiffres'][0]}' && !refining", timeout=60000); pg.wait_for_timeout(200)
            apres = pg.evaluate(LIGNES); assert [m["id"] for m in apres if m["choisie"]] == [l["id"]] and [m["chiffres"] for m in apres] == [m["chiffres"] for m in L], (l, apres)
        assert pg.evaluate("COMP === avant && appels === 0"), "le comparatif a été recalculé"
        pg.click("#b-undo"); pg.wait_for_timeout(300); pg.wait_for_function(PRET, timeout=60000); assert [m["id"] for m in pg.evaluate(LIGNES) if m["choisie"]] == [[l for l in L if l["libre"]][1]["id"]]
        pg.click("#b-redo"); pg.wait_for_timeout(300); pg.wait_for_function(PRET, timeout=60000)
        # Un glisser atténue les chiffres, un seul calcul suit ; une place plus large, et tout change.
        pg.evaluate("() => { appels = 0; const x = site.parcel[1][0]; for (let i = 1; i <= 5; i++) { site.parcel[1][0] = x - i; solve(true); } }"); assert pg.evaluate("document.querySelectorAll('#comparatif .attend').length") == 6
        pg.evaluate("solve(false)"); pg.wait_for_timeout(500); pg.wait_for_function(PRET + " && COMP !== avant", timeout=60000); assert pg.evaluate("appels") == 6 and not pg.evaluate("document.querySelectorAll('#comparatif .attend').length")
        xls = pg.evaluate("buildXls()"); xls = xls if isinstance(xls, str) else json.dumps(xls, ensure_ascii=False); assert "Comparatif des types de parc" in xls and "undefined" not in xls and "NaN" not in xls
        ctx.close()
    b.close()
print("erreurs :", len(errs)); [print(" ", e[:300]) for e in errs[:15]]
sys.exit(1 if errs else 0)
