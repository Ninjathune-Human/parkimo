// ============================================================================
// Niveaux du parc en ouvrage ou en pente : le plan montre un niveau à la fois, parmi les dispositions distinctes
// (les étages intermédiaires sont identiques) ; un parc enterré a aussi sa surface.
// Réglage d'affichage, hors projet.
// ============================================================================
let NIV = ""; // aucun choix
// Niveaux distincts, du plus haut au plus bas ; vide pour un parc de surface ou d'un seul niveau.
function nivListe() {
  const q = layout && !layout.error && layout.pente;
  const tous = EN3D ? [{ id: "eclate", nom: "Éclaté", places: layout && layout.metrics ? layout.metrics.stalls : 0 }] : [];
  if (q) return q.niveaux.length < 2 ? [] : tous.concat(q.niveaux.map((n, i) => ({ id: i ? "rdc" : "dernier", nom: n.nom, places: n.places[1] - n.places[0] })));
  const o = layout && !layout.error && layout.ouvrage;
  return !o || o.etages.length < 2 ? [] : tous.concat(o.etages);
}
// Niveau par lequel on entre dans un silo : le rez, ou celui d'une passerelle.
const nivEntree = (o) => { const k = o.arrivee ? o.arrivee.niveau : 0; return o.etages.find((x) => x.id !== "surface" && x.de <= k && k <= x.a); };
const auNiveauEntree = () => { const e = nivEntree(layout.ouvrage); return !!e && e.id === nivActif(); };
// À défaut de choix, celui où l'on entre : le haut d'un parc enterré, le bas d'un silo ou l'étage de sa passerelle.
function nivActif() {
  const L = nivListe(), o = layout && !layout.error && layout.ouvrage;
  if (L.length) return (L.find((x) => x.id === NIV) || (o && L.find((x) => x === (o.enterre ? o.etages.find((y) => y.id === "dernier") : nivEntree(o)))) || L[L.length - 1]).id;
  return o ? "rdc" : "courant";
}
const etage = () => layout.ouvrage.etages.find((x) => x.id === nivActif()) || { id: "eclate", seules: [], retirees: [], bas: true, haut: true };
// Point dans un rectangle, à `d` mètres près.
function dansBande([a, b, , c], x, y, d) { const l = Math.hypot(b[0] - a[0], b[1] - a[1]), m = Math.hypot(c[0] - a[0], c[1] - a[1]), u = ((x - a[0]) * (b[0] - a[0]) + (y - a[1]) * (b[1] - a[1])) / l, v = ((x - a[0]) * (c[0] - a[0]) + (y - a[1]) * (c[1] - a[1])) / m; return u > -d && u < l + d && v > -d && v < m + d; }
const enSurface = () => !!(layout && !layout.error && layout.ouvrage && layout.ouvrage.enterre) && nivActif() === "surface";
// Places du niveau affiché : celles de l'étage courant, sans celles qu'il n'a pas, puis les siennes.
let nivCache = { layout: null, a: "", v: null };
function nivStalls() {
  if (!layout.ouvrage && !layout.pente) return layout.stalls;
  const a = nivActif();
  if (nivCache.layout === layout && nivCache.a === a) return nivCache.v;
  if (layout.pente) { nivCache = { layout, a, v: a === "rdc" ? layout.stalls.slice(...penteNiveau().places) : penteVues() }; return nivCache.v; }
  const x = etage(), hors = new Set(x.retirees);
  const v = a === "surface" ? [] : a === "courant" ? layout.stalls : (hors.size ? layout.stalls.filter((_, i) => !hors.has(i)) : layout.stalls).concat(x.seules.map((q) => ({ q, k: 0, e: false })));
  nivCache = { layout, a, v };
  return v;
}
// Épures de giration du niveau affiché : aux bas des rampes qui en partent, aux hauts de celles qui y arrivent. La première
// demi-rampe relie les deux moitiés d'un même niveau : elle sert aussi au dernier.
function nivGirations() { const x = etage(), o = layout.ouvrage; return o.girations.filter((g) => (g.bas ? x.bas || (o.demi_niveaux && g.cle.startsWith("GI/1/")) : x.haut)); }
// Rez payant : voies fléchées, îlots, barrières, bornes et local d'accueil.
function drawControle(c) {
  const mid = (a, b) => toS([(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]);
  ctx.fillStyle = C.asphalt; ctx.beginPath(); for (const v of c.voies) pathPoly(v.q); ctx.fill();
  // Sens de chaque voie : du dehors vers le dedans pour une entrée, deux pointes pour une voie réversible.
  ctx.strokeStyle = ctx.fillStyle = C.stripe; ctx.lineWidth = Math.max(1, 0.14 * view.s); ctx.lineCap = "round";
  const pointe = (p, d, h) => { const n = [-d[1], d[0]]; ctx.beginPath(); ctx.moveTo(p[0] + d[0] * h, p[1] + d[1] * h); ctx.lineTo(p[0] + n[0] * h * 0.55, p[1] + n[1] * h * 0.55); ctx.lineTo(p[0] - n[0] * h * 0.55, p[1] - n[1] * h * 0.55); ctx.closePath(); ctx.fill(); };
  for (const v of c.voies) {
    const f = mid(v.q[0], v.q[1]), g = mid(v.q[2], v.q[3]), L = Math.hypot(g[0] - f[0], g[1] - f[1]), d = [(g[0] - f[0]) / L, (g[1] - f[1]) / L], h = 0.55 * view.s;
    const a = [f[0] + d[0] * L * 0.3, f[1] + d[1] * L * 0.3], b = [f[0] + d[0] * L * 0.7, f[1] + d[1] * L * 0.7];
    ctx.beginPath(); ctx.moveTo(a[0], a[1]); ctx.lineTo(b[0], b[1]); ctx.stroke();
    if (v.sens !== "sortie") pointe(b, d, h);
    if (v.sens !== "entree") pointe(a, [-d[0], -d[1]], h);
  }
  ctx.fillStyle = C.stripe; ctx.globalAlpha = 0.85; ctx.beginPath(); for (const q of c.ilots) pathPoly(q); ctx.fill(); ctx.globalAlpha = 1;
  ctx.strokeStyle = C.bad; ctx.lineWidth = Math.max(1.5, 0.16 * view.s); ctx.lineCap = "butt"; ctx.beginPath();
  for (const s of c.barrieres) { const a = toS(s[0]), b = toS(s[1]); ctx.moveTo(a[0], a[1]); ctx.lineTo(b[0], b[1]); }
  ctx.stroke();
  ctx.fillStyle = C.accent; const r = Math.max(1.5, 0.2 * view.s);
  for (const p of c.bornes) { const s = toS(p); ctx.fillRect(s[0] - r, s[1] - r, 2 * r, 2 * r); }
  if (c.local) {
    ctx.fillStyle = C["building-edge"]; ctx.beginPath(); pathPoly(c.local.q); ctx.fill();
    ctx.fillStyle = C.building; ctx.beginPath(); pathPoly(c.local.interieur); ctx.fill();
    if (view.s > 3) {
      const q = c.local.q, m = toS([(q[0][0] + q[2][0]) / 2, (q[0][1] + q[2][1]) / 2]);
      const FONT = getComputedStyle(document.body).fontFamily;
      ctx.fillStyle = C["building-label"]; ctx.textAlign = "center"; ctx.textBaseline = "middle";
      ctx.font = `600 ${Math.min(13, 0.9 * view.s)}px ${FONT}`; ctx.fillText("Accueil", m[0], m[1] - 0.6 * view.s);
      ctx.font = `400 ${Math.min(11, 0.75 * view.s)}px ${FONT}`; ctx.fillText(fmt1(c.local.surface) + " m²", m[0], m[1] + 0.6 * view.s);
    }
  }
}
function updateNiv() {
  const L = nivListe(), a = nivActif(), el = $("#niv");
  el.hidden = !L.length;
  el.replaceChildren(...L.map((x) => {
    const b = document.createElement("button"), nom = document.createElement("span"), n = document.createElement("small");
    b.type = "button"; b.dataset.n = x.id; b.setAttribute("role", "radio"); b.setAttribute("aria-checked", String(x.id === a));
    b.setAttribute("aria-label", x.id === "surface" ? x.nom : `${x.nom}, ${x.places} places`); nom.textContent = x.nom; n.textContent = x.id === "surface" ? "" : x.places;
    b.append(nom, n); return b;
  }));
}
$("#niv").addEventListener("click", (ev) => {
  const b = ev.target.closest("button[data-n]"); if (!b) return;
  NIV = b.dataset.n; updateNiv(); redraw();
});
