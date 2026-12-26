"""Essai d'un silo sur un versant raide, où l'on arrive par un étage, services de l'IGN simulés : passerelle, niveaux,
choix de l'entrée, plan, 3D, exports, téléphone. Usage : essai_arrivee.py page.html captures [dossier de three]"""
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
    """Une route plate au sud de la parcelle, puis un versant qui descend à 40 % vers le nord."""
    y = (M(lat) - M(LAT)) * K
    return 200 - 0.4 * max(0, y + 44)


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
ETAT = "(() => { const o = layout.ouvrage, a = o.arrivee; return { places: layout.metrics.stalls, vu: +document.querySelector('#s-total').textContent.replace(/\\D/g, ''), niveau: a && a.niveau, cote: plateforme().cote, niv: nivActif(), noms: nivListe().map((x) => x.nom), entree: site.entries[0], avis: layout.warnings, choix: document.querySelector('#en-sel').selectedOptions[0].textContent }; })()"
tmp = pathlib.Path(sys.argv[3]) if len(sys.argv) > 3 else None
with sync_playwright() as p:
    b = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=["--no-sandbox", "--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    for name, vp in [("pc", {"width": 1440, "height": 900}), ("ipad", {"width": 1366, "height": 1024}), ("iphone", {"width": 390, "height": 844})]:
        ctx = b.new_context(viewport=vp, has_touch=name != "pc")
        ctx.route("http://parkimo.localhost/", lambda r: r.fulfill(status=200, content_type="text/html; charset=utf-8", body=html))
        ctx.route("https://data.geopf.fr/**", ign)
        if tmp: ctx.route("https://cdn.jsdelivr.net/npm/three@0.187.0/**", lambda r: r.fulfill(path=str(tmp / r.request.url.split("three@0.187.0/")[1]), content_type="text/javascript", headers={"access-control-allow-origin": "*"}))
        pg = ctx.new_page(); pg.on("pageerror", lambda e: errs.append(f"[{name}] {e}"))
        pg.goto("http://parkimo.localhost/"); pg.wait_for_function("typeof layout !== 'undefined' && !document.querySelector('#boot')", timeout=30000)
        pg.evaluate(IMPORT); pg.wait_for_function("basemap && basemap.relief && layout.plateforme", timeout=30000)
        # Un recadrage animé juste après un long calcul ne fait pas partir l'échelle à l'infini.
        pg.evaluate("() => { site.entries = [{ edge: nearEdge([0, -45]).i, t: 0.5 }]; choisirType('silo'); params.silo_niveaux = 4; syncParamsUI(); solve(false); commit(); fit(true); }")
        pg.wait_for_timeout(700); s = pg.evaluate(ETAT); print(name, json.dumps(s, ensure_ascii=False))
        assert s["niveau"] >= 1 and s["choix"] == f"Auto, R+{s['niveau']}" and s["vu"] == s["places"] and 0.5 < pg.evaluate("view.s") < 40, s
        # Le plan s'ouvre au niveau de la passerelle, sans aucune place dans le passage.
        assert pg.evaluate("auNiveauEntree() && !nivStalls().some((st) => pointInPoly(ouv().arrivee.seuil.reduce((c, q) => [c[0] + q[0] / 4, c[1] + q[1] / 4], [0, 0]), st.q))")
        # Le même calcul, une fois l'entrée ramenée par le moteur, redonne le même parc.
        pg.evaluate("solve(false)"); assert pg.evaluate("[layout.metrics.stalls, plateforme().cote]") == [s["places"], s["cote"]]
        pg.evaluate("ouvrirPartie('niveaux')"); pg.wait_for_timeout(400); pg.screenshot(path=str(out / f"{name}-arrivee-niveaux.png"))
        for k in ("1", "2"):
            pg.select_option("#en-sel", k); pg.wait_for_timeout(300); t = pg.evaluate(ETAT); assert t["niveau"] == int(k) and t["choix"] == f"R+{k}", t
        pg.select_option("#en-sel", "0"); pg.wait_for_timeout(300); t = pg.evaluate(ETAT); assert t["niveau"] is None and t["niv"] == "rdc" and t["places"] >= s["places"], t
        pg.select_option("#en-sel", ""); pg.wait_for_timeout(300); assert pg.evaluate(ETAT)["niveau"] == s["niveau"]
        pg.evaluate("ouvrirPartie('plateforme')"); pg.wait_for_timeout(300); pg.screenshot(path=str(out / f"{name}-arrivee-plateforme.png"))
        lignes = pg.evaluate("[...document.querySelectorAll('#rg-corps .ici .row')].filter((r) => r.offsetWidth).map((r) => r.innerText.replace(/\\s+/g, ' '))"); print("  ", lignes)
        assert any(x.startswith("Passerelle") for x in lignes) and any(x.startswith("Vide sous le rez") for x in lignes) and not any(x.startswith("Remblai") for x in lignes)
        # Le contrôle d'accès, au rez seulement, n'est pas proposé ; il revient avec l'entrée par le rez.
        assert not pg.evaluate("parties().some((x) => x.id === 'controle')")
        xls = pg.evaluate("buildXls()"); xls = xls if isinstance(xls, str) else json.dumps(xls, ensure_ascii=False)
        dxf = pg.evaluate("JSON.stringify(Engine.call('export_dxf_json', { site: engineInput(false), georef: null, crs: 'LOCAL', off: [], cadastre: {}, date: '', dress: { vehicules: [], arbres: [] } }))")
        assert "Passerelle" in dxf and "Passerelle" in xls and "NaN" not in xls and "undefined" not in xls
        if tmp:
            pg.evaluate("fermerPartie()"); pg.click("#b-3d"); pg.wait_for_function("vue3 && vue3.S && vue3.parc.children.length", timeout=60000); pg.wait_for_timeout(1500); pg.screenshot(path=str(out / f"{name}-arrivee-3d.png"))
            # La passerelle est posée entre la voie et l'étage ; autour de la dalle, le sol est celui du terrain.
            assert pg.evaluate("(() => { const a = ouv().arrivee, q = a.axe[0], d = ouv().dalle; return vue3.S.naturel && Math.abs(vue3.au((d[0][0] + d[2][0]) / 2, (d[0][1] + d[2][1]) / 2) - a.cote) < 0.01 && Math.abs(vue3.au(q[0], q[1] - 6) - vue3.sol(q[0], q[1] - 6)) < 0.01; })()")
        ctx.close()
    b.close()
print("erreurs :", len(errs)); [print(" ", e[:300]) for e in errs[:15]]
sys.exit(1 if errs else 0)
