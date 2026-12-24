"""Essai du type Pente dans Chrome, services de l'IGN simulés : versant sous une route de crête, bande
cadastrée entre elle et la parcelle. Usage : essai_pente.py page.html dossier_des_captures"""
import array, json, math, pathlib, re, sys
from urllib.parse import parse_qs, urlparse
from playwright.sync_api import sync_playwright
html = pathlib.Path(sys.argv[1]).read_bytes()
out = pathlib.Path(sys.argv[2]); out.mkdir(exist_ok=True)
LON, LAT, R = 7.2, 43.8, 6378137
M = lambda lat: R * math.log(math.tan(math.pi / 4 + math.radians(lat) / 2))
K = math.cos(math.radians(LAT))
panne, errs = False, []


def altitude(lat):
    """Route à 200 m sur une plate-forme de 7 m ; au sud, le terrain descend à 45 %, au nord il monte."""
    y = (M(lat) - M(LAT)) * K
    return 200 + 0.45 * (min(0, y + 3.5) + max(0, y - 3.5))


def ign(route):
    u = urlparse(route.request.url); q = {k.upper(): v[0] for k, v in parse_qs(u.query).items()}
    cors = {"access-control-allow-origin": "*"}
    if u.path.endswith("/wms-r/wms") and "BBOX" in q and "bil" in q.get("FORMAT", ""):
        if panne: return route.fulfill(status=503, headers=cors, body="indisponible")
        lat0, lon0, lat1, lon1 = map(float, q["BBOX"].split(",")); nx, ny = int(q["WIDTH"]), int(q["HEIGHT"])
        a = array.array("f")
        for j in range(ny): a.extend([altitude(lat1 - (j + 0.5) * (lat1 - lat0) / ny)] * nx)
        return route.fulfill(status=200, headers={**cors, "content-type": "image/x-bil;bits=32"}, body=a.tobytes())
    if u.path.endswith("/wfs/ows"):
        d = lambda x, y: [LON + x / (R * K) * 180 / math.pi, LAT + y / R * 180 / math.pi]
        parcelle = lambda n, pts: {"type": "Feature", "properties": {"idu": f"06000000AA{n:04}", "section": "AA", "numero": f"{n:04}", "contenance": 1}, "geometry": {"type": "Polygon", "coordinates": [[d(*p) for p in pts + pts[:1]]]}}
        f = []
        if q["TYPENAMES"].endswith("parcelle"):
            f = [parcelle(1, [(-34, -30), (34, -30), (32, -4.5), (-32, -4.5)]), parcelle(2, [(-32, -4.5), (32, -4.5), (32, -1), (-32, -1)]), parcelle(3, [(34, -30), (90, -30), (90, -4.5), (32, -4.5)]), parcelle(4, [(-90, -30), (-34, -30), (-32, -4.5), (-90, -4.5)])]
        if q["TYPENAMES"].endswith("troncon_de_route"):
            f = [{"type": "Feature", "properties": {"largeur_de_chaussee": 4, "position_par_rapport_au_sol": "0", "acces_vehicule_leger": "Libre"}, "geometry": {"type": "LineString", "coordinates": [d(-120, 0), d(0, 0), d(120, 0)]}}]
        return route.fulfill(status=200, headers=cors, content_type="application/json", body=json.dumps({"type": "FeatureCollection", "features": f, "numberMatched": len(f)}))
    route.abort()  # photo aérienne : sans objet ici


IMPORT = f"async () => {{ [mapv.x, mapv.y] = toMerc({LON}, {LAT}); enterMap(); defaultRect(260, 200, ...toMerc({LON}, {LAT})); await importArea(); studyParcel(basemap.layers.parcelles.findIndex((f) => +f.p.numero === 1), false); fit(); }}"
ETAT = """() => layout.pente ? { parti: layout.pente.parti, places: layout.stalls.length, partis: layout.pente.partis.map((p) => [p.parti, p.places, p.manques.join(), p.conseille]), hauteur: layout.pente.hauteur,
  route: layout.pente.route, emprises: layout.pente.emprises.map((e) => e[0]), ecarts: layout.constats.filter((c) => c.statut === 'ecart').map((c) => c.code), voitures: document.querySelectorAll('#coupe-vue .k-voiture').length / 3,
  boutons: [...document.querySelectorAll('#partis button')].map((b) => b.textContent), choisi: document.querySelector('#partis [aria-checked=true] b').textContent, large: document.documentElement.scrollWidth } : { messages: layout.warnings }"""
