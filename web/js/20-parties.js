// ============================================================================
// Parties du parc : la liste montre, masque et ouvre chaque partie. Ses réglages s'ouvrent dans un panneau relié à elle sur
// la vue, et ne montrent que ce qui sert au type d'étude. Toucher une partie sur le plan ou en 3D l'ouvre aussi.
// ============================================================================
const m2c = (x) => x.toFixed(2).replace(".", ","), pluriel = (n, mot) => `${fmtInt(n)} ${mot}${n > 1 ? "s" : ""}`;
const lay = () => (layout && !layout.error ? layout : null), ouv = () => lay() && layout.ouvrage, enterre = () => ouv() && layout.ouvrage.enterre, pte = () => lay() && layout.pente, plateforme = () => lay() && layout.plateforme;
// Chaque partie : `pour` types d'étude, `si` elle existe, `res` résumé (ou { t, mal } s'il signale un défaut), `calques` que
// l'œil commande, `mats` matières de la 3D (src/scene.rs), `geo` contours sur le plan, du plus petit objet au plus grand.
const PARTIES = [
  { id: "comparatif", nom: "Comparer", pour: "surface silo pente", si: () => site.parcel.length > 2, res: () => "les types de parc" },
  { id: "programme", nom: "Programme", pour: "surface silo pente", res: () => (params.programme === "public" ? "Public" : "Privatif") },
  { id: "niveaux", nom: "Niveaux", pour: "silo", res: () => (params.silo_enterre ? (ouv() && ouv().niveaux > 1 ? `R-1 à R-${ouv().niveaux}` : `R-1, étage de ${m2c(params.silo_etage)} m`) : `${ouv() ? ouv().niveaux : params.silo_niveaux}, étage de ${m2c(params.silo_etage)} m`), mats: ["dalle"], geo: () => [ouv().dalle, ...(ouv().arrivee ? [ouv().arrivee.contour] : [])] },
  { id: "plateforme", nom: "Plate-forme", pour: "surface silo", si: () => params.silo || plateforme(), res: () => { const p = plateforme(), c = p ? p.cote : params.pf_cote; if (p && !ouv() && params.pf_niveaux > 1) return p.niveaux ? `${p.niveaux.length} niveaux, ${p.pente ? pour100(p.pente) + " %" : "plats"}` : { t: "Un seul niveau tient", mal: true }; return p && !ouv() ? `${m2c(c)} m, ${p.pente ? pour100(p.pente) + " %" : "plate"}` : p || c ? `${m2c(c)} m NGF` : ""; }, mats: ["terrain", "mur"], geo: () => [outline()], point: () => plateforme() && plateforme().repere },
  { id: "plateaux", nom: "Plateaux", pour: "pente", res: () => (pte() ? pte().nom : ""), mats: ["dalle"], geo: () => pte().niveaux.map((n) => n.dalle) },
  { id: "rangees", nom: "Rangées", pour: "surface", res: () => `${params.slant}°, ${params.angle === null ? "optimisées" : "imposées"}`, mats: ["place"], geo: () => layout.stalls.map((s) => s.q) },
  { id: "voies", nom: "Voies", pour: "surface silo", calques: ["pvoirie", "sens", "pietons"], res: () => `Allée de ${m2c((!params.silo && lay() && layout.row_aisle) || params.aisle)} m`, mats: ["enrobe"], geo: () => (ouv() ? ouv().allees : layout.circulation.axes.map((a) => bande(a.pts, a.w))) },
  { id: "voies", nom: "Voies et places", pour: "pente", calques: ["pvoirie", "places"], res: () => `Allée de ${m2c(params.aisle)} m`, mats: ["place"], geo: () => penteNiveau().voies },
  { id: "places", nom: "Places", pour: "surface silo", calques: ["places"], res: () => `${m2c(params.stall_w)} × ${m2c(params.stall_d)} m`, mats: ["place"], geo: () => nivStalls().map((s) => s.q) },
  { id: "route", nom: "Route", pour: "pente", res: () => `${m2c(params.pente_route)} m`, geo: () => [pte().elargissement] },
  { id: "rampes", nom: "Rampes", pour: "silo", calques: ["rampes", "girations"], si: () => params.silo_enterre || params.silo_niveaux >= 2, res: () => (!ouv() ? "" : enterre() ? (enterre().acces.pente ? `Accès ${enterre().acces.dehors ? "dehors" : "dans le parc"}, ${fmt1(100 * enterre().acces.pente).replace(/,0$/, "")} %` : { t: "Aucun accès", mal: true }) : ouv().rampes.length ? `${IMPLANTATION[ouv().implantation]}, ${penteRampes(ouv())} %` : { t: "Impossibles", mal: true }), mats: ["rampe"], geo: () => [...ouv().rampes.map((r) => r.contour), ...(enterre() && enterre().acces.dehors ? [enterre().acces.rampe] : [])] },
  { id: "rampes", nom: "Rampes", pour: "surface", calques: ["rampes"], si: () => plateforme() && (plateforme().liaisons || plateforme().acces || !params.pf_acces || sansAcces()), res: () => { const R = rampesSurface(); return params.pf_acces && sansAcces() ? { t: "Aucun accès", mal: true } : R.length ? `${pour100(Math.max(...R.map((r) => r.pente)))} %` : "Aucune"; }, mats: ["rampe"], geo: () => rampesSurface().map((r) => r.contour) },
  { id: "rampe", nom: "Rampe", pour: "pente", si: () => pte() && pte().rampe, res: () => `${fmtInt(100 * pte().rampe.pente)} % sur ${fmtInt(pte().rampe.longueur)} m`, mats: ["rampe"], geo: () => [pte().rampe.contour] },
  { id: "structure", nom: "Poteaux et poutres", pour: "silo", calques: ["structure"], res: () => (ouv() ? `Portée ${fmt1(ouv().portee)} m` : ""), mats: ["poteau", "poutre", "voile"], geo: () => [...ouv().poteaux, ...ouv().poutres, ...(ouv().enveloppe ? ouv().enveloppe.voiles : [])] },
  { id: "structure", nom: "Poteaux et poutres", pour: "pente", calques: ["structure"], res: () => `Portée ${fmt1(params.pente_portee).replace(/,0$/, "")} m`, mats: ["poteau", "poutre"], geo: () => pte().poteaux.map((q) => carre(q.p, params.pente_poteau)) },
  { id: "escaliers", nom: "Escaliers", pour: "silo", calques: ["noyaux"], si: () => ouv() && ouv().evacuation, res: () => { const e = ouv().evacuation; return e.hors ? { t: `${pluriel(e.hors, "place")} trop loin`, mal: true } : `${e.escaliers} et ${pluriel(e.ascenseurs, "ascenseur")}`; }, mats: ["noyau"], geo: () => ouv().noyaux.map((n) => n.q) },
  { id: "paroi", nom: "Paroi", pour: "silo", calques: ["facades"], si: () => params.silo_enterre, res: () => `${m2c(params.silo_paroi)} m`, mats: ["mur"], geo: () => cotes(ouv().dalle) },
  { id: "incendie", nom: "Incendie", pour: "silo", calques: ["incendie"], si: () => params.silo_enterre, res: () => (!enterre() ? "" : enterre().manque.length ? { t: "Place manquante", mal: true } : enterre().sprinkleurs ? "Avec sprinkleurs" : "Sans sprinkleurs"), mats: ["gaine"], geo: () => [...enterre().gaines, ...enterre().locaux].map((x) => x.q).concat(enterre().murs) },
  { id: "facades", nom: "Façades", pour: "silo", calques: ["facades"], si: () => !params.silo_enterre && params.silo_niveaux >= 2, res: () => (ouv() && ventileKo(ouv()) ? { t: "Pas assez ouvertes", mal: true } : params.silo_parement === "ouverte" ? "Ouvertes" : `${$("#fa-sel").selectedOptions[0].textContent}, ${fmtInt(Math.min(70, params.silo_vide))} % de vide`), mats: ["garde_corps", "mur", "ventelle"], geo: () => cotes(ouv().dalle) },
  { id: "controle", nom: "Contrôle d'accès", pour: "silo", si: () => !params.silo_enterre && !(ouv() && ouv().arrivee), res: () => (params.silo_controle ? pluriel(Math.round(params.silo_voies), "voie") : "Aucun"), geo: () => (ouv().controle ? ouv().controle.voies.map((v) => v.q) : []) },
  { id: "plantes", nom: "Espaces plantés", pour: "surface", calques: ["ilots"], res: () => (lay() ? fmtInt(100 * layout.metrics.green_area / layout.metrics.parcel_area) + " %" : ""), mats: ["plante", "noue"], geo: () => [...layout.islands, ...site.landscapes.map(polyOutline), ...layout.planted.map((a) => a[0])] },
  { id: "arbres", nom: "Arbres", pour: "surface", calques: ["arbres"], res: () => (lay() ? fmtInt(layout.metrics.trees) : ""), mats: ["feuillage"], geo: () => layout.trees.map((p) => carre(p, 1)) },
  { id: "bassin", nom: "Bassin", pour: "surface silo", si: () => (site.basins || []).length, res: () => `${m2c(params.basin_h)} m`, mats: ["bassin"], geo: () => site.basins.map(polyOutline) },
  { id: "batiments", nom: "Bâtiments", pour: "surface silo", calques: ["pbati"], si: () => site.buildings.length, res: () => String(site.buildings.length), mats: ["batiment", "acrotere"], geo: () => site.buildings.map(rectPoly) },
  { id: "escalier", nom: "Escalier", pour: "pente", calques: ["noyaux"], si: () => pte() && pte().escalier, muet: true, res: () => "Au pignon", mats: ["noyau"], geo: () => [pte().escalier] },
  { id: "vehicules", nom: "Véhicules", pour: "surface silo pente", calques: ["vehicules"], res: () => `${tauxVehicules()} %`, mats: ["carrosserie", "vitrage"] },
  { id: "terrain", nom: "Terrain", pour: "surface silo pente", calques: ["courbes"], si: () => (params.pente && site.parcel.length > 2) || (baseShown() && basemap.contours), res: () => (site.parcel.length < 3 ? "Courbes de niveau" : pte() ? `${fmtInt(pte().deblai + pte().remblai)} m³ de terre` : $("#s-pente").textContent.split("%")[0] + "%") },
  { id: "limites", nom: "Limites", pour: "surface silo pente", calques: ["servitudes", "recul"], res: () => $("#s-parcel").textContent, geo: () => cotes(outline()) },
  { id: "fond", nom: "Fond de carte", pour: "surface silo pente", calques: ["photo", "ovoirie", "bati", "parcelles", "numeros", "feuilles", "communes"], si: baseShown, res: () => "IGN" },
];
const carre = ([x, y], r) => [[x - r, y - r], [x + r, y - r], [x + r, y + r], [x - r, y + r]];
const cotes = (P) => P.map((a, i) => bande([a, P[(i + 1) % P.length]], 0.8));
function bande(pts, w) { // axe épaissi de part et d'autre
  const n = pts.map((_, i) => { const a = pts[Math.max(0, i - 1)], b = pts[Math.min(pts.length - 1, i + 1)], l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1; return [-(b[1] - a[1]) / l * w / 2, (b[0] - a[0]) / l * w / 2]; });
  return [...pts.map((p, i) => [p[0] + n[i][0], p[1] + n[i][1]]), ...pts.map((p, i) => [p[0] - n[i][0], p[1] - n[i][1]]).reverse()];
}
// Sans terrain choisi, seules les couches du fond et le relief ont quelque chose à montrer.
const parties = () => PARTIES.filter((p) => p.pour.includes(typeEtude()) && (!p.si || p.si()) && (site.parcel.length > 2 || ["fond", "terrain"].includes(p.id)));
let PARTIE = null; // partie ouverte
const partie = () => (PARTIE ? parties().find((p) => p.id === PARTIE) : null);
const contours = (p) => { try { return lay() && p.geo ? p.geo().filter((q) => q && q.length > 2) : []; } catch (e) { return []; } }; // calcul en cours : rien à montrer

