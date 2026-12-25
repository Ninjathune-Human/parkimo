"""Essai de l'interface par parties dans Chrome : liste selon le type d'étude, réglages utiles seulement, œil, toucher
sur le plan, lien, tailles. Usage : essai_parties.py page.html dossier_des_captures"""
import json, pathlib, sys
from playwright.sync_api import sync_playwright
html = pathlib.Path(sys.argv[1]).read_bytes()
out = pathlib.Path(sys.argv[2]); out.mkdir(exist_ok=True)
errs = []
LISTE = "() => [...document.querySelectorAll('#liste .partie')].map((r) => r.dataset.id)"
# Pour chaque partie : ce que montre le panneau, et ce qui dépasse ou se touche mal.
PANNEAU = """() => { const box = document.querySelector('#reglages'), b = box.getBoundingClientRect(), vus = [...document.querySelectorAll('#rg-corps > .ici')].filter((x) => x.offsetHeight);
  const cmd = [...box.querySelectorAll('input:not([type=checkbox]):not([type=range]), select, .seg')].filter((x) => x.offsetHeight), h = cmd.map((x) => (x.closest('.unit') || x).getBoundingClientRect().height);
  return { ouvert: !box.hidden, titre: document.querySelector('#rg-titre').textContent, blocs: vus.length, dehors: b.right > innerWidth + 1 || b.bottom > innerHeight + 1 || b.top < -1, large: document.documentElement.scrollWidth > innerWidth,
    alignees: new Set([...box.querySelectorAll('.field > .seg, .field > .unit:has(input), .field > .pop, .field > .deux')].filter((x) => x.offsetHeight).map((x) => Math.round(x.getBoundingClientRect().left))).size < 2,
    champs: cmd.map((x) => x.id).filter(Boolean), basse: Math.min(...h, 99), coupes: cmd.filter((x) => x.scrollWidth > x.clientWidth + 1 && x.tagName !== 'SELECT').map((x) => x.id) }; }"""
ATTENDU = {
    "surface": {"programme", "rangees", "voies", "places", "plantes", "arbres", "vehicules", "limites"},
    "silo": {"programme", "niveaux", "voies", "places", "rampes", "structure", "escaliers", "facades", "controle", "vehicules", "limites"},
}
ko = []
def verifie(vue, quoi, ok, detail=""):
    if not ok: ko.append(f"[{vue}] {quoi} {detail}")

