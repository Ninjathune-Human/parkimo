// ============================================================================
// Relief : altitudes du terrain lues à l'IGN, courbes de niveau, places trop en pente.
// Les calculs sont dans le moteur (src/relief.rs).
// ============================================================================
// Modèles de terrain, du plus fin au plus couvrant : nom, couche, niveau de sa grille (pixel de 360° / 256 / 2^niveau).
const RELIEFS = [
  ["LiDAR HD", "IGNF_LIDAR-HD_MNT_ELEVATION.ELEVATIONGRIDCOVERAGE.WGS84G", 17],
  ["RGE ALTI", "ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES", 15],
];
// Grille d'altitudes d'une emprise ({ mrect, O, k }) dans son repère local, ou null là où l'IGN n'en a pas.
async function readRelief({ mrect, O, k }) {
  const [lon0, lat0] = fromMerc(mrect.x0, mrect.y0), [lon1, lat1] = fromMerc(mrect.x1, mrect.y1);
  const local = (lon, lat) => { const [x, y] = toMerc(lon, lat); return [(x - O[0]) * k, (y - O[1]) * k]; };
  let best = null;
  for (const [source, layer, level] of RELIEFS) {
    // Un nœud par pixel de la grille du service : demandée ailleurs, elle rend des marches d'escalier. 1 024 par côté au plus.
    let d = 360 / 256 / 2 ** level; while (Math.max(lon1 - lon0, lat1 - lat0) / d > 1024) d *= 2;
    const i0 = Math.floor((lon0 + 180) / d), i1 = Math.ceil((lon1 + 180) / d), j0 = Math.floor((90 - lat1) / d), j1 = Math.ceil((90 - lat0) / d), nx = i1 - i0, ny = j1 - j0;
    const r = await fetch(GEO.wms + "?" + new URLSearchParams({ SERVICE: "WMS", VERSION: "1.3.0", REQUEST: "GetMap", LAYERS: layer, STYLES: "", CRS: "EPSG:4326", BBOX: [90 - j1 * d, i0 * d - 180, 90 - j0 * d, i1 * d - 180].join(), WIDTH: nx, HEIGHT: ny, FORMAT: "image/x-bil;bits=32" }));
    if (!r.ok) throw new Error("relief : HTTP " + r.status);
    const alt = new Float32Array(await r.arrayBuffer()), known = alt.filter((a) => a > -500), part = known.length / alt.length;
    // Le second modèle, moins fin, ne sert que s'il couvre nettement mieux l'emprise.
    if (known.length && part > (best ? best.part + 0.1 : 0)) {
      const base = Math.floor(known.reduce((m, a) => Math.min(m, a)));
      const o = local((i0 + 0.5) * d - 180, 90 - (j1 - 0.5) * d), e = local((i1 - 0.5) * d - 180, 90 - (j0 + 0.5) * d);
      // Centimètres au-dessus de la base, du sud au nord (l'image va du nord au sud) ; −1 : pas de donnée.
      const z = Array.from(alt, (_, n) => { const a = alt[(ny - 1 - Math.floor(n / nx)) * nx + n % nx]; return a > -500 ? Math.round((a - base) * 100) : -1; });
      best = { part, relief: { source, o, pas: [(e[0] - o[0]) / (nx - 1), (e[1] - o[1]) / (ny - 1)], nx, base, z } };
    }
    if (part > 0.9) break;
  }
  return best && best.relief;
}
// Fond enregistré sans son relief (import d'une version antérieure, ou service en panne ce jour-là) : lu au démarrage.
async function loadRelief() {
  const b = basemap;
  try { b.relief = await readRelief(b); } catch (e) { return; }
  if (b !== basemap) return;
  computeContours(); saveBasemap(); updateLayersUI(); solve(false);
}
function computeContours() {
  if (!basemap || !Engine.ex) return;
  const out = basemap.relief ? Engine.call("courbes_json", basemap.relief) : null;
  basemap.contours = out && !out.error && out.courbes.length ? out : null;
}
// Relief utile au calcul : les nœuds de la parcelle, et `marge` mètres autour.
function parcelRelief(marge = 0) {
  const r = baseShown() && basemap.relief;
  if (!r || site.parcel.length < 3) return null;
  const P = outline(), range = (c, n) => { const v = P.map((p) => (p[c] - r.o[c]) / r.pas[c]); const m = marge / r.pas[c]; return [Math.max(0, Math.floor(Math.min(...v) - m) - 1), Math.min(n, Math.ceil(Math.max(...v) + m) + 2)]; };
  const [i0, i1] = range(0, r.nx), [j0, j1] = range(1, r.z.length / r.nx), z = [];
  if (i1 <= i0 || j1 <= j0) return null;
  for (let j = j0; j < j1; j++) z.push(...r.z.slice(j * r.nx + i0, j * r.nx + i1));
  return { ...r, o: [r.o[0] + i0 * r.pas[0], r.o[1] + j0 * r.pas[1]], nx: i1 - i0, z };
}

