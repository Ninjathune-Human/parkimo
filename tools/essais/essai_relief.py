"""Essai du relief dans Chrome, services de l'IGN simulés : versant connu, courbes, places trop en pente,
rechargement, service en panne, relief trop lâche. Usage : essai_relief.py page.html dossier_des_captures"""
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
ETAT = """({ source: basemap.relief && basemap.relief.source, equidistance: basemap.contours && basemap.contours.equidistance, places: layout.stalls.length,
  jugees: layout.pentes ? layout.pentes.places.length : null, trop: layout.pentes ? layout.pentes.hors.length : null, moyenne: layout.pentes ? layout.pentes.moyenne : null,
  constats: layout.constats.filter((c) => c.code.includes('pente')).map((c) => [c.code, c.statut, c.mesure]), bilan: document.querySelector('#s-pente').textContent, message: document.querySelector('#toast').textContent })"""
with sync_playwright() as p:
    b = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=["--no-sandbox"])
    for name, vp in [("pc", {"width": 1440, "height": 900}), ("iphone", {"width": 390, "height": 844})]:
        ctx = b.new_context(viewport=vp, device_scale_factor=2 if name == "iphone" else 1, has_touch=name == "iphone")
        ctx.route("http://parkimo.localhost/", lambda r: r.fulfill(status=200, content_type="text/html; charset=utf-8", body=html))
        ctx.route("https://data.geopf.fr/**", ign)

        def ouvrir():
            pg = ctx.new_page()
            pg.on("pageerror", lambda e: errs.append(f"[{name}] {e}"))
            pg.goto("http://parkimo.localhost/"); pg.wait_for_function("typeof layout !== 'undefined' && !document.querySelector('#boot')", timeout=30000)
            return pg

        r = {"vue": name}; pg = ouvrir(); pg.evaluate(IMPORT); pg.wait_for_timeout(3000)
        r["versant"] = e = pg.evaluate(ETAT); pg.screenshot(path=str(out / f"{name}-relief.png"))
        # Au nord, 9 % : les places de ce côté dépassent la norme, celles du sud non.
        assert e["source"] == "LiDAR HD" and e["jugees"] == e["places"] > 100 and 0 < e["trop"] < e["places"]
        assert dict((c, s) for c, s, _ in e["constats"])["nf.pente.place"] == "ecart"
        nord = pg.evaluate("layout.pentes.hors.every((i) => layout.stalls[i].q.some((p) => p[1] > -1))"); assert nord
        pg.close(); pg = ouvrir(); pg.wait_for_timeout(1500)
        r["apres_rechargement"] = e2 = pg.evaluate(ETAT); assert e2["trop"] == e["trop"] and e2["equidistance"] == e["equidistance"]
        if name == "pc":
            panne = True; r["message"] = pg.evaluate(IMPORT); pg.wait_for_timeout(500); r["panne"] = e = pg.evaluate(ETAT); panne = False
            assert e["source"] is None and e["trop"] is None and "relief" in r["message"] and e["places"] > 100
            pg.close(); pg = ouvrir(); pg.wait_for_function("basemap && basemap.contours", timeout=10000); r["relu_au_demarrage"] = pg.evaluate(ETAT)
            lidar = False; pg.evaluate(IMPORT); pg.wait_for_timeout(500); r["rge_alti"] = e = pg.evaluate(ETAT); lidar = True
            assert e["source"] == "RGE ALTI" and e["jugees"] == 0 and e["moyenne"] > 0 and not e["constats"]
        print(json.dumps(r, ensure_ascii=False, indent=1)); ctx.close()
    b.close()
print("erreurs :", len(errs)); [print(" ", e[:300]) for e in errs[:15]]
sys.exit(1 if errs else 0)
