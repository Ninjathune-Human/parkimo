"""Essai des demi-niveaux : cote de chaque demi-plateau, échange des deux, 3D, tableur, DXF.
Usage : essai_demi_niveaux.py page.html captures [dossier de three]"""
import json, pathlib, sys
from playwright.sync_api import sync_playwright
html = pathlib.Path(sys.argv[1]).read_bytes()
out = pathlib.Path(sys.argv[2]); out.mkdir(exist_ok=True)
tmp = pathlib.Path(sys.argv[3]) if len(sys.argv) > 3 else None
errs = []
PROJET = """() => {
  Object.assign(site, { parcel: [[0, 0], [62, 0], [62, 44], [0, 44]], buildings: [], exclusions: [], landscapes: [], basins: [], entries: [{ edge: 3, t: 0.75 }] });
  choisirType('silo'); params.silo_niveaux = 3; params.silo_rampes = 'demi'; syncParamsUI(); solve(false); commit(); fit(false);
}"""
ETAT = "(() => ({ places: layout.metrics.stalls, z: ouv().moities.map((m) => m.z), texte: document.querySelector('#s-niveaux').textContent }))()"
with sync_playwright() as p:
    b = p.chromium.launch(executable_path="/usr/bin/google-chrome", args=["--no-sandbox", "--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    for name, vp in [("pc", {"width": 1440, "height": 900}), ("ipad", {"width": 1366, "height": 1024}), ("iphone", {"width": 390, "height": 844})]:
        ctx = b.new_context(viewport=vp, has_touch=name != "pc")
        ctx.route("http://parkimo.localhost/", lambda r: r.fulfill(status=200, content_type="text/html; charset=utf-8", body=html))
        ctx.route("https://data.geopf.fr/**", lambda r: r.abort())
        if tmp: ctx.route("https://cdn.jsdelivr.net/npm/three@0.187.0/**", lambda r: r.fulfill(path=str(tmp / r.request.url.split("three@0.187.0/")[1]), content_type="text/javascript", headers={"access-control-allow-origin": "*"}))
        pg = ctx.new_page(); pg.on("pageerror", lambda e: errs.append(f"[{name}] {e}"))
        pg.goto("http://parkimo.localhost/"); pg.wait_for_function("typeof layout !== 'undefined' && !document.querySelector('#boot')", timeout=30000)
        pg.evaluate(PROJET); pg.wait_for_timeout(600); s = pg.evaluate(ETAT); print(name, json.dumps(s, ensure_ascii=False))
        assert s["z"] == [0, 1.45] and "à 1,45 m l'un de l'autre" in s["texte"], s
        # Ce que le plan écrit au milieu de chaque demi-plateau, au rez puis au dernier niveau.
        cotes = """(niv) => { NIV = niv; const l = [], f = ctx.fillText; ctx.fillText = function (t, ...r) { l.push(t); return f.call(this, t, ...r); }; redraw(); return new Promise((ok) => setTimeout(() => { ctx.fillText = f; ok(l.filter((t) => /^[+-]?\\d+,\\d\\d$/.test(t))); }, 200)); }"""
        assert pg.evaluate(cotes, "rdc")[:2] == ["0,00", "+1,45"] and pg.evaluate(cotes, "dernier")[:2] == ["+5,80", "+7,25"]
        # La première demi-rampe sert aussi au dernier niveau.
        assert pg.evaluate("nivGirations().map((g) => g.cle).join()") == "GI/1/M,GI/1/D"
        pg.evaluate("NIV = 'rdc'; updateNiv(); redraw()"); pg.wait_for_timeout(300); pg.screenshot(path=str(out / f"{name}-demi-plan.png"))
        pg.evaluate("params.silo_inverse = true; syncParamsUI(); solve(false); commit()"); pg.wait_for_timeout(300); t = pg.evaluate(ETAT)
        assert t["z"] == [-1.45, 0] and t["places"] == s["places"], t
        x = json.dumps(pg.evaluate("buildXls()"), ensure_ascii=False)
        assert "Demi-plateau haut" in x and "Demi-plateau bas, au rez" in x and "NaN" not in x and "undefined" not in x
        if tmp:
            pg.click("#b-3d"); pg.wait_for_function("vue3 && vue3.S && vue3.parc.children.length", timeout=60000); pg.wait_for_timeout(1200)
            assert pg.evaluate("vue3.S.rampes.map((r) => r.axe[0][2])") == [-1.45, 0, 1.45, 2.9, 4.35]
            pg.screenshot(path=str(out / f"{name}-demi-3d.png"))
        ctx.close()
    b.close()
print("erreurs :", errs); sys.exit(bool(errs))