// ---------------------------------------------------------------- liste
const OEIL = (on) => `<svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.5 10S5.2 5 10 5s7.500 5 7.500 5-2.700 5-7.500 5S2.500 10 2.500 10z"/><circle cx="10" cy="10" r="2.100"/>${on ? "" : '<path d="m4 16.500 12-13"/>'}</svg>`;
const visible = (p) => p.calques.some((k) => VIS[k]), memo = {}; // calques d'une partie masquée, pour la rendre telle quelle
function basculer(p) {
  if (visible(p)) { memo[p.id] = p.calques.filter((k) => VIS[k]); for (const k of p.calques) VIS[k] = false; } else for (const k of memo[p.id] || p.calques) VIS[k] = true;
  if (sel && SEL_LAYER[sel.type] && !VIS[SEL_LAYER[sel.type]]) setSel(null);
  saveVis(); updateLayersUI(); redraw();
}
function updateParties() {
  const L = parties(), liste = $("#liste");
  if (liste.dataset.l !== L.map((p) => p.id + p.nom).join()) {
    liste.dataset.l = L.map((p) => p.id + p.nom).join();
    liste.replaceChildren(...L.map((p) => {
      const r = document.createElement("div"); r.className = "partie"; r.dataset.id = p.id;
      r.innerHTML = `${p.calques ? '<button class="oeil"></button>' : '<span class="oeil"></span>'}<button class="nom"${p.muet ? " disabled" : ""}><b></b><span></span></button>`;
      r.querySelector("b").textContent = p.nom; return r;
    }));
  }
  for (const p of L) {
    const r = liste.querySelector(`[data-id="${p.id}"]`), v = lay() || !p.geo ? p.res() : "", o = r.firstChild, n = r.lastChild, on = p.calques && visible(p);
    n.lastChild.textContent = v && v.t ? v.t : v; n.lastChild.classList.toggle("mal", !!(v && v.mal)); n.setAttribute("aria-expanded", String(p.id === PARTIE)); r.classList.toggle("choisie", p.id === PARTIE);
    if (p.calques && o.getAttribute("aria-pressed") !== String(on)) { o.setAttribute("aria-pressed", String(on)); o.innerHTML = OEIL(on); }
    if (p.calques) o.setAttribute("aria-label", `${on ? "Masquer" : "Montrer"} : ${p.nom}`);
  }
  if (PARTIE && PARTIE !== "conformite" && !partie()) fermerPartie(); else if (PARTIE) garnir();
}
$("#liste").addEventListener("click", (ev) => {
  const r = ev.target.closest(".partie"), b = ev.target.closest("button"); if (!r || !b) return;
  const p = parties().find((x) => x.id === r.dataset.id); if (b.className === "oeil") basculer(p); else if (PARTIE === p.id) fermerPartie(); else ouvrirPartie(p.id);
});

