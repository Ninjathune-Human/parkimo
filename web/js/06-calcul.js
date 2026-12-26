// ============================================================================
// Calcul et bilan.
// ============================================================================
function solve(quick) {
  if (!Engine.ex || site.parcel.length < 3) { layout = null; gir = null; updateStats(quick); redraw(); return; }
  const t0 = performance.now();
  const avant = layout;
  try { layout = Engine.solve(engineInput(quick, false, !!quick)); } catch (e) { layout = { error: String(e) }; }
  lastMs = performance.now() - t0;
  if (quick && drag && drag.file0 && !pte()) layout = avant; // hors de portée : le parc attend au dernier endroit où il tient
  if (!quick && layout && !layout.error) lastAngle = layout.angle;
  // Parc en pente, ou passerelle vers un étage : le moteur a pu déplacer l'entrée le long de la voie.
  const ac = !quick && layout && ((layout.pente && layout.pente.acces) || (layout.ouvrage && layout.ouvrage.arrivee && layout.ouvrage.arrivee.entree)), en = site.entries[0];
  if (ac && !(en && en.edge < site.parcel.length && Math.sqrt(dist2(entryPoint(en), ac)) < 1)) { const e = nearEdge(ac); site.entries[0] = { edge: e.i, t: Math.max(0.02, Math.min(0.98, e.t)) }; }
  // Repères du squelette recalés par le moteur sur le milieu de leur voie (une voie resserrée se décale).
  const ln = !quick && layout && layout.circulation && layout.circulation.lanes;
  if (ln && site.lanes && ln.length === site.lanes.length) site.lanes = ln;
  if (!quick) { placesReset(); girRun(); refine(); }
  if (sel && sel.type === "slab") { if (!(layout && layout.ouvrage)) sel = null; updateSelbar(); }
  updateStats(quick); updateNiv(); updateCoupe(); redraw();
  if (!quick) loadAbords();
}
// Places au sortir des virages : le contrôle (recherche de giration, quelques secondes) tourne en
// arrière-plan, sur un Web Worker à part de ceux du test des places ; le plan affiché tout de suite
// est celui du calcul sans lui, remplacé s'il retire des places. Un seul contrôle à la fois : le plan
// modifié entre-temps est contrôlé à la fin du précédent.
let refineRev = 0, refining = false;
function refine() {
  const rev = ++refineRev;
  if (refining || !layout || layout.error || !layout.stalls.length || layout.pente) return;
  refining = true;
  workerCall("solve_json", engineInput(false, true), POOL).then((out) => {
    if (rev !== refineRev || !out || out.error || !layout || layout.error || out.stalls.length === layout.stalls.length) return;
    layout = out;
    placesReset(); girRun(); updateStats(false); updateNiv(); redraw();
  }).catch(() => {}).finally(() => { refining = false; if (rev !== refineRev) refine(); });
}
let solveQueued = false, solveQuick = false;
function requestSolve(quick) { solveQuick = quick; if (!solveQueued) { solveQueued = true; requestAnimationFrame(() => { solveQueued = false; solve(solveQuick); }); } }