with sync_playwright() as p:
    b = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=["--no-sandbox"])
    for name, vp in [("pc", (1440, 900)), ("ipad", (834, 1194)), ("iphone", (375, 812))]:
        tactile = name != "pc"
        ctx = b.new_context(viewport={"width": vp[0], "height": vp[1]}, device_scale_factor=2 if tactile else 1, has_touch=tactile, is_mobile=tactile)
        ctx.route("http://parkimo.localhost/", lambda r: r.fulfill(status=200, content_type="text/html; charset=utf-8", body=html))
        ctx.route("https://**", lambda r: r.abort())
        pg = ctx.new_page(); pg.on("pageerror", lambda e: errs.append(f"[{name}] {e}"))
        pg.goto("http://parkimo.localhost/"); pg.wait_for_function("typeof layout !== 'undefined' && !document.querySelector('#boot')", timeout=30000)
        r = {"vue": name}
        for t in ("surface", "silo"):
            pg.click(f'#t-seg [data-t="{t}"]')
            if t == "silo": pg.evaluate("() => { params.silo_niveaux = 4; syncParamsUI(); solve(false); fit(); }")
            L = pg.evaluate(LISTE); r[t] = L; verifie(name, t, ATTENDU[t] <= set(L), str(ATTENDU[t] - set(L)))
            autre = "p-silo_" if t == "surface" else "p-planter"
            for q in L:
                pg.evaluate("(id) => ouvrirPartie(id)", q); pg.wait_for_timeout(60); e = pg.evaluate(PANNEAU)
                verifie(name, f"{t}/{q}", e["ouvert"] and e["blocs"] > 0 and not e["dehors"] and not e["large"] and not e["coupes"] and e["alignees"], json.dumps(e, ensure_ascii=False))
                verifie(name, f"{t}/{q} commandes basses", e["basse"] >= (36 if tactile else 28) - 0.5, str(e["basse"]))
                verifie(name, f"{t}/{q} réglage étranger", not [c for c in e["champs"] if c.startswith(autre) or c.startswith("p-pente")], str(e["champs"]))
            pg.evaluate("fermerPartie()")
        # Places adaptées : posées, et dites conformes.
        r["pmr"] = m = pg.evaluate("[layout.metrics.pmr, layout.metrics.pmr_required, layout.metrics.irve, layout.metrics.irve_required]")
        verifie(name, "PMR et recharge en Structure", m[0] >= m[1] > 0 and m[2] >= m[3] > 0, str(m))
        # Largeur de rampe et second ascenseur.
        avant = pg.evaluate("layout.metrics.stalls"); pg.evaluate("ouvrirPartie('escaliers')"); pg.click('#ascn-seg [data-n="2"]'); pg.wait_for_timeout(300)
        verifie(name, "second ascenseur", pg.evaluate("layout.ouvrage.evacuation.ascenseurs") == 2)
        pg.evaluate("ouvrirPartie('rampes')"); pg.fill("#p-silo_largeur", "4"); pg.wait_for_function("Math.abs(Math.min(...[0, 1].map((k) => { const q = layout.ouvrage.rampes[0].q; return Math.hypot(q[k + 1][0] - q[k][0], q[k + 1][1] - q[k][1]); })) - 4) < 0.02", timeout=8000)
        # Volées de deux unités de passage : chaque cage prend deux places ; hélice : sa largeur, sans pente à régler ; bouts échangés.
        pg.evaluate("ouvrirPartie('escaliers')"); n = pg.evaluate("layout.metrics.stalls"); pg.fill("#p-silo_volee", "1,4"); pg.wait_for_function(f"layout.metrics.stalls < {n}", timeout=8000)
        verifie(name, "volées larges", pg.evaluate("layout.ouvrage.noyaux.filter((n) => !n.ascenseur).some((n) => Math.hypot(n.q[1][0] - n.q[0][0], n.q[1][1] - n.q[0][1]) > 4.9)")); pg.fill("#p-silo_volee", "0,9")
        pg.evaluate("ouvrirPartie('rampes')"); pg.select_option("#ra-sel", "helice"); pg.wait_for_function("layout.ouvrage.implantation === 'helice'", timeout=8000)
        vus = pg.evaluate("['p-silo_pente', 'p-silo_largeur', 'p-silo_helice'].filter((i) => document.getElementById(i).offsetHeight)"); verifie(name, "réglages d'une hélice", vus == ["p-silo_helice"], str(vus))
        M = "qCentre(layout.ouvrage.rampes.find((r) => r.montee).q)"; a = pg.evaluate(M); pg.click("#p-silo_inverse"); pg.wait_for_timeout(400); c = pg.evaluate(M); verifie(name, "bouts échangés", abs(a[0] - c[0]) > 20, f"{a} {c}")
        pg.click("#p-silo_inverse"); pg.select_option("#ra-sel", "auto"); pg.wait_for_function("layout.ouvrage.implantation === 'rangee'", timeout=8000)
        # Façades : ventelles ouvertes à 60 %, mur percé à 30 % signalé ; voiles ; sens des poutres seulement s'il y en a.
        pg.evaluate("ouvrirPartie('facades')"); verifie(name, "vide d'une façade ouverte", not pg.evaluate("document.querySelector('#p-silo_vide').offsetHeight"))
        pg.select_option("#fa-sel", "ventelles"); pg.wait_for_function("layout.ouvrage.enveloppe.parement === 'ventelles'", timeout=8000); verifie(name, "ventelles à 60 %", pg.evaluate("layout.ouvrage.enveloppe.ouvert >= 0.5 && !document.querySelector('#s-ouvert .chip')"))
        pg.select_option("#fa-sel", "maconnerie"); pg.fill("#p-silo_vide", "30"); pg.wait_for_function("layout.ouvrage.enveloppe.ouvert < 0.31", timeout=8000); verifie(name, "façade trop fermée", pg.evaluate("!!document.querySelector('#s-ouvert .chip') && layout.constats.some((c) => c.code === 'ps.ventile' && c.statut === 'ecart')"))
        pg.select_option("#fa-sel", "ouverte"); pg.evaluate("ouvrirPartie('structure')"); verifie(name, "dalle sans poutre", not pg.evaluate("document.querySelector('#po-field').offsetHeight"))
        pg.click('#d-seg [data-d="moyenne"]'); pg.wait_for_function("layout.ouvrage.plancher.ossature", timeout=8000); pg.click('#po-seg [data-p="long"]'); pg.wait_for_timeout(300); verifie(name, "poutres en long", pg.evaluate("!layout.ouvrage.plancher.ossature.travers"))
        pg.select_option("#vo-sel", "tous"); pg.wait_for_function("layout.ouvrage.enveloppe.voiles.length >= 4", timeout=8000); pg.select_option("#vo-sel", "aucun"); pg.click('#d-seg [data-d="longue"]'); pg.wait_for_timeout(300)
        # Bande piétonne : prise dans l'allée, sans perdre de place.
        n = pg.evaluate("layout.metrics.stalls"); pg.evaluate("ouvrirPartie('voies')"); pg.fill("#p-silo_pietons", "0,8"); pg.wait_for_function("layout.ouvrage.pietons", timeout=8000)
        verifie(name, "bande piétonne", pg.evaluate("layout.ouvrage.pietons.bandes.length >= 3 && layout.ouvrage.pietons.passages.length >= 1") and pg.evaluate("layout.metrics.stalls") == n); pg.fill("#p-silo_pietons", ""); pg.wait_for_function("!layout.ouvrage.pietons", timeout=8000)
        # Toucher une place sur le plan ouvre ses réglages ; le lien relie le panneau à la partie (pas sur téléphone).
        pg.evaluate("() => { fermerPartie(); setSel(null); fit(); }"); pg.wait_for_timeout(200)
        x, y = pg.evaluate("() => { const L = nivStalls(), q = L[Math.floor(L.length / 2)].q, c = toS([0, 1].map((k) => (q[0][k] + q[2][k]) / 2)), r = canvas.getBoundingClientRect(); return [c[0] + r.left, c[1] + r.top]; }")
        (pg.touchscreen.tap if tactile else pg.mouse.click)(x, y); pg.wait_for_timeout(500)
        r["touche"] = pg.evaluate("[PARTIE, !document.querySelector('#lien').hasAttribute('hidden')]")
        verifie(name, "toucher une place", r["touche"] == ["places", name != "iphone"], str(r["touche"]))
        pg.screenshot(path=str(out / f"parties-{name}.png"))
        # L'œil masque et remontre ; le nom garde sa place.
        if name == "iphone": sel = "#rg-oeil"
        else: sel = '#liste [data-id="places"] .oeil'
        pg.click(sel); a = pg.evaluate("VIS.places"); pg.click(sel); verifie(name, "œil", a is False and pg.evaluate("VIS.places") is True)
        if name != "iphone": pg.click('#liste [data-id="places"] .nom'); verifie(name, "refermer", pg.evaluate("PARTIE") is None)
        else: pg.click("#rg-x"); verifie(name, "refermer", pg.evaluate("PARTIE") is None)
        # Cibles de toucher : 44 px au moins, zone invisible comprise.
        if tactile:
            petites = pg.evaluate("""() => [...document.querySelectorAll('#side button, #toolbar button, #niv button, #fit')].filter((e) => e.offsetHeight && !e.disabled).map((e) => { const r = e.getBoundingClientRect(), x = r.left + r.width / 2, s = getComputedStyle(e, '::before'), z = s.content !== 'none' && s.position === 'absolute' ? parseFloat(s.top) * -1 : 0; return [e.id || e.className + ' ' + e.textContent.slice(0, 12), Math.round(r.height + 2 * Math.max(0, z))]; }).filter((q) => q[1] < 43)""")
            verifie(name, "cibles de toucher", not petites, str(petites[:8]))
        print(json.dumps(r, ensure_ascii=False)); ctx.close()
    b.close()
print("\n".join(["ÉCHECS :", *ko, *errs]) if ko or errs else "tout passe")
sys.exit(bool(ko or errs))
