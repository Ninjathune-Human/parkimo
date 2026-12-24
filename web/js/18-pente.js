
// ============================================================================
// Parc en pente : route lue à l'IGN, plan par niveau, partis côte à côte et coupe cotée.
// Les calculs sont dans le moteur (src/pente).
// ============================================================================
const typeEtude = () => (params.pente ? "pente" : params.silo ? "silo" : "surface");
// Rectangle de la parcelle, élargi de `m` mètres.
function parcelBox(m) {
  const P = outline(), c = (i) => P.map((p) => p[i]);
  return [Math.min(...c(0)) - m, Math.min(...c(1)) - m, Math.max(...c(0)) + m, Math.max(...c(1)) + m];
}
function penteInput() {
  const p = params, [x0, y0, x1, y1] = parcelBox(60), base = baseShown() ? basemap : null, abords = base && base.abords;
  const pres = (L) => (L || []).filter((f) => f.bb[0] < x1 && f.bb[2] > x0 && f.bb[1] < y1 && f.bb[3] > y0).flatMap((f) => f.polys.map((q) => ({ nom: cadName(f), contour: q[0] })));
  return {
    actif: true, routes: abords ? abords.routes : [], voisins: pres(base && base.layers.parcelles),
    batis: p.pente_batis === false ? [] : pres(abords ? abords.batis : base && base.layers.bati).map((f) => f.contour),
    places: Math.max(0, Math.round(p.pente_places)), largeur_route: p.pente_route, travee: Math.min(4, Math.max(1, Math.round(p.pente_travee))), portee: p.pente_portee,
    hauteur: Math.max(0, p.pente_hauteur), recul: Math.max(0, p.pente_recul), parti: p.pente_parti === "auto" ? null : p.pente_parti,
  };
}

// Abords de la parcelle lus à la BD TOPO : routes carrossables et bâtiments, mieux calés sur le relief
// que le cadastre. Lus une fois, gardés avec le fond.
let abordsLus = "";
async function loadAbords() {
  if (!params.pente || !baseShown() || site.parcel.length < 3) return;
  const b = basemap, u = parcelBox(80), r = b.abords, essai = u.map(Math.round).join();
  if (abordsLus === essai || (r && r.box[0] <= u[0] && r.box[1] <= u[1] && r.box[2] >= u[2] && r.box[3] >= u[3])) return;
  abordsLus = essai;
  const box = parcelBox(140), geo = (x, y) => fromMerc(x / b.k + b.O[0], y / b.k + b.O[1]), [w, s] = geo(box[0], box[1]), [e, n] = geo(box[2], box[3]);
  const loc = ([lon, lat]) => { const [x, y] = toMerc(lon, lat); return [+((x - b.O[0]) * b.k).toFixed(2), +((y - b.O[1]) * b.k).toFixed(2)]; };
  const lire = async (type) => {
    const q = await fetch(GEO.wfs + "?" + new URLSearchParams({ SERVICE: "WFS", VERSION: "2.0.0", REQUEST: "GetFeature", TYPENAMES: "BDTOPO_V3:" + type, OUTPUTFORMAT: "application/json", COUNT: "1000", BBOX: `${s},${w},${n},${e},urn:ogc:def:crs:EPSG::4326` }));
    if (!q.ok) throw new Error(type + " : HTTP " + q.status);
    return ((await q.json()).features || []).filter((f) => f.geometry);
  };
  try {
    const [routes, batis] = await Promise.all([lire("troncon_de_route"), lire("batiment")]);
    b.abords = {
      box, routes: routes.filter(({ geometry: g, properties: p }) => g.type === "LineString" && p.largeur_de_chaussee >= 2 && p.acces_vehicule_leger !== "Physiquement impossible" && p.position_par_rapport_au_sol === "0").map((f) => ({ axe: f.geometry.coordinates.map(loc), largeur: f.properties.largeur_de_chaussee })),
      batis: batis.map((f) => featureOf(f, loc, [])).filter(Boolean),
    };
  } catch (err) { toast("Routes et bâtiments de l'IGN indisponibles : la route est supposée le long de l'accès"); return; }
  if (b !== basemap) return;
  saveBasemap(); solve(false);
}

