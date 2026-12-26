"""Essai de la vue 3D dans Chrome, sur les trois types d'étude : ouverture, gestes, niveaux, suivi du plan, retour.
Usage : essai_3d.py page.html dossier_des_captures [dossier_three]
dossier_three (facultatif, machine sans accès au CDN) : paquet npm three@0.187.0 décompressé."""
import pathlib, sys
from playwright.sync_api import sync_playwright
html = pathlib.Path(sys.argv[1]).read_bytes()
out = pathlib.Path(sys.argv[2]); out.mkdir(exist_ok=True)
vendor = pathlib.Path(sys.argv[3]) if len(sys.argv) > 3 else None
CDN = "https://cdn.jsdelivr.net/npm/three@0.187.0/"
GL = ["--no-sandbox", "--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"]
POSEE = "vue3 && vue3.S && vue3.S === layout.scene && !vue3.cible && !vue3.image"
# Versant à 30 % sous une route à 200 m, sans fond de carte : relief posé à la main.
VERSANT = """() => {
  const nx = 141, ny = 71, z = []; for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) { const y = -50 + j; z.push(Math.round(100 * (100 + 0.3 * (Math.min(0, y + 3.5) + Math.max(0, y - 3.5))))); }
  const rect = { x0: -70, y0: -50, x1: 70, y1: 20 };
  basemap = { O: [800000, 5400000], k: 0.72, z: 18, mrect: rect, rect, img: null, layers: { parcelles: [], bati: [], feuilles: [], communes: [] }, date: "", relief: { source: "LiDAR HD", o: [-70, -50], pas: [1, 1], nx, base: 100, z },
    abords: { box: [-1e4, -1e4, 1e4, 1e4], routes: [{ axe: [[-70, 0], [0, 0], [70, 0]], largeur: 5 }], batis: [{ polys: [[[[45, -30], [55, -30], [55, -20], [45, -20]]]], bb: [45, -30, 55, -20], p: { hauteur: 8 } }] } };
  exampleName = "mine"; site = normSite({ parcel: [[-32, -4.5], [32, -4.5], [34, -30], [-34, -30]], setbacks: [0, 0, 0, 0], exclusions: [], buildings: [], landscapes: [], basins: [], entries: [{ edge: 0, t: 0.5 }] });
  computeContours(); lastAngle = null; solve(false); fit();
}"""
TYPE = "(t) => { choisirType(t); syncParamsUI(); lastAngle = null; solve(false); }"
errs = []


def verifier(ok, quoi):
    print("  ok " if ok else "  NON", quoi)
    if not ok: errs.append(quoi)