// ---------------------------------------------------------------- réglages
function garnir() {
  const p = partie(), cle = `${typeEtude()}:${PARTIE}`, box = $("#reglages"), o = $("#rg-oeil"), neuf = box.dataset.cle !== cle; box.dataset.cle = cle;
  $("#rg-titre").textContent = PARTIE === "conformite" ? "Conformité" : p.nom;
  for (const b of $("#rg-corps").children) b.classList.toggle("ici", b.dataset.ou.split(" ").includes(cle));
  o.hidden = !(p && p.calques); if (p && p.calques) { o.setAttribute("aria-pressed", String(visible(p))); o.setAttribute("aria-label", visible(p) ? "Masquer" : "Montrer"); o.innerHTML = OEIL(visible(p)); }
  if (PARTIE === "comparatif") comparer();
  if (neuf) { $("#rg-corps").scrollTop = 0; syncDressUI(); placerReglages(); }
}
// En haut à droite, toujours à la même place ; sur téléphone, une feuille au-dessus de la barre.
function placerReglages() {
  const box = $("#reglages"); if (box.hidden) return;
  // La liste des niveaux s'élargit avec leur nombre : sa place est réservée, le panneau ne bouge pas sous le doigt.
  box.style.setProperty("--droite", `${W < 830 ? 72 : { silo: 126, pente: 88, surface: 72 }[typeEtude()]}px`);
  hauteurs(); redraw();
}
function ouvrirPartie(id) {
  if (mode !== "edit") setMode("edit"); closeMenus(); hoverEdge = null; PARTIE = id; $("#reglages").hidden = false; delete $("#reglages").dataset.cle; garnir(); updateParties(); updateConf(); if (vue3) vue3.vu.teinte = null;
  const r = $("#liste").querySelector(".choisie"); if (r) r.scrollIntoView({ inline: "center", block: "nearest" });
  // La vue se recadre à côté du panneau, sauf si elle a été déplacée à la main.
  if (!(EN3D ? vue3.bouge : vueMain)) fit(true);
}
function fermerPartie() { if (!PARTIE) return; PARTIE = null; $("#reglages").hidden = true; updateParties(); updateConf(); hauteurs(); redraw(); if (W < 760 && !(EN3D ? vue3.bouge : vueMain)) fit(true); }
$("#rg-x").addEventListener("click", fermerPartie);
$("#rg-oeil").addEventListener("click", () => basculer(partie()));
// Pile du bas de l'écran sur téléphone (barre, liste, feuille ou coupe) : ce qui flotte se pose au-dessus.
function hauteurs() {
  const h = (q) => { const e = $(q); return e.hidden || !e.getClientRects().length ? 0 : e.offsetHeight + 8; };
  document.body.style.setProperty("--feuille", `${Math.max(0, h("#reglages") - 128) + h("#coupe")}px`); // la feuille passe sous la barre et la liste
}