// ---------------------------------------------------------------- plan
const penteNiveau = () => layout.pente.niveaux[layout.pente.niveaux.length > 1 && nivActif() === "rdc" ? 1 : 0];
// Places vues du dessus : celles du niveau haut, et celles du niveau bas qui débordent de lui.
function penteVues() {
  const [haut, bas] = layout.pente.niveaux, [o, , , f] = haut.dalle, l = Math.hypot(f[0] - o[0], f[1] - o[1]), v = [(f[0] - o[0]) / l, (f[1] - o[1]) / l];
  const dehors = (q) => ((q[0][0] + q[2][0]) / 2 - o[0]) * v[0] + ((q[0][1] + q[2][1]) / 2 - o[1]) * v[1] > l;
  return layout.stalls.filter((s, i) => i < haut.places[1] || (bas && dehors(s.q)));
}
function drawPente() {
  const p = layout.pente, [haut, bas] = p.niveaux, dessus = penteNiveau() === haut;
  if (VIS.pvoirie) {
    fillPoly(p.elargissement, C.asphalt);
    if (p.rampe) fillPoly(p.rampe.contour, C.asphalt);
  }
  for (const n of dessus ? [bas, haut] : [bas]) {
    if (!n) continue;
    if (VIS.structure) fillPoly(n.dalle, C.slab);
    if (VIS.pvoirie) for (const v of n.voies) fillPoly(v, C.asphalt);
  }
}
function drawPenteDessus() {
  const p = layout.pente, [haut, bas] = p.niveaux, dessus = penteNiveau() === haut, u = view.s;
  const trait = (P, w, dash, color, ferme = true) => { ctx.beginPath(); P.map(toS).forEach((q, i) => (i ? ctx.lineTo(q[0], q[1]) : ctx.moveTo(q[0], q[1]))); if (ferme) ctx.closePath(); ctx.setLineDash(dash); ctx.lineWidth = w; ctx.strokeStyle = color; ctx.stroke(); ctx.setLineDash([]); };
  ctx.lineCap = "butt"; ctx.lineJoin = "round";
  if (VIS.structure) {
    if (bas) trait(bas.dalle, Math.max(1, 0.12 * u), [], C["building-edge"]);
    trait(haut.dalle, dessus ? Math.max(1.5, 0.2 * u) : 1.2, dessus ? [] : [6, 4], C["building-edge"]);
    // Mur sous la route, et poteaux du niveau bas ou sous le plateau.
    trait(haut.dalle.slice(0, 2), Math.max(2, 0.3 * u), [], C["building-edge"], false);
    if (!dessus || !bas) { ctx.fillStyle = C["building-edge"]; const r = Math.max(1.4, 0.2 * u); for (const q of p.poteaux) { const s = toS(q.p); ctx.fillRect(s[0] - r, s[1] - r, 2 * r, 2 * r); } }
  }
  if (VIS.pvoirie && p.rampe) {
    trait(p.rampe.contour, Math.max(1, 0.12 * u), [], C["building-edge"]);
    const A = p.rampe.axe.map(toS), n = A.length, a = A[n - 4], b = A[n - 2], l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1, d = [(b[0] - a[0]) / l, (b[1] - a[1]) / l], h = 0.7 * u;
    trait(p.rampe.axe.slice(2, n - 2), Math.max(1, 0.12 * u), [], C.stripe, false);
    ctx.fillStyle = C.stripe; ctx.beginPath(); ctx.moveTo(b[0] + d[0] * h, b[1] + d[1] * h); ctx.lineTo(b[0] - d[1] * h * 0.6, b[1] + d[0] * h * 0.6); ctx.lineTo(b[0] + d[1] * h * 0.6, b[1] - d[0] * h * 0.6); ctx.fill();
  }
  if (dessus && VIS.places) {
    // Bande de transfert des places adaptées, et entrée des voitures.
    const [a, b, c, d] = p.transfert.map(toS); ctx.save(); ctx.beginPath(); for (const q of [a, b, c, d]) ctx.lineTo(q[0], q[1]); ctx.closePath(); ctx.clip();
    ctx.strokeStyle = C.stripe; ctx.lineWidth = Math.max(0.8, 0.12 * u); ctx.beginPath(); for (let t = -1; t < 1; t += 0.16) { ctx.moveTo(a[0] + (d[0] - a[0]) * t, a[1] + (d[1] - a[1]) * t); ctx.lineTo(b[0] + (d[0] - a[0]) * (t + 0.3), b[1] + (d[1] - a[1]) * (t + 0.3)); } ctx.stroke(); ctx.restore();
    if (p.entree) { const m = toS([(p.entree[0][0] + p.entree[1][0]) / 2, (p.entree[0][1] + p.entree[1][1]) / 2]), [o, , , f] = haut.dalle.map(toS), l = Math.hypot(f[0] - o[0], f[1] - o[1]), v = [(f[0] - o[0]) / l, (f[1] - o[1]) / l], h = 0.8 * u, q = [m[0] + v[0] * 3.4 * u, m[1] + v[1] * 3.4 * u];
      ctx.strokeStyle = ctx.fillStyle = C.stripe; ctx.lineWidth = Math.max(1, 0.18 * u); ctx.beginPath(); ctx.moveTo(m[0] + v[0] * 0.6 * u, m[1] + v[1] * 0.6 * u); ctx.lineTo(q[0], q[1]); ctx.stroke(); ctx.beginPath(); ctx.moveTo(q[0] + v[0] * h, q[1] + v[1] * h); ctx.lineTo(q[0] - v[1] * h * 0.6, q[1] + v[0] * h * 0.6); ctx.lineTo(q[0] + v[1] * h * 0.6, q[1] - v[0] * h * 0.6); ctx.fill(); }
  }
  if (p.escalier && VIS.noyaux) {
    // Marches en travers de la volée.
    fillPoly(p.escalier, C.slab); trait(p.escalier, Math.max(1, 0.1 * u), [], C["building-edge"]);
    const [a, b, c, d] = p.escalier.map(toS); ctx.lineWidth = 0.7; ctx.beginPath(); for (let i = 1; i < 14; i++) { const t = i / 14; ctx.moveTo(a[0] + (d[0] - a[0]) * t, a[1] + (d[1] - a[1]) * t); ctx.lineTo(b[0] + (c[0] - b[0]) * t, b[1] + (c[1] - b[1]) * t); } ctx.stroke();
  }
  if (coupeOuverte()) { const c = p.coupes[coupeRang()]; trait(c.trait_, 1.6, [14, 4, 2, 4], C.accent, false); }
}
// Pente de la rampe, écrite par-dessus la limite de parcelle qui la traverse souvent.
function drawPenteTexte() {
  const r = layout.pente.rampe; if (!r || !VIS.pvoirie || view.s < 3.4) return;
  const [x, y] = toS(r.axe[Math.round(r.axe.length * 0.45)]), t = `${fmtInt(100 * r.pente)} %`;
  ctx.font = `600 ${Math.min(13, 1.6 * view.s)}px ${getComputedStyle(document.body).fontFamily}`; ctx.textAlign = "center"; ctx.textBaseline = "middle";
  ctx.lineWidth = 5; ctx.lineJoin = "round"; ctx.strokeStyle = C.asphalt; ctx.strokeText(t, x, y); ctx.fillStyle = C.stripe; ctx.fillText(t, x, y);
}

