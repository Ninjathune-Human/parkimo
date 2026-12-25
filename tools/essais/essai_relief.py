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
        # Le terrain est plus raide, la plate-forme s'en tient à 2 % : aucune place trop en pente.
        assert e["source"] == "LiDAR HD" and e["jugees"] == e["places"] > 100 and e["trop"] == 0
        assert {s for _, s, _ in e["constats"]} == {"conforme"}
        # À 8 %, toutes le sont ; à 0, plus aucune ; vide, retour à la pente du terrain, 2 % au plus.
        pg.evaluate("ouvrirPartie('plateforme')"); pg.fill("#p-pf_pente", "8"); pg.wait_for_function("layout.plateforme.pente === 0.08"); e8 = pg.evaluate(ETAT); assert e8["trop"] == e8["places"] and dict((c, s) for c, s, _ in e8["constats"])["nf.pente.place"] == "ecart"
        pg.screenshot(path=str(out / f"{name}-pente-8.png")); assert pg.evaluate("document.querySelector('#trop-field').offsetHeight > 0")
        pg.fill("#p-pf_pente", "0"); pg.wait_for_function("layout.plateforme.pente === 0"); assert pg.evaluate("params.pf_pente === 0 && !document.querySelector('#s-altitudes').offsetHeight && document.querySelector('#liste [data-id=plateforme] .nom span').textContent.includes('plate')")
        pg.fill("#p-pf_pente", ""); pg.wait_for_function("params.pf_pente === null && layout.plateforme.pente === 0.02"); assert "2" in pg.get_attribute("#p-pf_pente", "placeholder"); pg.select_option("#sens-sel", "travers"); pg.wait_for_timeout(300)
        axe = pg.evaluate("(() => { const a = layout.angle * Math.PI / 180, m = layout.plateforme.montee; return Math.abs(m[0] * Math.cos(a) + m[1] * Math.sin(a)); })()"); assert axe < 1e-6
        xls = pg.evaluate("buildXls()"); xls = xls if isinstance(xls, str) else json.dumps(xls); assert all(m in xls for m in ["Plate-forme", "en travers des rangées", "Terre retenue en amont"]) and "undefined" not in xls and "NaN" not in xls
        pg.select_option("#sens-sel", "terrain"); pg.wait_for_timeout(300)
        # Deux niveaux : un mur, une rampe à 18 % au plus, une cote par niveau, moins de terre à déplacer.
        un = pg.evaluate("[layout.plateforme.deblai, layout.stalls.length]"); assert not pg.evaluate("plateforme().liaisons || document.querySelector('#p-pf_cote2').offsetHeight")
        pg.click('#pn-seg [data-n="2"]'); pg.wait_for_function("layout.plateforme.niveaux", timeout=20000); pg.wait_for_timeout(300)
        d = pg.evaluate("({ terre: layout.plateforme.deblai, places: layout.stalls.length, par: layout.plateforme.niveaux.map((n) => n.places), cotes: layout.plateforme.niveaux.map((n) => n.cote), l: layout.plateforme.liaisons.map((l) => [l.hauteur, l.rampe.pente]), libelles: ['pf_cote', 'pf_cote2'].map((k) => [document.querySelector(`label[for=p-${k}]`).textContent, document.querySelector('#p-' + k).value]), troisieme: document.querySelector('#p-pf_cote3').offsetHeight, liste: [...document.querySelectorAll('#liste [data-id]')].map((x) => x.textContent) })")
        r["deux_niveaux"] = d; assert d["terre"] < un[0] and un[1] * 0.6 < d["places"] < un[1] and sum(d["par"]) == d["places"] and min(d["par"]) > 0 and d["l"][0][1] <= 0.18 and not d["troisieme"]
        assert [x[0] for x in d["libelles"]] == ["Niveau haut", "Niveau bas"] and [float(x[1].replace(",", ".")) for x in d["libelles"]] == d["cotes"] and any(x.startswith("Rampes1") and x.endswith("%") for x in d["liste"]) and any("2 niveaux" in x for x in d["liste"])
        pg.screenshot(path=str(out / f"{name}-deux-niveaux.png"))
        # Une cote saisie les impose toutes ; vidée, elle s'équilibre à nouveau. Trop bas : la rampe est trop raide.
        bas = d["cotes"][1]; pg.fill("#p-pf_cote2", str(round(bas - 4, 2)).replace(".", ",")); pg.wait_for_function(f"Math.abs(layout.plateforme.niveaux[1].cote - {bas - 4}) < 0.006"); pg.wait_for_timeout(200)
        assert pg.evaluate(f"params.pf_calage === 'imposee' && params.pf_cote === {d['cotes'][0]} && layout.constats.some((c) => c.code === 'nf.rampe.pente' && c.statut === 'ecart')")
        pg.fill("#p-pf_cote2", ""); pg.wait_for_function("params.pf_cote2 === null && layout.plateforme.liaisons[0].rampe.pente <= 0.1801"); pg.wait_for_timeout(200); assert pg.get_attribute("#p-pf_cote2", "placeholder").startswith("Auto, ")
        pg.click('#cal-seg [data-c="equilibree"]'); pg.wait_for_timeout(400)
        # Pendant un glisser, murs et rampe restent en place ; un calcul de l'export les reprend tels quels.
        garde = pg.evaluate("(() => { const cle = () => JSON.stringify(layout.plateforme.liaisons.map((l) => [l.o, l.l, l.voies])), a = cle(), P = site.parcel[2].slice(); site.parcel[2][0] += 2; solve(true); const b = cle(); site.parcel[2] = P; solve(false); return [a === b, a === cle(), Engine.call('solve_json', engineInput(false)).stalls.length === layout.stalls.length]; })()"); assert garde == [True, True, True], garde
        xls = pg.evaluate("buildXls()"); xls = xls if isinstance(xls, str) else json.dumps(xls); assert all(m in xls for m in ["Niveau haut", "Niveau bas", "Mur entre deux niveaux", "Pente de la rampe"]) and "undefined" not in xls and "NaN" not in xls
        # La rampe se touche sur le plan et s'ouvre avec sa pente.
        assert pg.evaluate("partieSous(layout.plateforme.liaisons[0].rampe.axe[8].slice(0, 2))") == "rampes"
        pg.evaluate("ouvrirPartie('rampes')"); pg.wait_for_timeout(200); assert " % sur " in pg.inner_text("#s-rampesurface"); pg.fill("#p-pf_rampe", "12"); pg.wait_for_function("layout.plateforme.liaisons[0].rampe.pente <= 0.1201", timeout=20000); pg.fill("#p-pf_rampe", "18"); pg.wait_for_timeout(1500)
        pg.evaluate("ouvrirPartie('plateforme')"); pg.click('#pn-seg [data-n="1"]'); pg.wait_for_function("!layout.plateforme.niveaux"); pg.wait_for_timeout(700)
        # Quatre mètres sous la voie : une rampe la rejoint dans la parcelle, à la place de l'écart signalé.
        sans = pg.evaluate("layout.stalls.length"); voie = pg.evaluate("layout.plateforme.entrees[0].voie"); pg.fill("#p-pf_cote", str(round(voie - 4, 2)).replace(".", ",")); pg.wait_for_function("layout.plateforme.acces && Math.abs(layout.plateforme.cote - params.pf_cote) < 0.006", timeout=20000); pg.wait_for_timeout(300)
        r["acces"] = a = pg.evaluate("({ places: layout.stalls.length, l: plateforme().acces.l, pente: plateforme().acces.pente, mur: plateforme().acces.hauteur, ecart: plateforme().entrees[0].ecart, voie: document.querySelector('#s-voie').textContent, liste: document.querySelector('#liste [data-id=rampes]').textContent, constats: layout.constats.filter((c) => ['nf.acces.raccord', 'nf.rampe.pente'].includes(c.code)).map((c) => c.statut) })")
        assert a["pente"] <= 0.1801 and a["l"] > 20 and abs(a["ecart"]) < 0.02 and a["voie"].endswith(" plus haut") and a["liste"].endswith("%") and a["constats"] == ["conforme", "conforme"] and sans * 0.6 < a["places"] < sans, a
        # Le sol de la page est celui du moteur : sur l'axe, au bord de la chaussée, et de part et d'autre des murs.
        sol = pg.evaluate("""() => { const p = plateforme(), A = p.acces, n = A.axe.length - 1, axe = Math.max(...A.axe.map((q) => Math.abs(solFini(p, q[0], q[1]) - q[2]))), bord = bordsAcces(A, A.demi).slice(0, n + 1);
          const saut = Math.max(...bord.slice(1).map((q, i) => Math.abs(solFini(p, ...q) - solFini(p, ...bord[i])))), murs = A.murs.flatMap((M) => M.slice(1, -1).map((q, i) => { const [u, v] = [M[i], M[i + 2]], l = Math.hypot(v[0] - u[0], v[1] - u[1]), d = [-(v[1] - u[1]) / l * 0.3, (v[0] - u[0]) / l * 0.3], z = [1, -1].map((s) => solFini(p, q[0] + d[0] * s, q[1] + d[1] * s)); return Math.max(Math.abs(Math.max(...z) - q[2]), Math.abs(Math.min(...z) - q[3])); }));
          return { axe, saut, murs: Math.max(...murs) }; }"""); assert sol["axe"] < 0.002 and sol["saut"] < 0.3 and sol["murs"] < 0.12, sol
        pg.evaluate("ouvrirPartie('rampes')"); pg.wait_for_timeout(300); assert " m, mur de " in pg.inner_text("#s-accessurface") and not pg.evaluate("document.querySelector('#s-rampesurface').offsetHeight"); pg.screenshot(path=str(out / f"{name}-rampe-acces.png"))
        assert pg.evaluate("partieSous(plateforme().acces.axe[Math.floor(plateforme().acces.axe.length / 2)].slice(0, 2))") == "rampes"
        garde = pg.evaluate("(() => { const cle = () => JSON.stringify([plateforme().acces.l1, plateforme().acces.l, plateforme().acces.sens]), a = cle(), P = site.parcel[2].slice(); site.parcel[2][0] += 2; solve(true); const b = cle(); site.parcel[2] = P; solve(false); return [a === b, a === cle(), Engine.call('solve_json', engineInput(false)).stalls.length === layout.stalls.length]; })()"); assert garde == [True, True, True], garde
        xls = pg.evaluate("buildXls()"); xls = xls if isinstance(xls, str) else json.dumps(xls); assert all(m in xls for m in ["Longueur de la rampe d'accès", "Mur le long de la rampe d'accès"]) and "undefined" not in xls and "NaN" not in xls
        # Sans elle, l'écart revient, et la partie reste là pour la rétablir ; calée sur la voie, elle est sans objet.
        pg.click("#p-pf_acces"); pg.wait_for_function("!plateforme().acces", timeout=20000); assert pg.evaluate("document.querySelector('#liste [data-id=rampes]').textContent").endswith("Aucune") and pg.evaluate("Math.abs(plateforme().entrees[0].ecart) > 3 && layout.constats.some((c) => c.code === 'nf.acces.raccord' && c.statut === 'info')")
        pg.click("#p-pf_acces"); pg.wait_for_function("plateforme().acces", timeout=20000); pg.evaluate("ouvrirPartie('plateforme')"); pg.click('#cal-seg [data-c="entree"]'); pg.wait_for_function("params.pf_calage === 'entree' && !plateforme().acces"); pg.wait_for_timeout(200); assert not pg.query_selector("#liste [data-id=rampes]") or not pg.evaluate("document.querySelector('#liste [data-id=rampes]').offsetHeight")
        pg.click('#cal-seg [data-c="equilibree"]'); pg.wait_for_function("params.pf_calage === 'equilibree'"); pg.evaluate("fermerPartie()"); pg.wait_for_timeout(700)
        pg.close(); pg = ouvrir(); pg.wait_for_timeout(1500)
        r["apres_rechargement"] = e2 = pg.evaluate(ETAT); assert e2["trop"] == e["trop"] and e2["equidistance"] == e["equidistance"]
        if name == "pc":
            panne = True; r["message"] = pg.evaluate(IMPORT); pg.wait_for_timeout(500); r["panne"] = e = pg.evaluate(ETAT); panne = False
            assert e["source"] is None and e["trop"] is None and "relief" in r["message"] and e["places"] > 100
            pg.close(); pg = ouvrir(); pg.wait_for_function("basemap && basemap.contours", timeout=10000); r["relu_au_demarrage"] = pg.evaluate(ETAT)
            lidar = False; pg.evaluate(IMPORT); pg.wait_for_timeout(500); r["rge_alti"] = e = pg.evaluate(ETAT); lidar = True
            assert e["source"] == "RGE ALTI" and e["jugees"] == e["places"] and e["moyenne"] > 0
        print(json.dumps(r, ensure_ascii=False, indent=1)); ctx.close()
    b.close()
print("erreurs :", len(errs)); [print(" ", e[:300]) for e in errs[:15]]
sys.exit(1 if errs else 0)