with sync_playwright() as p:
    b = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=GL)
    for nom, vp, tactile, sombre in [("pc", (1440, 900), False, False), ("ipad", (1024, 1366), True, True), ("iphone", (375, 812), True, False)]:
        print(nom)
        ctx = b.new_context(viewport={"width": vp[0], "height": vp[1]}, device_scale_factor=2 if nom == "iphone" else 1, has_touch=tactile, color_scheme="dark" if sombre else "light")
        ctx.route("http://parkimo.localhost/", lambda r: r.fulfill(status=200, content_type="text/html; charset=utf-8", body=html))
        ctx.route("https://data.geopf.fr/**", lambda r: r.abort())
        reseau = {"ouvert": False}
        def cdn(r):
            if not reseau["ouvert"]: return r.abort()
            return r.fulfill(path=str(vendor / r.request.url[len(CDN):]), content_type="text/javascript", headers={"access-control-allow-origin": "*"}) if vendor else r.continue_()
        ctx.route(CDN + "**", cdn)
        pg = ctx.new_page(); pg.on("pageerror", lambda e: errs.append(f"[{nom}] {e}"))
        pg.goto("http://parkimo.localhost/"); pg.wait_for_function("typeof layout !== 'undefined' && !document.querySelector('#boot')", timeout=30000)
        pg.evaluate(VERSANT); pg.evaluate(TYPE, "pente"); pg.wait_for_timeout(300)

        pg.click("#b-3d"); pg.wait_for_timeout(500)
        verifier(not pg.evaluate("EN3D") and "connexion" in pg.inner_text("#toast"), "sans réseau, un message et le plan reste")
        pg.wait_for_timeout(3200); reseau["ouvert"] = True
        avant = pg.evaluate("JSON.stringify([view, NIV])")
        pg.click("#b-3d"); pg.wait_for_function(POSEE, timeout=30000)
        verifier(pg.evaluate("EN3D && getComputedStyle(document.querySelector('#vue3d')).visibility === 'visible'"), "la vue s'ouvre")

        for t in ["pente", "surface", "silo"]:
            pg.evaluate(TYPE, t)
            if t == "silo": pg.evaluate("() => { params.silo_niveaux = 3; solve(false); }")
            pg.wait_for_function(POSEE, timeout=30000); pg.wait_for_timeout(200); pg.screenshot(path=str(out / f"3d-{nom}-{t}.png"))
            e = pg.evaluate("""() => {
              const n = [...vue3.niveaux.values()].flatMap((g) => g.children).filter((o) => o.isInstancedMesh).length, P = layout.scene.places, a = freeArea(4, 3, 14), V = new vue3.T.Vector3(), dehors = [];
              for (const q of P) for (const [i, c] of q.q.entries()) { V.set(c[0], c[1], q.z[i] + vue3.au(...c)).project(vue3.cam); const x = (V.x + 1) / 2 * W, y = (1 - V.y) / 2 * H; if (x < a.x0 || x > a.x1 || y < a.y0 || y > a.y1) dehors.push([x, y]); }
              return { places: layout.stalls.length, scene: P.length, instances: n, triangles: [...vue3.niveaux.values()].flatMap((g) => g.children).reduce((s, o) => s + (o.isMesh && o.name !== 'trait' ? (o.geometry.index || o.geometry.attributes.position).count / 3 * (o.count || 1) : 0), 0), matieres: [...new Set([...vue3.niveaux.values()].flatMap((g) => g.children).filter((o) => o.isMesh).map((o) => o.name))], pose: vue3.fini && [vue3.fini.cote, layout.plateforme.pente], dehors: dehors.length };
            }""")
            print("   ", t, e)
            verifier(e["places"] > 10 and e["scene"] >= e["places"] and e["triangles"] > 1000 and {"pente": {"dalle", "place"}, "surface": {"terrain", "enrobe", "place", "plante"}, "silo": {"dalle", "enrobe", "place"}}[t] <= set(e["matieres"]), f"{t} : l'étude est montrée")
            verifier(e["dehors"] == 0, f"{t} : toutes les places sont dans la partie libre de l'écran")
            verifier({"pente": e["pose"] is None, "surface": e["pose"] and 170 < e["pose"][0] < 200 and e["pose"][1] == 0.02, "silo": e["pose"] and 170 < e["pose"][0] < 200 and e["pose"][1] == 0}[t], f"{t} : posée sur sa plate-forme")
            if t == "surface":  # deux niveaux : murs, garde-corps et rampe ; aucun morceau de sol à cheval sur deux
                pg.evaluate("() => { params.pf_niveaux = 2; solve(false); }"); pg.wait_for_function("vue3.fini.liaisons && " + POSEE, timeout=30000); pg.wait_for_timeout(200); pg.screenshot(path=str(out / f"3d-{nom}-deux-niveaux.png"))
                n2 = pg.evaluate("""() => {
                  const M = [...vue3.niveaux.values()].flatMap((g) => g.children).filter((o) => o.isMesh && !o.isInstancedMesh), raide = (nom) => { let pire = 0; for (const o of M) if (o.name === nom) { const P = o.geometry.attributes.position; for (let i = 0; i < P.count; i += 3) { const [a, b, c] = [0, 1, 2].map((k) => [P.getX(i + k), P.getY(i + k), P.getZ(i + k)]), d = Math.max(...[[a, b], [b, c], [c, a]].map(([p, q]) => Math.abs(p[2] - q[2]) / Math.max(0.5, Math.hypot(p[0] - q[0], p[1] - q[1])))); pire = Math.max(pire, d); } } return pire; };
                  return { noms: ['mur', 'rampe', 'garde'].filter((n) => M.some((o) => o.name === n)).length, enrobe: raide('enrobe'), places: raide('place'), n: layout.plateforme.niveaux.map((x) => x.places), tetes: layout.plateforme.liaisons.map((l) => { const A = l.rampe.axe, z = (p, d) => vue3.au(p[0] + l.sens[0] * d, p[1] + l.sens[1] * d); return [Math.abs(z(A[0], -1) - z(A[0], 0.5)), Math.abs(z(A[A.length - 1], 1) - z(A[A.length - 1], -0.5))]; }) };
                }"""); print("    deux niveaux", n2)
                verifier(n2["noms"] == 3 and min(n2["n"]) > 0 and n2["enrobe"] < 0.08 and n2["places"] < 0.03 and max(max(x) for x in n2["tetes"]) < 0.12, "surface : deux niveaux d'aplomb, murs et rampe compris")
                pg.evaluate("() => { params.pf_niveaux = 1; solve(false); }"); pg.wait_for_function("!vue3.fini.liaisons && " + POSEE, timeout=30000)
                # La voie 4 m plus haut, l'entrée près d'un angle : la rampe d'accès, ses murs, et un sol sans facette qui saute d'une hauteur à l'autre.
                pg.evaluate("() => { window.avantRampe = JSON.stringify([site.entries, params]); site.entries = [{ ...site.entries[0], t: 0.15 }]; params.pf_calage = 'imposee'; params.pf_cote = plateforme().entrees[0].voie - 4; solve(false); }"); pg.wait_for_function("vue3.fini.acces && " + POSEE, timeout=30000); pg.wait_for_timeout(200); pg.screenshot(path=str(out / f"3d-{nom}-rampe-acces.png"))
                ra = pg.evaluate("""() => {
                  const M = [...vue3.niveaux.values()].flatMap((g) => g.children).filter((o) => o.isMesh && !o.isInstancedMesh), A = vue3.fini.acces, n = A.axe.length - 1;
                  const pente = (nom) => { let pire = 0; for (const o of M) if (o.name === nom) { const P = o.geometry.attributes.position; for (let i = 0; i < P.count; i += 3) { const [a, b, c] = [0, 1, 2].map((k) => [P.getX(i + k), P.getY(i + k), P.getZ(i + k)]), u = b.map((v, k) => v - a[k]), v = c.map((w, k) => w - a[k]), N = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]; if (Math.abs(N[2]) > 0.1) pire = Math.max(pire, Math.hypot(N[0], N[1]) / Math.abs(N[2])); } } return pire; };
                  return { noms: ['mur', 'rampe', 'garde'].filter((x) => M.some((o) => o.name === x)).length, rampe: pente('rampe'), terrain: pente('terrain'), enrobe: pente('enrobe'), plante: pente('plante'), entree: Math.abs(vue3.au(...A.axe[0].slice(0, 2)) - layout.plateforme.entrees[0].voie), bout: Math.abs(vue3.au(...A.axe[n].slice(0, 2).map((x, k) => x + A.dir[n][k])) - vue3.au(...A.axe[n].slice(0, 2).map((x, k) => x - A.dir[n][k]))), restes: A.sol.filter((s, i) => s[0] > A.demi[i][0] + 0.4 || s[1] > A.demi[i][1] + 0.4).length };
                }"""); print("    rampe d'accès", ra)
                verifier(ra["noms"] == 3 and ra["rampe"] < 0.26 and ra["terrain"] < 0.3 and ra["enrobe"] < 0.03 and ra["plante"] < 0.3 and ra["entree"] < 0.02 and ra["bout"] < 0.15, "surface : la rampe d'accès part de la voie et arrive au niveau, le sol suit")
                pg.evaluate("() => { const [e, p] = JSON.parse(window.avantRampe); site.entries = e; Object.assign(params, p); syncParamsUI(); solve(false); }"); pg.wait_for_function(POSEE, timeout=30000)
            if t == "pente":  # la rampe se touche en 3D, et le panneau s'y relie
                pg.evaluate("ouvrirPartie('rampe')"); pg.wait_for_timeout(300); pg.wait_for_function(POSEE, timeout=30000)
                a = pg.evaluate("(() => { const a = ancre(), r = vue3.cv.getBoundingClientRect(); return a && [vue3.toucher(a[0] + r.left, a[1] + r.top), !document.querySelector('#lien').hasAttribute('hidden')]; })()")
                verifier(a and a[0] == "rampe" and a[1] == (nom != "iphone"), f"pente : la rampe est reliée à ses réglages ({a})"); pg.evaluate("fermerPartie()"); pg.wait_for_function(POSEE, timeout=30000)
                # Le trait rouge se prend en 3D comme sur le plan, sans bouger la vue ; deux doigts posés dessus zooment.
                F = lambda: pg.evaluate("({ f: pte().file, e: vue3.file().map((p) => vue3.ecran(p)), l: pte().longueur, main: !!site.file, v: [vue3.vue.x, vue3.vue.az, vue3.vue.s] })")
                def tirer(a, z, n=8):
                    P = [(a[0] + (z[0] - a[0]) * i / n, a[1] + (z[1] - a[1]) * i / n) for i in range(n + 1)]
                    if tactile:
                        s = ctx.new_cdp_session(pg); s.send("Input.dispatchTouchEvent", {"type": "touchStart", "touchPoints": [{"x": P[0][0], "y": P[0][1]}]})
                        for q in P[1:]: s.send("Input.dispatchTouchEvent", {"type": "touchMove", "touchPoints": [{"x": q[0], "y": q[1]}]}); pg.wait_for_timeout(20)
                        s.send("Input.dispatchTouchEvent", {"type": "touchEnd", "touchPoints": []})
                    else:
                        pg.mouse.move(*P[0]); verifier(pg.evaluate("vue3.cv.classList.contains('prise')"), "pente : le curseur annonce la prise"); pg.mouse.down(); [pg.mouse.move(*q) for q in P[1:]]; pg.wait_for_timeout(100); pg.mouse.up()
                    pg.wait_for_timeout(500); pg.wait_for_function(POSEE, timeout=30000)
                a = F(); u = [a["e"][1][i] - a["e"][0][i] for i in (0, 1)]; loin = lambda p, q: sum((x - y) ** 2 for x, y in zip(p, q)) ** 0.5
                tirer(a["e"][1], [a["e"][1][i] - 0.4 * u[i] for i in (0, 1)]); c = F()
                verifier(c["main"] and c["l"] < a["l"] - 5 and loin(c["f"][0], a["f"][0]) < 2.5 and c["v"] == a["v"], f"pente : un bout tiré raccourcit le parc, vue immobile ({a['l']} → {c['l']})")
                pg.screenshot(path=str(out / f"3d-{nom}-position.png")); tirer(c["e"][2], [c["e"][2][i] + 0.2 * u[i] for i in (0, 1)]); g = F()
                verifier(abs(g["l"] - c["l"]) < 0.1 and loin(g["f"][0], c["f"][0]) > 3, "pente : l'entrée déplace le parc"); verifier(min(loin(p, g["f"][0]) for p in pg.evaluate("pte().niveaux[0].dalle")) < 0.05, "pente : le trait est sur la façade")
                verifier(pg.is_visible("#sel-auto") and pg.evaluate("document.querySelector('#selbar').getBoundingClientRect().right <= innerWidth"), "pente : la barre propose le placement automatique")
                pg.evaluate("undo()"); pg.wait_for_function(POSEE, timeout=30000); verifier(loin(F()["f"][0], c["f"][0]) < 0.05, "pente : le déplacement s'annule")
                if tactile:
                    s = ctx.new_cdp_session(pg); e = F()["e"][2]; doigts = lambda genre, *P: s.send("Input.dispatchTouchEvent", {"type": genre, "touchPoints": [{"x": x, "y": y, "id": i} for i, (x, y) in enumerate(P)]})
                    doigts("touchStart", e); doigts("touchStart", e, (e[0] + 60, e[1])); [doigts("touchMove", (e[0] - 4 * k, e[1]), (e[0] + 60 + 4 * k, e[1])) for k in range(1, 9)]; doigts("touchEnd"); h = F()
                    verifier(h["v"][2] > 1.5 * c["v"][2] and loin(h["f"][0], c["f"][0]) < 0.05, "pente : deux doigts sur le trait zooment"); pg.click("#b-fit"); pg.wait_for_function(POSEE, timeout=30000)
                    q = F()["e"][2]; pg.touchscreen.tap(*q); pg.wait_for_timeout(200)
                else: pg.mouse.click(*F()["e"][2]); pg.wait_for_timeout(200)
                pg.click("#sel-auto"); pg.wait_for_timeout(300); pg.wait_for_function(POSEE, timeout=30000); verifier(not F()["main"] and F()["l"] == a["l"], "pente : retour au placement automatique")
                pg.click('#niv button[data-n="eclate"]'); pg.wait_for_timeout(150); pg.wait_for_function(POSEE); verifier(not pg.is_visible("#file3d line:last-of-type") and not pg.is_visible("#selbar"), "pente : éclaté, le trait s'efface")
                pg.click('#niv button[data-n="dernier"]'); pg.wait_for_timeout(150); pg.wait_for_function(POSEE); pg.click("#b-fit"); pg.wait_for_function(POSEE)
        verifier(not pg.is_visible("#file3d line:last-of-type"), "hors pente, pas de trait")
        # Plate-forme : toucher le sol autour du parc l'ouvre ; la cote saisie déplace le parc ; le calage la rend.
        verifier(pg.evaluate("vue3.au(3, 7) === layout.plateforme.cote"), "le silo est à la cote de sa plate-forme")
        verifier(pg.evaluate("() => { const r = layout.plateforme.repere, q = new vue3.T.Vector3(...r, vue3.au(...r)); vue3.placer(); vue3.cam.updateMatrixWorld(); q.project(vue3.cam); const L = vue3.sous((q.x + 1) / 2 * vue3.w, (1 - q.y) / 2 * vue3.h); return L.includes('terrain') && partieDe('terrain') === 'plateforme'; }"), "la plate-forme se touche en 3D")
        pg.evaluate("ouvrirPartie('plateforme')"); libre = pg.evaluate("vue3.au(0, 0)"); pg.fill("#p-pf_cote", "181,25"); pg.wait_for_function("layout.ouvrage.cote === 181.25 && " + POSEE)
        verifier(pg.evaluate("vue3.au(0, 0) === 181.25 && params.pf_calage === 'imposee'"), "la cote saisie déplace le parc")
        pg.click('#cal-seg [data-c="entree"]'); pg.wait_for_timeout(300); pg.wait_for_function(POSEE); verifier(pg.evaluate("Math.abs(vue3.au(0, 0) - layout.plateforme.entrees[0].voie) < 0.01"), "calée sur la voie à l'entrée")
        pg.click('#cal-seg [data-c="equilibree"]'); pg.wait_for_timeout(300); pg.wait_for_function(POSEE); verifier(pg.evaluate("vue3.au(0, 0)") == libre and pg.evaluate("Math.abs(layout.plateforme.deblai - layout.plateforme.remblai) < 0.02 * layout.plateforme.deblai"), "équilibrée : autant de déblai que de remblai")
        pg.evaluate("fermerPartie()")
        # Niveaux d'un silo : le rez seul, puis tout.
        pg.click('#niv button[data-n="rdc"]'); pg.wait_for_timeout(200)
        verifier(pg.evaluate("[...vue3.niveaux].every(([n, g]) => g.visible === (n === 0))"), "le rez seul")
        pg.screenshot(path=str(out / f"3d-{nom}-rez.png")); pg.click('#niv button[data-n="dernier"]')

        # Éclaté : tous les plateaux sont découverts et restent dans la partie libre de l'écran.
        pg.click('#niv button[data-n="eclate"]'); pg.wait_for_timeout(150); pg.wait_for_function(POSEE); pg.wait_for_timeout(200); pg.screenshot(path=str(out / f"3d-{nom}-eclate.png"))
        verifier(pg.evaluate("""() => { const a = freeArea(4, 3, 14), V = new vue3.T.Vector3(), z = [...vue3.niveaux.values()].map((g) => g.position.z);
          return z.length === 3 && z[1] > 5 && z[2] > z[1] && layout.scene.places.every((p) => p.q.every((c, i) => { V.set(c[0], c[1], p.z[i] + vue3.au(...c) + vue3.niveaux.get(p.niveau).position.z).project(vue3.cam); const x = (V.x + 1) / 2 * W, y = (1 - V.y) / 2 * H; return x > a.x0 && x < a.x1 && y > a.y0 && y < a.y1; })); }"""), "l'éclaté écarte les niveaux et tient dans l'écran")
        pg.evaluate(TYPE, "surface"); pg.wait_for_timeout(150); pg.wait_for_function(POSEE); verifier(pg.evaluate("vue3.vue.dep === 0 && vue3.decor.visible"), "changer de type referme l'éclaté"); pg.evaluate(TYPE, "silo"); pg.wait_for_timeout(150); pg.wait_for_function(POSEE)
        pg.click('#niv button[data-n="dernier"]'); pg.wait_for_timeout(150); pg.wait_for_function(POSEE); verifier(pg.evaluate("[...vue3.niveaux.values()].every((g) => g.position.z === 0) && vue3.decor.visible"), "les niveaux se rempilent")
        # Rendus : le trait n'a ni ombre ni matière, le choix est gardé ; la photo ne se propose que s'il y en a une.
        pg.click('#rendu [data-r="trait"]'); pg.wait_for_timeout(150); pg.wait_for_function(POSEE); pg.wait_for_timeout(200); pg.screenshot(path=str(out / f"3d-{nom}-trait.png"))
        verifier(pg.evaluate("RENDU === 'trait' && !vue3.soleil.visible && vue3.mats.get('dalle').color.equals(vue3.mats.get('enrobe').color) && localStorage.getItem('parkimo.rendu') === 'trait'"), "le rendu au trait")
        verifier(not pg.is_visible('#rendu [data-r="photo"]'), "sans photo aérienne, elle n'est pas proposée")
        pg.click('#rendu [data-r="maquette"]'); pg.wait_for_timeout(150); pg.wait_for_function(POSEE); verifier(pg.evaluate("vue3.soleil.visible"), "retour à la maquette")

        # Gestes.
        lire = lambda: pg.evaluate("({ ...vue3.vue })"); v0 = lire(); x, y = vp[0] * 0.55, vp[1] * 0.42
        if tactile:
            c = ctx.new_cdp_session(pg); doigts = lambda genre, P: c.send("Input.dispatchTouchEvent", {"type": genre, "touchPoints": [{"x": a, "y": b, "id": i} for i, (a, b) in enumerate(P)]})
            doigts("touchStart", [(x, y)]); [doigts("touchMove", [(x + 8 * k, y)]) for k in range(1, 9)]; doigts("touchEnd", [])
            v1 = lire(); verifier(abs(v1["az"] - v0["az"]) > 0.2 and abs(v1["x"] - v0["x"]) < 1e-6, "un doigt tourne")
            doigts("touchStart", [(x - 30, y), (x + 30, y)]); [doigts("touchMove", [(x - 30 - 6 * k, y), (x + 30 + 6 * k, y)]) for k in range(1, 9)]; doigts("touchEnd", [])
            v2 = lire(); verifier(v2["s"] > 1.6 * v1["s"] and abs(v2["az"] - v1["az"]) < 0.02, "deux doigts zooment")
            doigts("touchStart", [(x - 30, y), (x + 30, y)]); [doigts("touchMove", [(x - 30 + 5 * k, y), (x + 30 + 5 * k, y)]) for k in range(1, 9)]; doigts("touchEnd", [])
            v3 = lire(); verifier(((v3["x"] - v2["x"]) ** 2 + (v3["y"] - v2["y"]) ** 2) ** 0.5 > 1, "deux doigts déplacent")
        else:
            pg.mouse.move(x, y); pg.mouse.down(); pg.mouse.move(x + 80, y, steps=6); pg.mouse.up()
            v1 = lire(); verifier(abs(v1["az"] - v0["az"]) > 0.2, "la souris tourne")
            pg.mouse.wheel(0, -400); pg.wait_for_timeout(200); v2 = lire(); verifier(v2["s"] > 1.2 * v1["s"], "la molette zoome")
            pg.mouse.down(button="right"); pg.mouse.move(x + 160, y, steps=6); pg.mouse.up(button="right")
            v3 = lire(); verifier(((v3["x"] - v2["x"]) ** 2 + (v3["y"] - v2["y"]) ** 2) ** 0.5 > 1, "le clic droit déplace")
        # Le plan change sous la vue : elle suit, sans bouger la caméra.
        n = pg.evaluate("layout.scene.niveaux.length"); pg.evaluate("() => { params.silo_niveaux = 5; solve(false); commit(); }"); pg.wait_for_function(POSEE)
        verifier(pg.evaluate("layout.scene.niveaux.length") == n + 2 and abs(lire()["s"] - v3["s"]) < 1e-6, "la vue suit le plan, cadrage gardé")
        pg.click("#b-fit"); pg.wait_for_function(POSEE); verifier(lire()["s"] != v3["s"], "le bouton de cadrage recadre")
        pg.evaluate("() => { VIS.photo = VIS.vehicules = false; redraw(); }"); pg.wait_for_timeout(300)
        verifier(pg.evaluate("[...vue3.niveaux.values()].flatMap((g) => g.children).filter((o) => o.isInstancedMesh && o.geometry === vue3.caisse[0]).length") == 0, "le calque Véhicules agit en 3D")
        # Retour au plan, à l'identique ; un outil de dessin referme la vue.
        pg.evaluate(TYPE, "pente"); pg.wait_for_function(POSEE); pg.click("#b-plan"); pg.wait_for_function("!EN3D", timeout=10000)
        verifier(pg.evaluate("JSON.stringify([view, NIV])") == avant and not pg.evaluate("document.querySelector('#b-add').disabled"), "le plan est retrouvé tel quel")
        pg.click("#b-3d"); pg.wait_for_function("EN3D && " + POSEE); pg.evaluate("setMode('draw')"); verifier(not pg.evaluate("EN3D"), "tracer une parcelle ramène au plan"); pg.evaluate("setMode('edit')")
        large = pg.evaluate("document.documentElement.scrollWidth"); verifier(large <= vp[0], "rien ne dépasse de l'écran")
        ctx.close()
    b.close()
    # Sans WebGL.
    b = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=["--no-sandbox", "--disable-gpu", "--disable-software-rasterizer", "--disable-3d-apis"]); print("sans WebGL")
    ctx = b.new_context(); ctx.route("http://parkimo.localhost/", lambda r: r.fulfill(status=200, content_type="text/html; charset=utf-8", body=html))
    ctx.route(CDN + "**", lambda r: r.fulfill(path=str(vendor / r.request.url[len(CDN):]), content_type="text/javascript", headers={"access-control-allow-origin": "*"}) if vendor else r.continue_())
    pg = ctx.new_page(); pg.goto("http://parkimo.localhost/"); pg.wait_for_function("typeof layout !== 'undefined' && !document.querySelector('#boot')", timeout=30000)
    pg.click("#b-3d"); pg.wait_for_timeout(1500); verifier("n'affiche pas la 3D" in pg.inner_text("#toast") and not pg.evaluate("EN3D"), "un message, et le plan reste"); b.close()
print("\n".join(errs) or "tout passe"); sys.exit(1 if errs else 0)