// ---------------------------------------------------------------- bilan
const m2 = (x) => x.toFixed(2).replace(".", ",");
function updatePente() {
  const p = layout && layout.pente;
  document.body.classList.toggle("pente", !!params.pente);
  $("#b-mod").disabled = $("#b-gir").disabled = !!params.pente;
  for (const [id, v] of [
    ["#s-hauteur", p && `${fmt1(p.hauteur)} m`], ["#s-rampe", p && (p.rampe ? `${fmtInt(100 * p.rampe.pente)} % sur ${fmtInt(p.rampe.longueur)} m` : "aucune")],
    ["#s-terre", p && `${fmtInt(p.deblai + p.remblai)} m³`], ["#s-mur", p && `${fmt1(p.mur)} m`], ["#s-route", p && (p.route[1] > p.route[0] ? `${m2(p.route[0])} m, à porter à ${m2(p.route[1])} m` : `${m2(p.route[0])} m`)],
  ]) $(id).textContent = p ? v : "–";
  $("#r-terre").title = p ? `${fmtInt(p.deblai)} m³ creusés, ${fmtInt(p.remblai)} m³ remis sous la route élargie` : "";
  $("#r-hauteur").title = p ? `À l'égout, au plus haut de la façade. Hauteur frontale : ${fmt1(p.hauteur_frontale)} m` : "";
  if (p) { $("#lay-structure").hidden = false; $("#lay-noyaux").hidden = !p.escalier; }
}

