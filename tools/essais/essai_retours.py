"""Essai du choix du terrain sur la carte (parcelles ou tracé), des couches sans terrain, des limites courtes, de la position
d'un parc en pente, du panneau de réglages et des champs, services de l'IGN simulés. Usage : essai_retours.py page.html captures"""
import array, base64, json, math, pathlib, sys
from urllib.parse import parse_qs, urlparse
from playwright.sync_api import sync_playwright
html = pathlib.Path(sys.argv[1]).read_bytes()
out = pathlib.Path(sys.argv[2]); out.mkdir(exist_ok=True)
LON, LAT, R = 7.2, 43.8, 6378137
M = lambda lat: R * math.log(math.tan(math.pi / 4 + math.radians(lat) / 2))
K = math.cos(math.radians(LAT))
errs = []
TUILE = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk0LD8DwACWgFTwJbZ2gAAAABJRU5ErkJggg==")
d = lambda x, y: [LON + x / (R * K) * 180 / math.pi, LAT + y / R * 180 / math.pi]
carre = lambda x0, y0, x1, y1: [[d(x0, y0), d(x1, y0), d(x1, y1), d(x0, y1), d(x0, y0)]]
# Deux parcelles au nord d'une route plate, l'une avec un petit pan coupé ; la commune déborde de l'écran.
PARCELLES = [("AA", 12, [[d(-40, 0), d(0, 0), d(0, 40), d(-36, 40), d(-40, 36), d(-40, 0)]]), ("AA", 13, carre(0, 0, 40, 40)), ("AA", 14, carre(40, 0, 90, 40))]


def altitude(lat):
    y = (M(lat) - M(LAT)) * K
    return 200 - 0.3 * max(0, y)


def ign(route):
    u = urlparse(route.request.url); q = {k.upper(): v[0] for k, v in parse_qs(u.query).items()}
    cors = {"access-control-allow-origin": "*"}
    if u.path.endswith("/wms-r/wms"):
        lat0, lon0, lat1, lon1 = map(float, q["BBOX"].split(",")); nx, ny = int(q["WIDTH"]), int(q["HEIGHT"])
        a = array.array("f")
        for j in range(ny): a.extend([altitude(lat1 - (j + 0.5) * (lat1 - lat0) / ny)] * nx)
        return route.fulfill(status=200, headers={**cors, "content-type": "image/x-bil;bits=32"}, body=a.tobytes())
    if u.path.endswith("/wfs/ows"):
        t = q["TYPENAMES"]; F = lambda p, g, k="Polygon": {"type": "Feature", "properties": p, "geometry": {"type": k, "coordinates": g}}
        f = []
        if t.endswith("parcelle"): f = [F({"idu": f"06000000{s}{n:04d}", "section": s, "numero": f"{n:04d}", "contenance": 1600, "nom_com": "Essai-sur-Var"}, g) for s, n, g in PARCELLES]
        if t.endswith("commune"): f = [F({"code_insee": "06000", "nom_com": "Essai-sur-Var", "nom_officiel": "Essai-sur-Var"}, carre(-9000, -9000, 9000, 9000))]
        if t.endswith("troncon_de_route"): f = [F({"largeur_de_chaussee": 5, "acces_vehicule_leger": "Libre", "position_par_rapport_au_sol": "0"}, [d(-140, -4), d(140, -4)], "LineString")]
        return route.fulfill(status=200, headers=cors, content_type="application/json", body=json.dumps({"type": "FeatureCollection", "features": f, "numberMatched": len(f)}))
    route.fulfill(status=200, headers={**cors, "content-type": "image/png"}, body=TUILE)  # photo aérienne : un aplat