const nf1 = new Intl.NumberFormat("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const nf0 = new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 0 });
const fmt1 = (x) => nf1.format(x), fmtInt = (x) => nf0.format(x);
const chip = (ok) => (ok ? "" : '<span class="chip bad">insuffisant</span>');
// Conformité : constats du dernier calcul complet. Un calcul rapide (pendant un glisser) n'en rend
// pas : les précédents restent affichés jusqu'au relâchement.
let constats = [];
const cstNum = (x, u) => (u === "m" ? x.toFixed(2).replace(".", ",") : u === "%" ? fmt1(x) : fmtInt(x));
function updateConf() {
  const body = $("#conf-body"), b = $("#b-conf"), w = (layout && !layout.error && layout.warnings) || [];
  const n = (st) => constats.filter((c) => c.statut === st).length, e = n("ecart"), i = n("info");
  b.hidden = !constats.length; b.className = e ? "chip bad" : "chip grey"; b.textContent = e ? `${e} écart${e > 1 ? "s" : ""}` : i ? `${i} à justifier` : "Conforme"; b.setAttribute("aria-expanded", String(PARTIE === "conformite"));
  $("#warn").hidden = !w.length; $("#warn").textContent = w.join(" ");
  const rank = { ecart: 0, info: 1, conforme: 2 }, el = (tag, cls, text) => { const x = document.createElement(tag); x.className = cls; if (text) x.textContent = text; return x; };
  body.replaceChildren(...[...constats].sort((a, b) => rank[a.statut] - rank[b.statut]).map((c) => {
    const k = c.statut === "ecart" ? "bad" : c.statut === "conforme" ? "ok" : "", u = c.unite && c.unite !== "places" ? " " + c.unite : "";
    const v = c.mesure == null ? "" : c.statut === "info" || c.exige == null ? cstNum(c.mesure, c.unite) + u : `${cstNum(c.mesure, c.unite)} / ${cstNum(c.exige, c.unite)}${u}`;
    const row = el("div", "cst " + k);
    row.append(el("i", "dot " + k), el("span", "cst-l", c.libelle), el("span", "cst-v", v), el("span", "cst-s", c.source + (c.detail ? ", " + c.detail : "")));
    return row;
  }));
}
$("#b-conf").addEventListener("click", () => (PARTIE === "conformite" ? fermerPartie() : ouvrirPartie("conformite")));

// Dit largement ventilé, mais pas assez ouvert (PS 3).
const ventileKo = (ov) => params.silo_ventile !== false && !!ov.enveloppe && !(ov.enveloppe.ouvert >= 0.5);
const penteRampes = (ov) => fmt1(100 * Math.max(...ov.rampes.map((r) => r.pente))).replace(/,0$/, "");
function updateStats(quick) {
  const m = layout && layout.metrics;
  if (!quick || !m) { constats = (m && layout.constats) || []; updateRelief(); }
  updateConf();
  if (!m) {
    $("#s-total").textContent = "0";
    for (const id of ["#s-pmr", "#s-irve", "#s-irve-eq", "#s-split", "#s-trees", "#s-eff", "#s-parcel", "#s-green", "#s-angle"]) $(id).textContent = "–";
    updateParties(); return;
  }
  $("#s-total").textContent = fmtInt(m.stalls); updateCost(); updatePente(); updatePlateforme();
  const ov = layout.ouvrage;
  $("#r-dalle").hidden = !ov; $("#k-eff").textContent = ov ? "Dalle par place" : layout.pente ? "Plancher par place" : "Enrobé par place";
  // Tours hors de la dalle : longueur de la dalle seule (l'emprise les comprend).
  if (ov) $("#s-dalle").textContent = `${fmt1(ov.largeur)} × ${fmt1(Math.hypot(ov.dalle[1][0] - ov.dalle[0][0], ov.dalle[1][1] - ov.dalle[0][1]))} m, ${ov.modules}${ov.demi_module ? ",5" : ""} module${ov.modules + (ov.demi_module ? 0.5 : 0) >= 2 ? "s" : ""}`;
  // Sens des poutres : là où le plancher en a, sauf solives d'un plancher mixte, toujours en travers.
  const os = ov && ov.plancher.ossature; $("#po-field").hidden = !os || os.solive; if (os) for (const b of $("#po-seg").children) b.setAttribute("aria-pressed", String((b.dataset.p === "travers") === os.travers));
  const env = ov && ov.enveloppe; $("#vo-field").hidden = $("#r-ouvert").hidden = !env;
  if (env) $("#s-ouvert").innerHTML = env.ouvert === null ? "façades à 75 m ou plus" : `${fmtInt(100 * env.ouvert)} %${ventileKo(ov) ? '<span class="chip bad">50 % exigés</span>' : ""}`;
  $("#r-trame").hidden = !ov; if (ov) $("#s-trame").textContent = `Portée de ${fmt1(ov.portee)} m`;
  const en = ov && ov.enterre, monte = !!ov && (ov.niveaux > 1 || !!(en && !en.acces.dehors)); // des rampes entre niveaux, ou jusqu'au sol
  $("#r-niveaux").hidden = !ov || ov.niveaux < 2; if (ov && ov.niveaux > 1) $("#s-niveaux").textContent = ov.demi_niveaux ? `${fmtInt(ov.places_niveau)} par niveau, en deux demi-niveaux à ${m2c(ov.hauteur_etage / 2)} m l'un de l'autre` : ov.plateaux_inclines ? `${fmtInt(ov.places_niveau)} par niveau, plateaux inclinés` : en || ov.arrivee ? ov.etages.slice(en ? 1 : 0).map((x) => `${fmtInt(x.places)} ${x.de < x.a ? "de" : x.nom === "RDC" ? "au" : "à"} ${x.nom}`).join(", ") : `${fmtInt(ov.places_rdc)} au rez, ${ov.niveaux > 2 ? fmtInt(ov.places_niveau) + " par étage, " : ""}${fmtInt(ov.places_dernier)} au dernier`;
  champEntree(); $("#r-controle").hidden = !(ov && ov.controle);
  if (ov && ov.controle) { const c = ov.controle; $("#s-controle").textContent = `${c.voies.length} voie${c.voies.length > 1 ? "s" : ""}${c.local ? `, accueil de ${fmt1(c.local.surface)} m²` : ""}, ${c.places_prises} places en moins`; }
  $("#r-rampes").hidden = !monte; for (const id of ["#ra-field", "#inverse-field", "#gir-field"]) $(id).hidden = !monte;
  $("#ac-field").hidden = $("#r-acces").hidden = $("#r-fouille").hidden = !en; $("#pacces-field").hidden = !(en && en.acces.dehors);
  if (en) {
    $("#s-acces").innerHTML = en.acces.pente ? `${en.acces.dehors ? "Dehors" : "Dans le parc"}, ${fmt1(100 * en.acces.pente).replace(/,0$/, "")} % sur ${fmt1(en.acces.longueur)} m` : 'aucune<span class="chip bad">impossible</span>';
    $("#s-fouille").textContent = `${fmt1(en.profondeur_totale)} m sous le sol`; $("#s-couverture").textContent = `${fmtInt(100 * en.couverture)} cm${en.couverture_retombee ? `, poutres de ${fmtInt(100 * (en.couverture + en.couverture_retombee))} cm` : ""}`;
    $("#s-air").textContent = `${fmtInt(en.extraction)} m³/h`; $("#s-feu").textContent = `${en.feu / 60} h`.replace(".", ",").replace("1,5 h", "1 h 30"); $("#s-compartiments").textContent = `${en.compartiments} par niveau`;
  }
  if (monte) { const k = ov.girations.filter((g) => g.conflits.length).length; $("#s-rampes").innerHTML = ov.rampes.length ? `${penteRampes(ov)} %, ${fmtInt(Math.max(...ov.rampes.map((r) => r.longueur)))} m${k ? `<span class="chip bad">${k > 1 ? k + " girations gênées" : "giration gênée"}</span>` : ""}` : `aucune<span class="chip bad">impossible</span>`; }
  const ev = ov && ov.evacuation;
  $("#r-noyaux").hidden = !ev;
  $("#asc-field").hidden = !(ev && ov.demi_niveaux); $("#ascn-field").hidden = !!(ov && ov.demi_niveaux);
  $("#large-field").hidden = $("#rpente-field").hidden = !!(ov && (!monte || !["rangee", "pignon"].includes(ov.implantation))); // ailleurs, la pente découle du tracé
  $("#helice-field").hidden = !(ov && ov.implantation.startsWith("helice"));
  for (const k of ["escalier", "ascenseur"]) $(`[data-add="${k}"]`).hidden = !ev;
  $('[data-add="liaison"]').hidden = !(ev && ov.demi_niveaux);
  if (ev) {
    $("#s-noyaux").innerHTML = `${ev.escaliers} escalier${ev.escaliers > 1 ? "s" : ""}, à ${fmt1(ev.distance_max)} m au plus${ev.hors ? `<span class="chip bad">${ev.hors} place${ev.hors > 1 ? "s" : ""} trop loin</span>` : ""}`;
    $("#r-noyaux").title = `PS 13 : ${ev.limite_deux} m entre deux escaliers opposés, ${ev.limite_un} m sinon${ev.largement_ventile ? " (parc largement ventilé)" : ""}, dans l'axe des circulations`;
  }
  $("#r-plancher").hidden = !ov; if (ov) { $("#s-plancher").textContent = `${ov.plancher.court}, étage de ${ov.plancher.hauteur_min.toFixed(2).replace(".", ",")} m au moins`; $("#r-plancher").title = ov.plancher.libelle + " (" + ov.plancher.source + ")"; }
  $("#s-pmr").innerHTML = `${m.pmr} / ${m.pmr_required}${chip(m.pmr >= m.pmr_required)}`;
  $("#s-irve").innerHTML = `${m.irve} / ${m.irve_required}${chip(m.irve >= m.irve_required)}`;
  $("#s-irve-eq").innerHTML = `${m.irve_equipped} / ${m.irve_equipped_required}${chip(m.irve_equipped >= m.irve_equipped_required)}`;
  $("#s-split").textContent = `${m.perimeter_stalls} / ${m.interior_stalls}`;
  $("#s-trees").textContent = fmtInt(m.trees);
  $("#s-eff").textContent = m.stalls ? fmt1(m.m2_paved_per_stall) + " m²" : "–";
  $("#s-parcel").textContent = m.parcel_area >= 10000 ? fmt1(m.parcel_area / 10000).replace(/,0$/, "") + " ha" : fmtInt(m.parcel_area) + " m²";
  $("#s-green").textContent = m.parcel_area && !ov ? fmtInt(100 * m.green_area / m.parcel_area) + " %" : "–";
  $("#s-angle").textContent = fmt1(layout.angle) + "°";
  updateSlantNote(); updateParties();
}