// Lignes du tableur : partis comparés, ouvrage, portiques.
function penteRows(p, sec, row) {
  sec("Partis étudiés");
  for (const x of p.partis) row(x.nom, x.places, x.manques[0] === "terrain" ? "places, ne tient pas sur la parcelle" : `places, ${fmtInt(x.surface)} m² de plancher, ${fmt1(x.hauteur)} m à l'égout, ${fmtInt(x.terre)} m³ de terre${x.manques.length ? ", " + x.manques.map((k) => MANQUES[k]).join(", ") : ""}`);
  sec(`Ouvrage : ${p.nom.toLowerCase()}`);
  row("Longueur du parc", p.longueur, "m", "N2");
  p.niveaux.forEach((x) => row(`Largeur du niveau ${x.nom.toLowerCase()}`, x.largeur, `m, entre ${m2(Math.min(...x.altitudes))} et ${m2(Math.max(...x.altitudes))} m NGF`, "N2"));
  if (p.niveaux.length > 1) row("Hauteur d'étage", p.etage, "m", "N2");
  row("Hauteur à l'égout", p.hauteur, "m, au plus haut de la façade", "N2"); row("Hauteur frontale", p.hauteur_frontale, "m", "N2");
  if (p.rampe) { row("Rampe", p.rampe.longueur, "m dans l'axe, raccords R 10 et R 15 compris", "N2"); row("Pente de la rampe", p.rampe.pente, "", "P"); }
  row("Route existante", p.route[0], "m de chaussée", "N2"); row("Route devant le parc", Math.max(...p.route), "m de chaussée", "N2");
  row("Mur sous la route", p.mur, "m, au plus haut", "N2"); row("Terre à creuser", p.deblai, "m³"); row("Terre à remettre", p.remblai, "m³, sous la route élargie");
  row("Trame", p.trame, "m entre portiques", "N2"); row("Portiques", p.coupes.length, p.blocs > 1 ? `portiques, ${p.blocs} blocs de ${m2(p.bloc)} m au plus` : "portiques");
  p.niveaux.forEach((x) => row(`Portée des poutres, niveau ${x.nom.toLowerCase()}`, x.portee, `m, poutres de ${m2(x.poutre)} m de haut`, "N2"));
  row("Poteau le plus haut", p.hauteur_poteau, "m", "N2");
  for (const [nom, prise, tout] of p.emprises) row(`Emprise sur la parcelle ${nom}`, prise, `m² sur ${fmtInt(tout)}`);
  sec("Portiques");
  p.coupes.forEach((c, i) => row(`Portique ${i + 1}`, c.facade, `m de façade, mur de ${m2(c.mur[1] - c.mur[0])} m`, "N2"));
}