// Bilan : pente du terrain naturel.
function updateRelief() {
  const p = layout && layout.pentes;
  $("#r-pente").hidden = !p; if (!p) return;
  $("#s-pente").textContent = `${fmt1(p.moyenne)} %`; $("#r-pente").title = `Terrain naturel de ${fmt1(p.min)} à ${fmt1(p.max)} m NGF (${basemap.relief.source} de l'IGN)`;
}

// Plate-forme : calage, cote, pente, terre à déplacer et à retenir, écart avec la voie.
const pour100 = (x) => fmt1(100 * x).replace(/,0$/, "");
const nivPlateforme = (p) => p.niveaux || [p]; // du plus haut au plus bas
const NOMS_NIVEAUX = [["Cote"], ["Niveau haut", "Niveau bas"], ["Niveau haut", "Niveau milieu", "Niveau bas"]];
const enListe = (l) => (l.length > 1 ? `${l.slice(0, -1).join(", ")} et ${l[l.length - 1]}` : l[0]);
function updatePlateforme() {
  const p = plateforme(), m = (x) => `${m2c(x)} m`; $("#pn-field").hidden = $("#cal-field").hidden = !p; for (const r of document.querySelectorAll(".row.pf")) r.hidden = !p;
  const N = p ? nivPlateforme(p) : [{}], L = (p && p.liaisons) || [];
  ["pf_cote", "pf_cote2", "pf_cote3"].forEach((k, i) => { const c = $("#p-" + k), f = c.closest(".field"); f.hidden = i >= N.length; if (i >= N.length) return; f.querySelector("label").textContent = NOMS_NIVEAUX[N.length - 1][i]; if (p && params.pf_calage !== "imposee") c.value = m2c(N[i].cote); else if (p) c.placeholder = `Auto, ${m2c(N[i].cote)}`; });
  if (!p) return;
  $("#r-tient").hidden = ouv() || params.pf_niveaux === N.length; $("#r-entre").hidden = !L.length;
  if (L.length) { $("#s-entre").textContent = enListe(L.map((l) => m(l.hauteur))); $("#s-parniveau").textContent = enListe(N.map((n) => fmtInt(n.places))); }
  $("#s-parniveau").parentElement.hidden = !L.length;
  const R = L.filter((l) => l.rampe).map((l) => l.rampe), A = p.acces, sur = (r, l) => `${pour100(r.pente)} % sur ${fmt1(l).replace(/,0$/, "")} m`;
  $("#s-rampesurface").parentElement.hidden = !L.length; $("#s-rampesurface").textContent = R.length ? enListe(R.map((r) => sur(r, r.longueur))) : "Aucune, chaque niveau a son entrée";
  $("#s-accessurface").parentElement.hidden = !A; if (A) $("#s-accessurface").textContent = `${sur(A, A.l)}, mur de ${m(A.hauteur)}`; $("#r-accestient").hidden = !(params.pf_acces && sansAcces());
  for (const b of $("#cal-seg").children) { b.setAttribute("aria-pressed", String(b.dataset.c === params.pf_calage)); b.disabled = b.dataset.c === "entree" && !p.entrees.length; }
  if (params.pf_calage !== "imposee") $("#p-pf_cote").value = m2c(p.cote);
  $("#p-pf_pente").placeholder = `Auto, ${pour100(p.pente)}`; $("#s-altitudes").parentElement.hidden = !p.pente; $("#s-altitudes").textContent = `${m2c(p.bas)} à ${m2c(p.haut)} m`;
  const e = p.entrees.map((x, i) => (A && !i ? { ...x, ecart: A.axe[A.axe.length - 1][2] - A.axe[0][2] } : x)).sort((a, b) => Math.abs(b.ecart) - b.rattrapable - Math.abs(a.ecart) + a.rattrapable)[0];
  $("#s-voie").parentElement.hidden = !e; if (e) $("#s-voie").textContent = Math.abs(e.ecart) < 0.005 ? "Au même niveau" : `${m(Math.abs(e.ecart))} plus ${e.ecart > 0 ? "bas" : "haut"}`;
  $("#s-deblai").textContent = `${fmtInt(p.deblai)} m³`; $("#s-remblai").textContent = `${fmtInt(p.remblai)} m³`;
  const h = ouv() && ouv().arrivee; $("#s-remblai").parentElement.hidden = !!h; $("#s-passerelle").parentElement.hidden = $("#s-vide").parentElement.hidden = !h;
  $("#s-retenue").textContent = h ? `${fmt1(p.amont)} m contre les façades` : `${fmt1(p.amont)} m en amont, ${fmt1(p.aval)} m en aval`;
  if (h) { $("#s-passerelle").textContent = `${h.pente < 0.0005 ? "À plat" : `${pour100(h.pente)} %`} sur ${fmt1(h.longueur)} m`; $("#s-vide").textContent = `${fmt1(h.aval)} m au plus`; }
  if (layout.pentes) $("#trop-field").hidden = !layout.pentes.hors.length;
}
// Sur le plan : sa cote, et sa pente vers le bas. En demi-niveaux, la cote de chaque demi-plateau, comptée depuis la voie sans relief.
function drawPlateforme() {
  const D = nivActif() === "surface" ? null : ouv() && ouv().moities, p = plateforme() || (D && { cote: 0, montee: [0, 0] }); if (!p || view.s < 2) return; const font = getComputedStyle(document.body).fontFamily;
  const tracer = (f) => { ctx.beginPath(); f(); ctx.strokeStyle = C["cad-halo"]; ctx.lineWidth = 4; ctx.stroke(); ctx.strokeStyle = C.label; ctx.lineWidth = 1.4; ctx.stroke(); };
  const ecrire = (t, a, b) => { ctx.strokeStyle = C["cad-halo"]; ctx.lineWidth = 3; ctx.strokeText(t, a, b); ctx.fillStyle = C.label; ctx.fillText(t, a, b); };
  // Posé sur la pente, un silo montre l'altitude du niveau affiché.
  const h = D || (ouv() && ouv().arrivee) ? (etage().de || 0) * ouv().hauteur_etage : 0, signe = (z) => (z > 0.005 ? "+" : "") + m2c(z);
  for (const n of D ? D.map(({ q, z }) => ({ repere: [0, 1].map((i) => (q[0][i] + q[2][i]) / 2), cote: p.cote + z })) : nivPlateforme(p)) {
  const [x, y] = toS(n.repere);
  ctx.save(); ctx.lineCap = ctx.lineJoin = "round"; ctx.font = `600 11px ${font}`; ctx.textAlign = "center"; ctx.textBaseline = "alphabetic";
  tracer(() => { ctx.arc(x, y, 4, 0, 2 * Math.PI); ctx.moveTo(x - 8, y); ctx.lineTo(x + 8, y); ctx.moveTo(x, y - 8); ctx.lineTo(x, y + 8); });
  if (p.pente) {
    ctx.save(); ctx.translate(x, y); const a = Math.atan2(p.montee[1], -p.montee[0]); ctx.rotate(a);
    tracer(() => { ctx.moveTo(14, 0); ctx.lineTo(58, 0); ctx.moveTo(51, -5); ctx.lineTo(58, 0); ctx.lineTo(51, 5); });
    ctx.translate(36, 0); ctx.rotate(lisible(a) - a); ecrire(`${pour100(p.pente)} %`, 0, -6); ctx.restore();
  }
  ecrire((plateforme() ? m2c : signe)(n.cote + h), x, y + (p.montee[1] < 0 ? 20 : -12)); ctx.restore(); // du côté opposé à la flèche
  }
}
// Première entrée que rien ne relie à la voie : l'écart dépasse ce que l'accès rattrape.
const sansAcces = () => { const p = plateforme(), e = !ouv() && p && !p.acces && p.entrees[0]; return !!e && Math.abs(e.ecart) > e.rattrapable; };
// Entre deux niveaux et depuis la voie : les rampes, puis les murs, à leur épaisseur.
function rampesSurface() {
  const p = plateforme(), A = p && p.acces, R = ((p && p.liaisons) || []).filter((l) => l.rampe).map((l) => ({ contour: l.rampe.q, axe: l.rampe.axe, forme: "droite", pente: l.rampe.pente }));
  return A ? [...R, { contour: bordsAcces(A, A.demi), axe: A.axe, forme: "droite", pente: A.pente, montee: A.axe[A.axe.length - 1][2] > A.axe[0][2] }] : R;
}
const bordsAcces = (a, large) => { const b = (i, y) => [a.axe[i][0] - a.dir[i][1] * y, a.axe[i][1] + a.dir[i][0] * y], I = a.axe.map((_, i) => i); return [...I.map((i) => b(i, large[i][0])), ...I.reverse().map((i) => b(i, -large[i][1]))]; };
const mursSurface = (p) => (p ? [...(p.liaisons || []).flatMap((l) => l.murs), ...(p.acces ? p.acces.murs : [])] : []);
function drawMurs() {
  const murs = mursSurface(plateforme()); if (!murs.length) return;
  ctx.save(); ctx.beginPath(); for (const M of murs) M.forEach((q, i) => (i ? ctx.lineTo(...toS(q)) : ctx.moveTo(...toS(q))));
  ctx.lineCap = "butt"; ctx.strokeStyle = C.building; ctx.lineWidth = Math.max(2.5, 0.3 * view.s); ctx.stroke(); ctx.restore();
}
// Hauteur sur la rampe d'accès, ou sur ce qui la suit jusqu'à la limite ; null ailleurs. `m` choisit le tronçon.
function surAcces(p, x, y, m) {
  const { axe: A, dir: D, demi, sol } = p.acces, n = A.length - 1, mur = (i, k) => demi[i][k] + 0.15, large = (i, k) => sol[i][k] > demi[i][k] + 0.31;
  const fond = (i, k) => { const e = (large(i, k) ? sol[i][k] : mur(i, k)) * (k ? -1 : 1); return [A[i][0] - D[i][1] * e, A[i][1] + D[i][0] * e]; };
  const sur = (i, [a, b]) => { // entre les deux travers du tronçon, qui ne sont pas parallèles dans une courbe
    const u = (a - A[i - 1][0]) * D[i - 1][0] + (b - A[i - 1][1]) * D[i - 1][1], v = (A[i][0] - a) * D[i][0] + (A[i][1] - b) * D[i][1], t = Math.max(0, Math.min(1, u / Math.max(1e-9, u + v)));
    const o = [0, 1, 2].map((k) => A[i - 1][k] + (A[i][k] - A[i - 1][k]) * t), dx = a - o[0], dy = b - o[1]; return { u, v, t, o, dx, dy, e: D[i][0] * dy - D[i][1] * dx };
  };
  // Jusqu'au milieu du mur, puis, là où la limite est proche, jusqu'à elle.
  const dedans = (i, r, q) => {
    const k = r.e > 0 ? 0 : 1; if (Math.abs(r.e) <= mur(i - 1, k) + (mur(i, k) - mur(i - 1, k)) * r.t + 0.01) return true; if (!large(i - 1, k) && !large(i, k)) return false;
    const [a, b] = [fond(i - 1, k), fond(i, k)], l = Math.hypot(b[0] - a[0], b[1] - a[1]); return ((b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])) / l * (k ? 1 : -1) > -0.01;
  };
  let rang = 0, mieux = Infinity; const q = m || [x, y];
  for (let i = 1; i <= n; i++) { const r = sur(i, q), e = Math.abs(r.e); if (r.u > -0.005 && r.v > -0.005 && e < mieux && dedans(i, r, q)) { rang = i; mieux = e; } }
  if (!rang) return null; const r = sur(rang, [x, y]); return r.o[2] + (p.montee[0] * r.dx + p.montee[1] * r.dy) * (rang - 1 + r.t) / n;
}
// Hauteur du sol fini en un point : celle de son niveau, ou d'une rampe. `m` : un point du même niveau, quand le premier est sur une limite.
function solFini(p, x, y, m) {
  const acces = p.acces ? surAcces(p, x, y, m) : null; if (acces !== null) return acces;
  const plan = (n) => n.cote + (x - n.repere[0]) * p.montee[0] + (y - n.repere[1]) * p.montee[1]; if (!p.liaisons) return plan(p);
  const vers = (d, l, [a, b]) => (a - l.o[0]) * d[0] + (b - l.o[1]) * d[1]; let k = 0;
  for (const l of p.liaisons) {
    const q = m || [x, y], s = vers(l.sens, l, q), h = vers(l.amont, l, q);
    if (l.rampe && Math.abs(h) < l.ecart - 0.14 && Math.abs(s) < l.l / 2 + 0.01) { const A = l.rampe.axe, u = Math.max(0, Math.min(1, vers(l.sens, l, [x, y]) / l.l + 0.5)) * (A.length - 1), i = Math.min(A.length - 2, Math.floor(u)); return A[i][2] + (A[i + 1][2] - A[i][2]) * (u - i) + (p.montee[0] * l.amont[0] + p.montee[1] * l.amont[1]) * vers(l.amont, l, [x, y]); }
    if (h <= (s < 0 ? -l.ecart : l.ecart)) k++;
  }
  return plan(p.niveaux[k]);
}