ECRITS = "() => { const l = [], f = ctx.fillText; ctx.fillText = function (t, ...r) { l.push(t); return f.call(this, t, ...r); }; redraw(); return new Promise((ok) => setTimeout(() => { ctx.fillText = f; ok(l); }, 200)); }"
with sync_playwright() as p:
    b = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=["--no-sandbox"])
    for name, vp in [("pc", {"width": 1440, "height": 900}), ("ipad", {"width": 1180, "height": 820}), ("iphone", {"width": 390, "height": 844})]:
        ua = {"ipad": "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15", "iphone": "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1"}.get(name)
        ctx = b.new_context(viewport=vp, has_touch=name != "pc", is_mobile=name != "pc", user_agent=ua)
        if name != "pc": ctx.add_init_script("Object.defineProperty(navigator, 'maxTouchPoints', { get: () => 5 })")
        ctx.route("http://parkimo.localhost/", lambda r: r.fulfill(status=200, content_type="text/html; charset=utf-8", body=html))
        ctx.route("https://data.geopf.fr/**", ign)
        pg = ctx.new_page(); pg.on("pageerror", lambda e: errs.append(f"[{name}] {e}"))
        toucher = (lambda x, y: pg.mouse.click(x, y)) if name == "pc" else (lambda x, y: pg.touchscreen.tap(x, y))
        cdp = ctx.new_cdp_session(pg)
        def glisser(a, z, n=8):
            if name == "pc":
                pg.mouse.move(*a); pg.mouse.down(); [pg.mouse.move(a[0] + (z[0] - a[0]) * i / n, a[1] + (z[1] - a[1]) * i / n) for i in range(1, n + 1)]; pg.wait_for_timeout(150); pg.mouse.up()
            else:
                P = lambda i: [{"x": a[0] + (z[0] - a[0]) * i / n, "y": a[1] + (z[1] - a[1]) * i / n}]
                cdp.send("Input.dispatchTouchEvent", {"type": "touchStart", "touchPoints": P(0)})
                for i in range(1, n + 1): cdp.send("Input.dispatchTouchEvent", {"type": "touchMove", "touchPoints": P(i)}); pg.wait_for_timeout(20)
                pg.wait_for_timeout(150); cdp.send("Input.dispatchTouchEvent", {"type": "touchEnd", "touchPoints": []})
            pg.wait_for_timeout(500)
        def choisir(points):  # sur la carte : points en mètres autour de l'origine
            for x, y in points: toucher(*pg.evaluate("([lon, lat]) => mToS(...toMerc(lon, lat))", d(x, y))); pg.wait_for_timeout(120)
        texte = lambda q: pg.evaluate("(q) => document.querySelector(q).textContent", q)
        carte = lambda: (pg.evaluate(f"() => {{ [mapv.x, mapv.y] = toMerc({LON}, {LAT}); mapv.z = 18; updateMapUI(); redraw(); }}"), pg.wait_for_function("CADASTRE.lus.size && !CADASTRE.attente && !COMMUNES.attente", timeout=30000), pg.wait_for_timeout(400))
        fini = lambda: (pg.click("#m-ok"), pg.wait_for_function("mode === 'edit' && layout && !layout.error", timeout=60000), pg.wait_for_timeout(700))
        pg.goto("http://parkimo.localhost/"); pg.wait_for_function("typeof layout !== 'undefined' && !document.querySelector('#boot')", timeout=30000)

        # Carte : l'invitation est mise en avant ; deux parcelles touchées deviennent le terrain.
        pg.click("#b-zone"); pg.wait_for_timeout(200); assert "adresse" in texte("#mapinfo") and pg.evaluate("document.querySelector('#mapinfo').classList.contains('invite')")
        carte(); assert texte("#mapinfo") == "Touchez les parcelles de votre terrain" and pg.is_disabled("#m-ok")
        e = pg.evaluate(ECRITS); assert "Essai-sur-Var" in e and {"12", "13", "14"} <= set(e), e
        pg.screenshot(path=str(out / f"{name}-retours-carte.png"))
        choisir([(-20, 20), (20, 20), (60, 20), (60, 20)]); assert texte("#mapinfo").startswith("2 parcelles, 3") and not pg.is_disabled("#m-ok"), texte("#mapinfo")
        assert pg.evaluate("document.querySelector('#maptools').getBoundingClientRect().right <= innerWidth && document.querySelector('#maptools').scrollWidth <= document.querySelector('#maptools').clientWidth")
        pg.screenshot(path=str(out / f"{name}-retours-parcelles.png")); fini()
        s = pg.evaluate("({ n: site.parcel.length, cad: site.cadastre, aire: Math.round(Math.abs(polyArea(site.parcel))) })"); print(name, s); assert s["cad"] == ["06000000AA0012", "06000000AA0013"] and abs(s["aire"] - 3192) < 12, s
        assert "Essai-sur-Var" in pg.evaluate(ECRITS) and not pg.query_selector("#c-vegetation")

        # Chaque côté se règle, même le pan coupé : trois boutons, et l'arc.
        for i in range(s["n"]):
            q = pg.evaluate("(i) => { setHoverEdge(null); setSel(null); fermerPartie(); fit(false); const e = edgeInfo(i); return [...toS(e.at(0.5)), e.L * view.s]; }", i)
            if q[2] < 20 or not pg.evaluate("([x, y]) => document.elementFromPoint(x, y) === canvas", q[:2]): continue
            pg.evaluate("(i) => { site.setbacks[i] = 8; site.entries = [{ edge: (i + 2) % site.parcel.length, t: 0.5 }]; solve(false); }", i); toucher(*q[:2]); pg.wait_for_timeout(150)
            assert pg.evaluate("[hoverEdge && hoverEdge.i, edgeBtns(hoverEdge).length]") == [i, 3], (i, q)
            c = pg.evaluate("(() => { const b = edgeBtns(hoverEdge)[2]; return [b.x, b.y]; })()"); toucher(*c); pg.wait_for_timeout(200); assert pg.evaluate("(i) => site.arcs[i]", i) != 0, (i, q, c)
            pg.evaluate("undo()"); pg.wait_for_timeout(100)

        # Structure : le panneau s'ouvre en haut à droite, où que l'on touche ; les niveaux s'ajoutent un à un.
        pg.evaluate("() => { site.setbacks.fill(3); site.entries = [{ edge: nearEdge([0, -40]).i, t: 0.5 }]; choisirType('silo'); syncParamsUI(); solve(false); commit(); fit(false); }"); pg.wait_for_timeout(400)
        if name != "iphone":
            lieux = set()
            for k in (0.25, 0.75):
                c = pg.evaluate("(k) => { fermerPartie(); setSel(null); const D = ouv().dalle; return toS([0, 1].map((i) => D[0][i] + (D[2][i] - D[0][i]) * k)); }", k); toucher(*c); pg.wait_for_timeout(500)
                r = pg.evaluate("(() => { const r = document.querySelector('#reglages').getBoundingClientRect(); return [r.top, innerWidth - r.right]; })()"); lieux.add(tuple(r))
            assert len(lieux) == 1 and lieux.pop()[0] == 16
        pg.evaluate("ouvrirPartie('niveaux')"); pg.wait_for_timeout(200); assert pg.is_disabled("[data-pas='-1']")
        for n in (2, 3): pg.click("[data-pas='1']"); pg.wait_for_timeout(700); assert pg.evaluate("[params.silo_niveaux, ouv().niveaux]") == [n, n]
        if name != "iphone": assert pg.evaluate("document.querySelector('#reglages').getBoundingClientRect().right <= document.querySelector('#niv').getBoundingClientRect().left")
        pg.click("[data-pas='-1']"); pg.wait_for_timeout(500); assert pg.evaluate("params.silo_niveaux") == 2; pg.screenshot(path=str(out / f"{name}-retours-niveaux.png"))

        # Champs : grand clavier sur iPad ; ailleurs, chiffres seulement. La virgule est comprise partout.
        assert pg.evaluate("[...document.querySelectorAll('#rg-corps input[inputmode]')].length > 0") == (name != "ipad")
        assert pg.evaluate("(() => { const i = document.querySelector('#p-silo_etage'); params.silo_etage = 3.1; syncParamsUI(); return [i.type, parseFloat(i.value.replace(',', '.'))]; })()") == ["number" if name == "ipad" else "text", 3.1]
        pg.fill("#p-silo_etage", "2.9" if name == "ipad" else "2,9"); pg.wait_for_timeout(300); assert pg.evaluate("params.silo_etage") == 2.9

        # Pente : le trait à deux poignées ; l'entrée le déplace, un bout tiré garde l'autre, et il revient au choix automatique.
        pg.evaluate("() => { fermerPartie(); choisirType('pente'); syncParamsUI(); solve(false); commit(); }"); pg.wait_for_function("basemap.abords && pte()", timeout=30000); pg.wait_for_timeout(400); pg.evaluate("fit(false)"); pg.wait_for_timeout(200)
        F = lambda: pg.evaluate("({ f: pte().file, e: [...pte().file, pte().porte].map(toS), l: pte().longueur, n: layout.metrics.stalls, main: !!site.file })")
        a = F(); u = [(a["e"][1][i] - a["e"][0][i]) for i in (0, 1)]
        glisser(a["e"][1], [a["e"][1][i] - 0.4 * u[i] for i in (0, 1)]); c = F(); print("  ", a["l"], "→", c["l"]); assert c["main"] and c["l"] < a["l"] - 5 and c["n"] < a["n"] and math.dist(c["f"][0], a["f"][0]) < 1.5, (a, c)
        glisser(c["e"][2], [c["e"][2][i] + 0.2 * u[i] for i in (0, 1)]); g = F(); assert abs(g["l"] - c["l"]) < 0.1 and math.dist(g["f"][0], c["f"][0]) > 4, (c, g)
        parti = "pte().parti"; avant = pg.evaluate(parti); pg.evaluate("restore(snapshot())"); assert max(math.dist(x, y) for x, y in zip(F()["f"], g["f"])) < 0.01 and pg.evaluate(parti) == avant  # rouvert, il est au même endroit
        # Tiré loin dans le terrain ou au-delà des limites, il attend au dernier endroit où il tient, sans changer de type.
        for dx, dy in ((0.9, 0), (0.2, 0.5), (-0.5, 0.6)):
            q = F()["e"][1]; loin = [min(vp["width"] - 5, max(5, q[0] + dx * vp["width"])), min(vp["height"] - 5, max(5, q[1] + dy * vp["height"]))]; glisser(q, loin)
            h = F(); pg.evaluate("restore(snapshot())"); assert pg.evaluate(parti) == avant and max(math.dist(x, y) for x, y in zip(F()["f"], h["f"])) < 0.01, (dx, dy, h)
        pg.screenshot(path=str(out / f"{name}-retours-pente.png")); toucher(*F()["e"][2]); pg.wait_for_timeout(200); pg.click("#sel-auto"); pg.wait_for_timeout(500); z = F(); assert not z["main"] and z["l"] == a["l"], (a, z)

        # Terrain tracé point par point, puis fond sans terrain : ses couches restent réglables.
        pg.evaluate("enterMap()"); carte(); assert texte("#mapinfo").startswith("Touchez une parcelle") and texte("#m-ok") == "Mettre à jour le fond"
        pg.click("#m-choix [data-c=trait]"); choisir([(-30, 8), (30, 8), (30, 34), (0, 38), (-30, 34)]); pg.wait_for_timeout(200); choisir([(0, 38)]); assert texte("#mapinfo").startswith("4 sommets"), texte("#mapinfo")
        pg.screenshot(path=str(out / f"{name}-retours-trace.png")); fini(); assert pg.evaluate("[site.parcel.length, site.cadastre.length]") == [4, 0]
        pg.evaluate("() => { site.parcel = []; site.setbacks = []; site.entries = []; site.arcs = []; choisirType('surface'); syncParamsUI(); syncExample(); solve(false); updateLayersUI(); fit(false); }"); pg.wait_for_timeout(300)
        assert pg.evaluate("[...document.querySelectorAll('#liste .partie')].map((r) => r.dataset.id).join()") == "terrain,fond" and texte("#b-zone") == "Choisir le terrain"
        pg.click("#liste [data-id=fond] .nom"); pg.wait_for_timeout(300); assert pg.is_visible("#c-parcelles") and pg.is_visible("#c-communes"); pg.screenshot(path=str(out / f"{name}-retours-couches.png"))
        ctx.close()
    b.close()
print("erreurs :", len(errs)); [print(" ", e[:300]) for e in errs[:15]]
sys.exit(1 if errs else 0)