// ---------------------------------------------------------------- sur la vue
// Point du bord du panneau le plus proche de `q`.
function bord(q) {
  const r = $("#reglages").getBoundingClientRect(), x = q[0] < r.left ? r.left : q[0] > r.right ? r.right : Math.max(r.left + 16, Math.min(r.right - 16, q[0]));
  return [x, x === r.left || x === r.right ? Math.max(r.top + 16, Math.min(r.bottom - 16, q[1])) : q[1] < r.top ? r.top : r.bottom];
}
// Point de la partie le plus proche du panneau, à l'écran, hors du panneau et de la colonne.
function ancre() {
  const p = partie(); if (!p) return null;
  const sous = ["#reglages", "#side"].map((q) => $(q).getBoundingClientRect()), dedans = (q) => q[0] > 8 && q[0] < W - 8 && q[1] > 8 && q[1] < H - 8 && !sous.some((r) => q[0] > r.left - 12 && q[0] < r.right + 12 && q[1] > r.top - 12 && q[1] < r.bottom + 12);
  const loin = (q) => { const b = bord(q); return Math.hypot(q[0] - b[0], q[1] - b[1]); };
  if (EN3D) return p.mats ? vue3.ancre(p.mats, dedans, loin) : null;
  const m = p.point && p.point();
  let best = null; for (const q of m ? [[m]] : contours(p)) { const s = toS([0, 1].map((k) => q.reduce((a, v) => a + v[k], 0) / q.length)), d = loin(s); if (dedans(s) && (!best || d < best.d)) best = { d, s }; }
  return best && best.s;
}
function relier() {
  const L = $("#lien"), a = W >= 760 && !$("#reglages").hidden && !(drag && drag.moved) ? ancre() : null; L.toggleAttribute("hidden", !a); if (!a) return;
  const b = bord(a), l = L.firstElementChild, n = L.lastElementChild;
  for (const [k, v] of [["x1", a[0]], ["y1", a[1]], ["x2", b[0]], ["y2", b[1]]]) l.setAttribute(k, v); n.setAttribute("cx", a[0]); n.setAttribute("cy", a[1]);
}
// Sur le plan, la partie choisie est teintée ; en 3D, ses matières le sont (19-vue3d.js).
const SURFACES = ["plateforme", "niveaux", "plateaux", "rangees", "voies", "places"]; // vastes : une teinte légère laisse lire le dessin
function surligner() {
  const p = partie(); if (!p) return; const G = contours(p); if (!G.length) return;
  ctx.beginPath(); for (const q of G) pathPoly(q); ctx.fillStyle = ctx.strokeStyle = C.accent; ctx.globalAlpha = p.id === "structure" ? 1 : SURFACES.includes(p.id) ? 0.14 : 0.34; ctx.fill(); ctx.globalAlpha = 1; ctx.lineWidth = 1.5; ctx.lineJoin = "round"; ctx.stroke();
}
// Partie sous un point du plan : les objets avant les surfaces.
const ORDRE = ["escaliers", "escalier", "rampes", "rampe", "structure", "controle", "incendie", "bassin", "batiments", "arbres", "places", "voies", "plantes", "route", "niveaux", "plateaux", "plateforme"];
function partieSous(w) { const L = parties().filter((p) => !p.muet); for (const id of ORDRE) { const p = L.find((x) => x.id === id); if (p && (!p.calques || visible(p)) && contours(p).some((q) => pointInPoly(w, q))) return id; } return null; }
const partieDe = (mat) => (parties().find((p) => p.mats && p.mats.includes(mat) && !p.muet && p.id !== "rangees") || {}).id || null;
// Ce que l'œil masque sur le plan disparaît aussi de la 3D.
const CALQUE_3D = { noyau: "noyaux", poteau: "structure", poutre: "structure", plante: "ilots", noue: "ilots", batiment: "pbati", acrotere: "pbati", porte: "pbati", auvent: "pbati", trottoir: "pbati", rampe: "rampes", voile: "structure", pieton: "pietons", garde_corps: "facades", mur: "facades", ventelle: "facades", gaine: "incendie" };
const masque3D = (mat) => CALQUE_3D[mat] && !(params.pente && ["rampe", "mur"].includes(mat)) && !VIS[CALQUE_3D[mat]]; // la rampe et le mur d'un parc en pente n'ont pas d'œil

// ---------------------------------------------------------------- vues : plan, 3D, coupe
let COUPE = false;
function montrerVue(v) {
  COUPE = v === "coupe"; if (v === "3d") ouvrir3D(); else quitter3D(v === "plan");
  updateCoupe(); majVues(); redraw(); if (COUPE) fit(true);
}
function majVues() {
  const v = EN3D ? "3d" : COUPE ? "coupe" : "plan"; for (const k of ["plan", "3d", "coupe"]) $("#b-" + k).setAttribute("aria-pressed", String(k === v));
  const c = $("#b-coupe"), change = c.hidden === !!params.pente; c.hidden = !params.pente; c.disabled = !pte(); if (change && W) placeSide();
}
for (const v of ["plan", "3d", "coupe"]) $("#b-" + v).addEventListener("click", () => montrerVue(v));