// Places trop en pente : liseré intérieur et teinte légère, la couleur de la place reste lisible.
function drawSteep() {
  if (!layout.pentes || !layout.pentes.hors.length) return;
  ctx.save(); ctx.beginPath(); for (const i of layout.pentes.hors) pathPoly(layout.stalls[i].q); ctx.clip();
  ctx.fillStyle = ctx.strokeStyle = C.bad; ctx.globalAlpha = 0.28; ctx.fill(); ctx.globalAlpha = 1; ctx.lineWidth = Math.min(6, 0.6 * view.s); ctx.stroke();
  ctx.restore();
}
let contourPaths = null; // courbes tracées une fois pour toutes dans le repère du plan
// Les courbes laissent lire le nom des communes.
function drawContours() {
  ctx.save(); ctx.beginPath(); ctx.rect(0, 0, W, H); for (const n of nomsPoses) ctx.rect(n.s[0] - n.l / 2 - 5, n.s[1] - 10, n.l + 10, 20);
  ctx.clip("evenodd"); tracerCourbes(); ctx.restore();
}
function tracerCourbes() {
  const c = baseShown() && VIS.courbes && basemap.contours;
  if (!c) return;
  if (!contourPaths || contourPaths.of !== c) {
    contourPaths = { of: c, fine: new Path2D(), index: new Path2D() };
    for (const k of c.courbes) { const t = k.m ? contourPaths.index : contourPaths.fine; k.p.forEach((p, i) => (i ? t.lineTo(...p) : t.moveTo(...p))); if (k.f) t.closePath(); }
  }
  // Trop serrées à l'écran, les courbes fines s'effacent d'abord, puis les maîtresses.
  const gap = c.espacement * view.s, wide = gap * c.maitresse / c.equidistance;
  planTransform(ctx, DPR, view.s, view.ox, view.oy); ctx.lineJoin = "round";
  for (const [path, shown, w] of [[contourPaths.fine, gap > 5, 0.8], [contourPaths.index, wide > 5, 1.5]]) if (shown) {
    ctx.globalAlpha = 0.5; ctx.strokeStyle = C["cad-halo"]; ctx.lineWidth = (w + 1.8) / view.s; ctx.stroke(path);
    ctx.globalAlpha = 1; ctx.strokeStyle = C.courbe; ctx.lineWidth = w / view.s; ctx.stroke(path);
  }
  ctx.setTransform(DPR, 0, 0, DPR, 0, 0);
  if (wide > 16) drawAltitudes(c);
}
// Altitude des courbes maîtresses, couchée sur la courbe, tous les 280 pixels, à l'écart des numéros de parcelle.
function drawAltitudes(c) {
  const placed = VIS.numeros && VIS.parcelles ? basemap.layers.parcelles.map((f) => toS(f.lp)) : [];
  ctx.font = `600 10px ${getComputedStyle(document.body).fontFamily}`; ctx.textAlign = "center"; ctx.textBaseline = "middle";
  for (const k of c.courbes) {
    if (!k.m) continue;
    const P = k.p.map(toS), S = [0]; if (k.f) P.push(P[0]);
    for (let i = 1; i < P.length; i++) S.push(S[i - 1] + Math.hypot(P[i][0] - P[i - 1][0], P[i][1] - P[i - 1][1]));
    let i = 1; // les abscisses demandées vont croissant
    const at = (s) => { while (i < S.length - 1 && S[i] < s) i++; const t = (s - S[i - 1]) / (S[i] - S[i - 1] || 1); return [P[i - 1][0] + (P[i][0] - P[i - 1][0]) * t, P[i - 1][1] + (P[i][1] - P[i - 1][1]) * t]; };
    for (let s = 60; s < S[S.length - 1] - 30; s += 280) {
      const a = at(s - 13), b = at(s + 13), x = (a[0] + b[0]) / 2, y = (a[1] + b[1]) / 2;
      if (x < 0 || x > W || y < 0 || y > H || placed.some((p) => Math.hypot(p[0] - x, p[1] - y) < 40)) continue;
      placed.push([x, y]);
      let g = Math.atan2(b[1] - a[1], b[0] - a[0]); if (Math.abs(g) > Math.PI / 2) g += Math.PI;
      ctx.save(); ctx.translate(x, y); ctx.rotate(g);
      ctx.lineWidth = 3; ctx.strokeStyle = C["cad-halo"]; ctx.strokeText(fmtInt(k.z), 0, 0); ctx.fillStyle = C.courbe; ctx.fillText(fmtInt(k.z), 0, 0);
      ctx.restore();
    }
  }
}
