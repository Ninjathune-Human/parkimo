"""Essai de la rampe latérale : choisie sur une parcelle étroite, girations, sens inversé, enterré, 3D, tableur.
Usage : essai_laterale.py page.html captures [dossier de three]"""
import json, pathlib, sys
from playwright.sync_api import sync_playwright
html = pathlib.Path(sys.argv[1]).read_bytes()
out = pathlib.Path(sys.argv[2]); out.mkdir(exist_ok=True)
tmp = pathlib.Path(sys.argv[3]) if len(sys.argv) > 3 else None
errs = []
PROJET = """() => {
  Object.assign(site, { parcel: [[0, 0], [50, 0], [50, 30], [0, 30]], setbacks: [1, 1, 1, 1], buildings: [], exclusions: [], landscapes: [], basins: [], entries: [{ edge: 0, t: 0.1 }] });
  choisirType('silo'); params.silo_niveaux = 3; params.silo_rampes = 'laterale'; syncParamsUI(); solve(false); commit(); fit(false);
}"""
ETAT = "(() => { const o = ouv(), m = (q) => q.reduce((s, p) => s + p[1], 0) / q.length; return { imp: o.implantation, places: layout.metrics.stalls, niveau: [o.places_rdc, o.places_niveau, o.places_dernier], conflits: o.girations.flatMap((g) => g.conflits), cote: Math.sign(m(o.rampes[0].q) - m(o.dalle)) }; })()"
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
        assert s["imp"] == "laterale" and not s["conflits"] and len(set(s["niveau"])) == 1, s
        assert pg.evaluate("document.querySelector('#ra-sel').selectedOptions[0].textContent") == "Latérale"
        # Le plan nomme une rampe, pas une montée ; les girations du bas au rez, du haut au dernier.
        textes = """(niv) => { NIV = niv; const l = [], f = ctx.fillText; ctx.fillText = function (t, ...r) { l.push(t); return f.call(this, t, ...r); }; redraw(); return new Promise((ok) => setTimeout(() => { ctx.fillText = f; ok(l.join('|')); }, 200)); }"""
        t = pg.evaluate(textes, "rdc"); assert ("Rampe 18" in t or name == "iphone") and "Montée" not in t, t
        assert pg.evaluate("[['rdc','GI/1/ME,GI/1/DS'],['dernier','GI/1/MS,GI/1/DE']].every(([n, g]) => { NIV = n; return nivGirations().map((x) => x.cle).join() === g; })")
        pg.evaluate("NIV = 'courant'; VIS.girations = true; updateNiv(); redraw()"); pg.wait_for_timeout(300); pg.screenshot(path=str(out / f"{name}-laterale-plan.png"))
        x = json.dumps(pg.evaluate("buildXls()"), ensure_ascii=False)
        assert "Rampe à double sens" in x and "Latérale" in x and "NaN" not in x and "undefined" not in x
        pg.evaluate("params.silo_inverse = true; syncParamsUI(); solve(false); commit()"); pg.wait_for_timeout(300); u = pg.evaluate(ETAT)
        assert u["cote"] == -s["cote"] and u["places"] == s["places"], u
        if tmp:
            pg.click("#b-3d"); pg.wait_for_function("vue3 && vue3.S && vue3.parc.children.length", timeout=60000); pg.wait_for_timeout(1200)
            assert pg.evaluate("vue3.S.rampes.map((r) => [r.axe[0][2], r.axe[1][2]].join()).join(' ')") == "0,2.9 2.9,5.8"
            pg.screenshot(path=str(out / f"{name}-laterale-3d.png"))
            pg.evaluate("document.querySelector('#b-plan') ? document.querySelector('#b-plan').click() : null")
        # Un parc enterré ne la propose pas : la liste revient en automatique.
        assert pg.evaluate("params.silo_enterre = true; syncParamsUI(); solve(false); commit(); [...document.querySelectorAll('#ra-sel option')].find((o) => o.value === 'laterale').hidden || document.querySelector('#ra-sel option[value=laterale]').disabled || ouv().implantation !== 'laterale'")
        ctx.close()
    b.close()
print("erreurs :", errs); sys.exit(bool(errs))