with sync_playwright() as p:
    b = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=["--no-sandbox"])
    for name, vp in [("pc", {"width": 1440, "height": 900}), ("iphone", {"width": 375, "height": 812})]:
        ctx = b.new_context(viewport=vp, device_scale_factor=2 if name == "iphone" else 1, has_touch=name == "iphone", accept_downloads=True)
        ctx.route("http://parkimo.localhost/", lambda r: r.fulfill(status=200, content_type="text/html; charset=utf-8", body=html))
        ctx.route("https://data.geopf.fr/**", ign)

        def ouvrir():
            pg = ctx.new_page()
            pg.on("pageerror", lambda e: errs.append(f"[{name}] {e}"))
            pg.goto("http://parkimo.localhost/"); pg.wait_for_function("typeof layout !== 'undefined' && !document.querySelector('#boot')", timeout=30000)
            return pg

        r = {"vue": name}; pg = ouvrir(); pg.evaluate(IMPORT); pg.wait_for_timeout(800)
        pg.click('#t-seg [data-t="pente"]'); pg.wait_for_function("layout.pente && basemap.abords && layout.pente.route[0] === 4", timeout=20000)
        pg.click("#b-coupe"); pg.wait_for_timeout(400); r["sans_programme"] = e = pg.evaluate(ETAT)
        assert len(e["partis"]) == 4 and e["places"] == max(x[1] for x in e["partis"]) >= 60 and not e["ecarts"]
        # La bande cadastrée ne barre pas l'accès, et le constat la nomme.
        assert e["emprises"] == ["AA 2"] and e["large"] <= vp["width"]
        # Un programme et une hauteur : le parti le plus sobre qui les tient.
        pg.click('#liste [data-id="programme"] .nom'); pg.fill("#p-pente_places", "40"); pg.click('#liste [data-id="plateaux"] .nom'); pg.fill("#p-pente_hauteur", "5,5"); pg.wait_for_timeout(1200)
        r["quarante_places"] = e = pg.evaluate(ETAT); pg.evaluate("fit()"); pg.wait_for_timeout(300); pg.screenshot(path=str(out / f"{name}-pente.png"))
        assert e["parti"] == "balcon" and e["places"] >= 40 and e["hauteur"] <= 5.5 and not e["ecarts"] and e["voitures"] == 3
        assert "conseillé" in e["boutons"][1] and "trop haut" in e["boutons"][0]
        # Un autre parti, puis retour au conseillé ; niveau bas ; coupe repliée.
        pg.click('#partis button[data-p="deux"]'); pg.wait_for_timeout(500); e = pg.evaluate(ETAT); assert e["choisi"] == "Deux plateaux" and "plu.hauteur" in e["ecarts"] and e["voitures"] == 4
        pg.click('#partis button[data-p="auto"]'); pg.wait_for_timeout(500); assert pg.evaluate("params.pente_parti") == "auto"
        pg.click('#niv button:has-text("Bas")'); pg.wait_for_timeout(300); pg.screenshot(path=str(out / f"{name}-pente-bas.png"))
        pg.evaluate("fermerPartie()"); pg.click("#b-plan"); assert pg.evaluate("document.querySelector('#coupe').hidden"); pg.click("#b-coupe"); pg.wait_for_timeout(300); assert pg.evaluate("document.querySelectorAll('#coupe-vue path').length") > 10; pg.click("#b-plan")
        # Au rechargement, la même étude.
        avant = pg.evaluate(ETAT); avant["voitures"] = 0; pg.wait_for_timeout(600); pg.close(); pg = ouvrir(); pg.wait_for_function("layout.pente && layout.pente.route[0] === 4", timeout=15000); assert pg.evaluate(ETAT) == avant
        if name == "pc":
            x = pg.evaluate("buildXls()"); r["tableur"] = re.findall(r'ss:StyleID="S"><Data ss:Type="String">([^<]+)', x); assert "Partis étudiés" in r["tableur"] and "Portiques" in r["tableur"] and "Barème" not in x
            with pg.expect_download(timeout=30000) as d: pg.evaluate("exportDxf()")
            dxf = pathlib.Path(d.value.path()).read_text(); assert dxf.count("Coupe au portique") == pg.evaluate("layout.pente.coupes.length") and "\nPRJ_PLACES_BAS\n" in dxf
            # Les deux autres types restent à leur place.
            for t, attendu in (("silo", "layout.ouvrage"), ("surface", "!layout.ouvrage && !layout.pente")):
                pg.evaluate("(t) => { choisirType(t); syncParamsUI(); solve(false); }", t); assert pg.evaluate(f"!!({attendu}) && document.querySelector('#coupe').hidden && layout.stalls.length > 0")
            panne = True; pg.evaluate("choisirType('pente')"); pg.evaluate(IMPORT); pg.wait_for_timeout(800); r["sans_relief"] = e = pg.evaluate(ETAT); panne = False
            assert "Relief inconnu" in e["messages"][0]
        print(json.dumps(r, ensure_ascii=False, indent=1)); ctx.close()
    b.close()
print("erreurs :", len(errs)); [print(" ", e[:300]) for e in errs[:15]]
sys.exit(1 if errs else 0)