// ---------------------------------------------------------------- partis et coupe
let coupeI = null; // portique montré ; null : celui où la façade est la plus haute
const coupeOuverte = () => $("#coupe-head").getAttribute("aria-expanded") === "true" && $("#coupe-head").offsetParent !== null;
function coupeRang() {
  const C = layout.pente.coupes;
  if (coupeI !== null) return Math.min(coupeI, C.length - 1);
  const h = C.map((c) => c.facade);
  return h.indexOf(Math.max(...h));
}
const MANQUES = { terrain: "ne tient pas", route: "route trop raide", rampe: "sans rampe", hauteur: "trop haut", places: "trop petit" };
let partisVus = [];
function updateCoupe() {
  const p = layout && !layout.error && layout.pente, box = $("#coupe");
  box.hidden = !p; document.body.style.setProperty("--coupe", p ? `${Math.round(box.offsetHeight) + 8}px` : "0px");
  if (!p) return;
  // Pendant un glisser, seul le parti montré est recalculé : les autres gardent leur dernier bilan.
  if (p.partis.length > 1) partisVus = p.partis;
  else partisVus = partisVus.map((x) => (x.parti === p.parti ? { ...p.partis[0], conseille: x.conseille } : x));
  $("#partis").replaceChildren(...partisVus.map((x) => {
    const b = document.createElement("button"), el = (tag, cls, t) => { const e = document.createElement(tag); e.className = cls; e.textContent = t; return e; };
    b.type = "button"; b.dataset.p = x.conseille ? "auto" : x.parti; b.setAttribute("role", "radio"); b.setAttribute("aria-checked", String(x.parti === p.parti));
    const manque = x.manques[0]; b.disabled = manque === "terrain";
    const places = b.disabled ? "" : `${x.places} places`, etat = manque ? MANQUES[manque] : x.conseille ? "conseillé" : "";
    b.append(el("b", "", x.nom), el("span", "num", places), el("small", manque ? "bad" : "ok", etat));
    b.setAttribute("aria-label", [x.nom, places, etat].filter(Boolean).join(", "));
    return b;
  }));
  const i = coupeRang(), r = $("#coupe-i"); r.max = p.coupes.length - 1; r.value = i; $("#coupe-n").textContent = `portique ${i + 1}`;
  drawCoupe();
  document.body.style.setProperty("--coupe", `${Math.round(box.offsetHeight) + 8}px`);
}
$("#coupe-head").addEventListener("click", () => {
  const h = $("#coupe-head"), o = h.getAttribute("aria-expanded") !== "true"; h.setAttribute("aria-expanded", String(o)); updateCoupe(); redraw();
});
$("#p-pente_batis").addEventListener("change", (ev) => { params.pente_batis = ev.target.checked; solve(false); commit(); });
$("#coupe-i").addEventListener("input", (ev) => { coupeI = +ev.target.value; updateCoupe(); redraw(); });
$("#partis").addEventListener("click", (ev) => {
  const b = ev.target.closest("button[data-p]"); if (!b || b.getAttribute("aria-checked") === "true") return;
  params.pente_parti = b.dataset.p; coupeI = null; solve(false); commit();
});

// Coupe au droit d'un portique, dessinée par le moteur : mise à l'échelle du panneau.
function drawCoupe() {
  const hote = $("#coupe-vue"), W = hote.clientWidth; if (!W || !coupeOuverte()) return;
  const n = coupeRang(), c = layout.pente.coupes[n], [x0, z0, x1, z1] = c.cadre;
  const H = Math.round(Math.min(W * 0.62, window.innerHeight * 0.27, (W / (x1 - x0)) * (z1 - z0) + 8)), k = Math.min(W / (x1 - x0), (H - 8) / (z1 - z0)), ox = (W - (x1 - x0) * k) / 2;
  const pt = ([d, z]) => `${(ox + (d - x0) * k).toFixed(1)} ${(4 + (z1 - z) * k).toFixed(1)}`;
  const traits = c.dessin.map((t) => `<path class="k-${t.c}" d="M${t.p.map(pt).join("L")}${t.f ? "Z" : ""}"/>`);
  // Un libellé trop long pour sa cote ne garde que son chiffre.
  const textes = c.textes.map((t) => `<text class="${t.c}" transform="translate(${pt(t.p)})${t.v ? " rotate(-90)" : ""}" text-anchor="${["end", "middle", "start"][t.a + 1]}">${t.l && t.t.length * 6 > t.l * k ? t.t.split(" ").pop() : t.t}</text>`);
  hote.innerHTML = `<svg viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" role="img" aria-label="Coupe au portique ${n + 1}, façade de ${fmt1(c.facade)} m">${traits.join("")}${textes.join("")}</svg>`;
}
