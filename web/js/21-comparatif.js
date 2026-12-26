// ============================================================================
// Comparer : les types de parc sur la même parcelle, avec les réglages du projet. Le moteur calcule chacun en arrière-plan
// (src/comparatif.rs) ; toucher une ligne fait du projet ce parc-là.
// ============================================================================
let COMP = null, compTimer = 0; // { etat, fond, entrees, lignes : [{ v, b, fait }] }
const reliefLu = () => (baseShown() && basemap.relief) || null;
function variantes() {
  const p = params, n = Math.round(p.silo_niveaux), sol = p.silo && !p.silo_enterre ? n : Math.max(2, n), sous = p.silo && p.silo_enterre ? n : Math.min(4, sol), en = (t, k) => (k > 1 ? `${t}, ${k} niveaux` : t);
  const surface = (reliefLu() ? [1, 2, 3] : [1]).map((k) => ({ id: "surface" + k, nom: en("Surface", k), type: "surface", reglages: { pf_niveaux: k, ...(k === p.pf_niveaux ? {} : { pf_cote2: null, pf_cote3: null }) } }));
  return [...surface,
    { id: "structure", nom: en("Structure", sol), type: "silo", reglages: { silo_enterre: false, silo_niveaux: sol } },
    { id: "enterre", nom: en("Enterré", sous), type: "silo", reglages: { silo_enterre: true, silo_niveaux: sous, ...(RAMPES_HORS_SOL.includes(p.silo_rampes) ? { silo_rampes: "auto" } : {}) } },
    { id: "pente", nom: "Pente", type: "pente", reglages: {} }];
}
const enCours = (v) => v.type === typeEtude() && (v.type === "pente" || (v.type === "surface" ? v.reglages.pf_niveaux === params.pf_niveaux : v.reglages.silo_enterre === !!params.silo_enterre && v.reglages.silo_niveaux === Math.round(params.silo_niveaux)));
// Entrée du moteur pour une variante, sans toucher au projet.
function entreeVariante(v) {
  const garde = params; params = { ...params, ...v.reglages, silo: v.type === "silo", pente: v.type === "pente" };
  try { const e = engineInput(false, v.type !== "pente", false); e.params.scene = false; e.params.angle_hint = null; return e; } finally { params = garde; }
}
const etatProjet = () => JSON.stringify([params, site]), fondLu = () => [reliefLu(), basemap && basemap.abords];
function comparer() {
  const f = fondLu(); if (COMP && (COMP.gele || (COMP.etat === etatProjet() && COMP.fond.every((x, i) => x === f[i])))) { montrerComparatif(); return; }
  clearTimeout(compTimer); if (!COMP) { lancerComparatif(); return; }
  montrerComparatif(true); compTimer = setTimeout(lancerComparatif, 300); // pendant un glisser, une fois à la fin
}
async function lancerComparatif() {
  const avant = COMP, C = (COMP = { gele: true, lignes: variantes().map((v) => ({ v, b: ((avant && avant.lignes.find((l) => l.v.id === v.id)) || {}).b, fait: false })) });
  montrerComparatif(); await loadAbords(); if (COMP !== C) return; // un parc en pente a besoin des routes voisines
  Object.assign(C, { gele: false, etat: etatProjet(), fond: fondLu(), entrees: JSON.stringify(site.entries) });
  const E = C.lignes.map((l) => entreeVariante(l.v)); let k = 0;
  await Promise.all(Array.from({ length: POOL }, async (_, w) => {
    while (k < E.length && COMP === C) { const i = k++, b = await workerCall("bilan_json", E[i], w).catch(() => null); if (COMP !== C) return; Object.assign(C.lignes[i], { b: b && !b.error ? b : null, fait: true }); montrerComparatif(); }
  }));
}
// Ce qui empêche de retenir la ligne telle quelle.
function reserve({ b, fait }) {
  if (!b) return fait ? "Calcul impossible" : ""; if (b.plat) return "Terrain trop plat"; if (!b.tient) return "Ne tient pas";
  return [b.voie === null ? "" : `Voie ${fmt1(Math.abs(b.voie))} m trop ${b.voie > 0 ? "haute" : "basse"}`, b.voisins ? `${fmtInt(b.voisins)} m² chez les voisins` : "", b.ecarts ? pluriel(b.ecarts, "écart") : ""].filter(Boolean).map((x) => x.replaceAll(" ", "\u00a0")).join(", ");
}
const nomVariante = ({ v, b }) => (b && b.parti && b.tient ? `${v.nom}, ${b.parti[0].toLowerCase()}${b.parti.slice(1)}` : v.nom);
const COLONNES = [(b) => fmtInt(b.places), (b) => (b.terre === null ? "–" : fmtInt(Math.round(b.terre / 10) * 10)), (b) => (b.mur === null ? "–" : fmt1(b.mur)), (b) => (b.hauteur === null ? "–" : fmt1(b.hauteur))];
function montrerComparatif(attend = false) {
  const box = $("#comparatif"), L = COMP.lignes, cle = L.map((l) => l.v.id).join(); box.classList.toggle("plat", !reliefLu());
  if (box.dataset.l !== cle) {
    box.dataset.l = cle; box.querySelectorAll("button").forEach((b) => b.remove());
    for (const l of L) { const b = document.createElement("button"); b.setAttribute("role", "radio"); b.dataset.id = l.v.id; b.innerHTML = "<span><b></b><small></small></span>" + COLONNES.map(() => '<span class="num"></span>').join(""); box.append(b); }
  }
  for (const l of L) {
    const r = box.querySelector(`[data-id="${l.v.id}"]`), [n, ...c] = r.children, ok = l.b && l.b.tient;
    n.firstChild.textContent = nomVariante(l); n.lastChild.textContent = reserve(l); c.forEach((x, i) => { x.textContent = ok ? COLONNES[i](l.b) : l.fait ? "" : "…"; });
    r.disabled = !ok; r.classList.toggle("attend", attend || !l.fait); r.setAttribute("aria-checked", String(enCours(l.v)));
  }
}
$("#comparatif").addEventListener("click", (ev) => {
  const r = ev.target.closest("button"), C = COMP, l = r && C.lignes.find((x) => x.v.id === r.dataset.id); if (!l || enCours(l.v)) return;
  // Un parc en pente ramène l'accès sur sa route : les autres repartent de celui qui a servi à comparer.
  Object.assign(params, l.v.reglages); choisirType(l.v.type); if (C.entrees) site.entries = JSON.parse(C.entrees);
  C.gele = true; syncParamsUI(); lastAngle = null;
  setTimeout(() => { solve(false); commit(); C.gele = false; C.etat = etatProjet(); C.fond = fondLu(); }, 30); // la ligne se montre choisie avant le calcul
});
