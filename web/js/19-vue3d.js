// ============================================================================
// Vue 3D des trois types d'étude : la scène décrite par le moteur (src/scene.rs), posée sur sa plate-forme et rendue par
// three.js, chargé à la première ouverture. Elle suit le plan ; seule la position d'un parc en pente s'y règle aussi. Axonométrie, matières, arêtes et
// lumière viennent de Parkimo Structure (prototypes/squelette/vue3d.js).
// ============================================================================
let EN3D = false, vue3 = null, nivPlan = NIV;

// ---- Rendus. Maquette : plâtre blanc mat pour ce qui est construit, graphite pour ce qui roule ; seuls accents, les places
// adaptées et de recharge. Trait : dessin au trait à lignes cachées, sans ombre, trois épaisseurs de plume. Photo : la
// maquette posée sur la photo aérienne.
const PLATRE = "#F4F3F0", GRAPHITE = "#41474B";
const MATIERES = {
  terrain: "#D3D6D2", terre: "#C4C1B8", enrobe: GRAPHITE, place: "#50575C", plante: "#C5CDBE", noue: "#B7C3B2", bassin: "#B2C1BD", trottoir: "#E3E2DE",
  batiment: PLATRE, acrotere: PLATRE, porte: GRAPHITE, auvent: PLATRE, dalle: PLATRE, poteau: PLATRE, poutre: PLATRE, mur: "#E8E6E0", voile: PLATRE, ventelle: "#8D959A", noyau: PLATRE, garde_corps: PLATRE, gaine: "#C9CCC8",
  garde: "#4E555A", pieton: "#8E979B", ombriere: "#59636B", rampe: GRAPHITE, marque: "#F2F2EF", voisin: "#E6E7E4", borne: "#3E9B6E", carrosserie: "#FAFAF8", vitrage: "#A3ABB0", tronc: "#BDB8AC", feuillage: "#CDD4C7",
  pmr: "#2E77D8", irve: "#3E9B6E", pmr_irve: "#2A8C9E",
};
const AU_TRAIT = [{ pmr: "#D9E6F8", irve: "#DCEFE4", pmr_irve: "#D6ECF0", ombriere: "#F1F3F4" }, { pmr: "#213A5C", irve: "#1F4030", pmr_irve: "#1D4148", ombriere: "#22282B" }]; // le reste a la couleur du papier
const RENDUS = {
  maquette: (n) => ({ arete: n ? "#0B0E10" : "#1A1F22", opacite: n ? 0.5 : 0.42, plumes: { fort: 1, moyen: 1, fin: 1 }, marque: "#F2F2EF", courbe: n ? "#565E62" : "#A7ADA9", cadastre: n ? "#6B7478" : "#8E9692", ciel: n ? 0.55 : 0.85, bas: n ? 0x1A1E20 : 0xCFD2CE, soleil: n ? 2.2 : 2.6, ombre: n ? 0.85 : 0.78 }),
  photo: (n) => ({ ...RENDUS.maquette(n), courbe: "#FFFFFF", cadastre: "#FFFFFF" }),
  trait: (n) => ({ arete: n ? "#E9EDEB" : "#14191B", opacite: 1, plumes: { fort: 1.9, moyen: 1.15, fin: 0.7 }, marque: n ? "#8E979D" : "#7C8488", courbe: n ? "#4F585D" : "#B4BAB7", cadastre: n ? "#6B7478" : "#8E9692", papier: n ? "#181C1E" : "#FFFFFF" }),
};
let RENDU = "maquette"; try { RENDU = RENDUS[localStorage.getItem("parkimo.rendu")] ? localStorage.getItem("parkimo.rendu") : RENDU; } catch (e) { /* stockage indisponible */ }

const PEINTS = { enrobe: 1, rampe: 1, pieton: 2, place: 2, noue: 2, pmr: 3, irve: 3, pmr_irve: 3, marque: 4 }; // posés sur un sol : avancés d'autant de crans
// Plume de chaque pièce : contours forts pour l'ouvrage, moyens pour ses parties, fins pour le détail.
const PLUMES = { batiment: "fort", dalle: "fort", mur: "fort", voile: "fort", ventelle: "fin", noyau: "moyen", gaine: "moyen", acrotere: "moyen", garde_corps: "moyen", poteau: "moyen", poutre: "moyen", ombriere: "moyen", rampe: "moyen", voisin: "moyen", trottoir: "fin", plante: "fin", noue: "fin", bassin: "fin", enrobe: "fin", porte: "fin", auvent: "fin", borne: "fin" };
const SUR_PLACE = new Set(["batiment", "acrotere", "porte", "auvent", "poteau"]); // d'aplomb, même sur un sol en pente
const HAUTEUR_VOISIN = 6; // m, faute de la connaître
const PENCHE = 0.54; // hauteur de la première vue : 31° au-dessus de l'horizon
const PLONGE = 0.92; // et dans une fouille : 53°, pour voir le sol derrière la paroi

class Vue3D {
  constructor(T, cv) {
    this.T = T; this.cv = cv; this.tactile = matchMedia("(pointer: coarse)").matches;
    const r = this.r = new T.WebGLRenderer({ canvas: cv, antialias: true, powerPreference: "high-performance" });
    r.setPixelRatio(Math.min(devicePixelRatio || 1, 2)); r.shadowMap.enabled = true; r.shadowMap.type = T.PCFShadowMap; r.shadowMap.autoUpdate = false;
    this.s = new T.Scene(); this.cam = new T.OrthographicCamera(-1, 1, 1, -1, 1, 4000);
    this.ciel = new T.HemisphereLight(0xFFFFFF, 0xCFD2CE, 0.85); this.ciel.position.set(0, 0, 1); this.soleil = new T.DirectionalLight(0xFFFFFF, 2.6);
    const c = this.tactile ? 2048 : 4096, o = this.soleil.shadow; this.soleil.castShadow = true; o.mapSize.set(c, c); o.bias = -0.0004; o.normalBias = 0.03; o.radius = 3;
    this.decor = new T.Group(); this.parc = new T.Group(); this.s.add(this.ciel, this.soleil, this.soleil.target, this.decor, this.parc);
    this.mats = new Map(); this.plumes = new Map(); this.niveaux = new Map(); this.vu = {}; this.dep = this.ecart = 0; this.vue = { x: 0, y: 0, z: 0, s: 6, az: 0, el: 1.5, mx: 0, my: 0, dep: 0 };
    new ResizeObserver(() => { if (EN3D) { this.taille(); this.rendre(); } }).observe(cv);
    this.gestes();
  }

  // ---------------------------------------------------------------- relief
  // Altitude du terrain, entre les quatre nœuds voisins ; 0 sans relief.
  sol(x, y) {
    const r = this.relief; if (!r) return 0;
    const ny = r.z.length / r.nx, u = Math.max(0, Math.min(r.nx - 1.001, (x - r.o[0]) / r.pas[0])), v = Math.max(0, Math.min(ny - 1.001, (y - r.o[1]) / r.pas[1]));
    const i = u | 0, j = v | 0, s = u - i, t = v - j, z = (a, b) => { const c = r.z[(j + b) * r.nx + i + a]; return c < 0 ? this.moyen : c / 100; };
    return r.base + (z(0, 0) * (1 - s) + z(1, 0) * s) * (1 - t) + (z(0, 1) * (1 - s) + z(1, 1) * s) * t;
  }
  // Hauteur du sol fini : la plate-forme ; 0 sans relief, et pour un parc en pente, donné en altitudes. Autour d'un parc
  // posé sur la pente, le terrain naturel.
  au(x, y, m) { return !this.fini ? 0 : this.dalle && !dansBande(this.dalle, x, y, 1) ? this.sol(x, y) : solFini(this.fini, x, y, m); }

  // ---------------------------------------------------------------- maillage et traits
  matiere(nom) {
    const p = PEINTS[nom] || 0; // les volumes reculent d'un cran : leurs arêtes restent visibles
    if (!this.mats.has(nom)) this.mats.set(nom, new this.T.MeshLambertMaterial({ side: this.T.DoubleSide, polygonOffset: true, polygonOffsetFactor: p ? 0 : 1, polygonOffsetUnits: p ? -40 * p : 2 }));
    return this.mats.get(nom);
  }
  plume(nom) {
    if (!this.plumes.has(nom)) this.plumes.set(nom, new this.T.LineMaterial({ transparent: true, polygonOffset: true, polygonOffsetFactor: 0, polygonOffsetUnits: ["courbe", "maitresse", "cadastre"].includes(nom) ? -3000 : -200, ...(nom === "limite" ? { dashed: true, dashSize: 1.6, gapSize: 1 } : {}) }));
    return this.plumes.get(nom);
  }
  // Triangles d'un prisme : dessus, dessous, côtés ; le dessus seul si `z0` manque.
  prisme(t, R, z0, z1) {
    const { Vector2, ShapeUtils } = this.T, P = R.flat(), V = R.map((r) => r.map((p) => new Vector2(p[0], p[1])));
    for (const f of ShapeUtils.triangulateShape(V[0], V.slice(1))) for (const z of z0 === null ? [z1] : [z1, z0]) for (const i of f) t.push(P[i][0], P[i][1], z);
    if (z0 === null) return;
    for (const r of R) r.forEach((a, i) => { const b = r[(i + 1) % r.length]; this.quad(t, [...a, z0], [...b, z0], [...b, z1], [...a, z1]); });
  }
  // Ses arêtes : contours haut et bas, verticales aux angles francs.
  aretes(l, R, z0, z1) {
    for (const r of R) r.forEach((p, k) => {
      const q = r[(k + 1) % r.length], o = r[(k + r.length - 1) % r.length], d = [q[0] - p[0], q[1] - p[1]], e = [p[0] - o[0], p[1] - o[1]], n = Math.hypot(...d) * Math.hypot(...e) || 1;
      l.push(...p, z1, ...q, z1); if (z0 === null || z1 - z0 < 0.05) return;
      l.push(...p, z0, ...q, z0); if ((e[0] * d[0] + e[1] * d[1]) / n < 0.94) l.push(...p, z0, ...p, z1);
    });
  }
  quad(t, a, b, c, d) { t.push(...a, ...b, ...c, ...a, ...c, ...d); }
  piece(t, B, H) { this.quad(t, ...H); this.quad(t, ...B); for (let i = 0; i < 4; i++) { const j = (i + 1) % 4; this.quad(t, B[i], B[j], H[j], H[i]); } }
  // Tube carré d'un point à un autre.
  tige(t, a, b, r) {
    const { Vector3 } = this.T, d = new Vector3(b[0] - a[0], b[1] - a[1], b[2] - a[2]).normalize(), n = Math.abs(d.z) > 0.99 ? new Vector3(1, 0, 0) : new Vector3(-d.y, d.x, 0).normalize(), m = d.clone().cross(n);
    const bout = (o) => [[-r, -r], [r, -r], [r, r], [-r, r]].map(([i, j]) => [o[0] + n.x * i + m.x * j, o[1] + n.y * i + m.y * j, o[2] + n.z * i + m.z * j]);
    this.piece(t, bout(a), bout(b));
  }
  gardeCorps(t, P) {
    const h = 1.0, haut = (p, e) => [p[0], p[1], p[2] + e], montant = (p) => this.tige(t, p, haut(p, h), 0.022); let reste = 0;
    montant(P[0]);
    for (let i = 1; i < P.length; i++) {
      const a = P[i - 1], b = P[i], l = Math.hypot(b[0] - a[0], b[1] - a[1]);
      for (const [e, w] of [[h, 0.03], [0.7, 0.012], [0.45, 0.012], [0.2, 0.012]]) this.tige(t, haut(a, e), haut(b, e), w);
      for (reste += l; reste >= 1.5; reste -= 1.5) { const k = 1 - (reste - 1.5) / l; montant(a.map((v, j) => v + (b[j] - v) * k)); }
    }
    montant(P[P.length - 1]);
  }
  // Sommets de triangles ou de traits posés sur la plate-forme, ou tous à la même hauteur `plat`.
  poser(t, plat) { for (let i = 0; i < t.length; i += 3) t[i + 2] += plat ?? this.au(t[i], t[i + 1]); return t; }
  // Triangles : un dessus est tout entier du niveau de son centre, même si un sommet touche un mur.
  poserFaces(t, plat) {
    if (plat !== null) return this.poser(t, plat);
    for (let i = 0; i < t.length; i += 9) { const m = t[i + 2] === t[i + 5] && t[i + 2] === t[i + 8] ? [(t[i] + t[i + 3] + t[i + 6]) / 3, (t[i + 1] + t[i + 4] + t[i + 7]) / 3] : undefined; for (let j = i; j < i + 9; j += 3) t[j + 2] += this.au(t[j], t[j + 1], m); }
    return t;
  }
  traits(nom, l) {
    const g = new this.T.LineSegmentsGeometry(); g.setPositions(l); const o = new this.T.LineSegments2(g, this.plume(nom)); o.name = "trait"; if (nom === "limite") o.computeLineDistances(); return o;
  }
  maille(nom, t) {
    const T = this.T, g = new T.BufferGeometry(); g.setAttribute("position", new T.Float32BufferAttribute(t, 3)); g.computeVertexNormals();
    const m = new T.Mesh(g, this.matiere(nom)); m.name = nom; m.receiveShadow = true; m.castShadow = !PEINTS[nom] && nom !== "terrain" && nom !== "terre"; return m;
  }
  // Chaussée ou terre : surface continue, éclairée sans facettes.
  nappe(n) {
    const T = this.T, g = new T.BufferGeometry(), I = []; g.setAttribute("position", new T.Float32BufferAttribute(this.poser(n.points.flat()), 3));
    for (let i = 0; i + n.nx < n.points.length; i++) if ((i + 1) % n.nx) I.push(i, i + 1, i + n.nx + 1, i, i + n.nx + 1, i + n.nx);
    g.setIndex(I); g.computeVertexNormals(); const m = new T.Mesh(g, this.matiere(n.matiere)); m.name = n.matiere; m.receiveShadow = true; return m;
  }
  vider(g) { g.traverse((o) => { if (o.geometry && !o.userData.garde) o.geometry.dispose(); if (o.isInstancedMesh) o.dispose(); if (o.userData.texture) { o.material.map.dispose(); o.material.dispose(); } }); g.clear(); }

  // ---------------------------------------------------------------- l'étude
  construire(S) {
    this.vider(this.parc); this.S = S;
    const dalle = layout.ouvrage && layout.ouvrage.dalle, trait = RENDU === "trait", lots = new Map(), plis = new Map();
    // Parc enterré : la surface est au-dessus de tous les niveaux, et le sol, avec ce qu'il porte, au rang suivant.
    const n = enterre() ? layout.ouvrage.niveaux : null; this.rang = { surface: n, sol: n === null ? 0 : n + 1 };
    const range = (M) => (niveau, nom, plat = null) => { const k = niveau + "|" + nom + "|" + plat; if (!M.has(k)) M.set(k, { niveau, nom, plat, t: [] }); return M.get(k).t; }, lot = range(lots), pli = range(plis);
    const centre = (P) => P.reduce((c, p) => [c[0] + p[0] / P.length, c[1] + p[1] / P.length], [0, 0]);
    for (const v of S.volumes) {
      if (masque3D(v.matiere)) continue;
      const plat = SUR_PLACE.has(v.matiere) ? this.au(...centre(v.anneaux[0])) : null, z0 = v.matiere === "terrain" ? null : v.z0 - (v.matiere === "batiment" ? 3 : 0);
      this.prisme(lot(v.niveau, v.matiere, plat), v.anneaux, z0, v.z1);
      if (PLUMES[v.matiere]) this.aretes(pli(v.niveau, PLUMES[v.matiere], plat), v.anneaux, v.matiere === "batiment" ? v.z0 : z0, v.z1);
      if (dalle && v.matiere === "dalle" && v.niveau !== this.rang.surface) this.prisme(lot(v.niveau, "enrobe"), v.anneaux, null, v.z1 + 0.003); // tout le plateau roule
    }
    // Pièces inclinées : une arête commune à deux pièces de même matière n'est pas un pli.
    const communes = new Map(), cle = (p) => p.map((x) => Math.round(x * 200)).join();
    for (const b of S.blocs) {
      if (masque3D(b.matiere)) continue;
      this.piece(lot(b.niveau, b.matiere), b.bas, b.haut);
      for (let i = 0; i < 4; i++) for (const [p, q] of [[b.bas[i], b.bas[(i + 1) % 4]], [b.haut[i], b.haut[(i + 1) % 4]], [b.bas[i], b.haut[i]]]) { const k = b.matiere + [cle(p), cle(q)].sort().join("|"), a = communes.get(k); if (a) a.n++; else communes.set(k, { n: 1, b, p, q }); }
    }
    for (const { n, b, p, q } of communes.values()) if (n === 1) pli(b.niveau, PLUMES[b.matiere] || "fin").push(...p, ...q);
    const lisses = [];
    for (const n of S.nappes) {
      if (masque3D(n.matiere)) continue;
      const P = n.points, N = P.length / n.nx, at = (i, j) => P[j * n.nx + i];
      if (["enrobe", "rampe", "terre"].includes(n.matiere)) lisses.push(n); else { const t = lot(n.niveau, n.matiere); for (let j = 1; j < N; j++) for (let i = 1; i < n.nx; i++) this.quad(t, at(i - 1, j - 1), at(i, j - 1), at(i, j), at(i - 1, j)); }
      if (n.matiere === "terre") continue;
      const l = pli(n.niveau, n.matiere === "dalle" ? "fort" : "moyen");
      for (let i = 0; i < n.nx; i++) for (let j = 1; j < N; j++) l.push(...at(i, j - 1), ...at(i, j));
      for (const j of [0, N - 1]) for (let i = 1; i < n.nx; i++) l.push(...at(i - 1, j), ...at(i, j));
    }
    for (const g of S.gardes) if (trait) this.gardeTrait(pli(g.niveau, "fin"), g.axe); else this.gardeCorps(lot(g.niveau, "garde"), g.axe);
    this.murs(lot, pli, trait); if (S.naturel && VIS.rampes) this.passerelle(lot, pli, trait);
    if (VIS.rampes) for (const r of S.rampes) this.ruban(lot(r.niveau, "rampe"), pli(r.niveau, "moyen"), r);
    if (VIS.places) this.places(S, lot, pli);
    for (const f of S.fleches) this.fleche(lot(this.rang.sol, "marque"), pli(this.rang.sol, "marque"), f);
    if (VIS.arbres) this.arbres(S.arbres.map((a) => ({ ...a, z: a.z + this.au(...a.p) })), trait && pli(this.rang.sol, "fin", 0));
    this.niveaux = new Map();
    const groupe = (n) => { if (!this.niveaux.has(n)) { const g = new this.T.Group(); this.niveaux.set(n, g); this.parc.add(g); } return this.niveaux.get(n); };
    if (VIS.vehicules) for (const n of new Set(S.places.map((p) => p.niveau))) this.voitures(S.places.map((p, i) => [p, i]).filter(([p]) => p.niveau === n), groupe(n), trait && pli(n, "fin", 0));
    for (const { niveau, nom, plat, t } of lots.values()) if (t.length) groupe(niveau).add(this.maille(nom, this.poserFaces(t, plat)));
    for (const { niveau, nom, plat, t } of plis.values()) if (t.length) groupe(niveau).add(this.traits(nom, this.poser(t, plat)));
    for (const n of lisses) groupe(n.niveau).add(this.nappe(n));
    if (this.feuilles) for (const o of this.feuilles) groupe(this.rang.sol).add(o); this.feuilles = null;
  }
  // Murs entre les niveaux d'un parc de surface et le long de la rampe d'accès, d'un sol à l'autre, et leur garde-corps ; en altitudes.
  murs(lot, pli, trait) {
    for (const M of mursSurface(this.fini)) {
      const a = M[0], b = M[M.length - 1], V = new Map(M.map((p, i) => { const q = M[Math.max(0, i - 1)], r = M[Math.min(M.length - 1, i + 1)], n = Math.hypot(r[0] - q[0], r[1] - q[1]) || 1; return [p, [-(r[1] - q[1]) / n * 0.15, (r[0] - q[0]) / n * 0.15]]; }));
      const bord = (p, s, z) => [p[0] + V.get(p)[0] * s, p[1] + V.get(p)[1] * s, z], haut = (p) => p[2] + 0.1, e = pli(0, "fort", 0);
      for (let i = 1; i < M.length; i++) { const [p, q] = [M[i - 1], M[i]], T = [[p, -1], [q, -1], [q, 1], [p, 1]]; this.piece(lot(0, "mur", 0), T.map(([m, s]) => bord(m, s, m[3] - 0.5)), T.map(([m, s]) => bord(m, s, haut(m)))); for (const s of [-1, 1]) e.push(...bord(p, s, haut(p)), ...bord(q, s, haut(q))); }
      for (const p of [a, b]) { e.push(...bord(p, -1, haut(p)), ...bord(p, 1, haut(p))); for (const s of [-1, 1]) e.push(...bord(p, s, p[3]), ...bord(p, s, haut(p))); }
      const G = M.filter((p) => p[2] - p[3] > 0.5).map((p) => [p[0], p[1], haut(p)]); if (G.length > 1) { if (trait) this.gardeTrait(pli(0, "fin", 0), G); else this.gardeCorps(lot(0, "garde", 0), G); }
    }
  }
  // Passerelle de la voie à l'étage, en altitudes, et ses deux garde-corps.
  passerelle(lot, pli, trait) {
    const a = layout.ouvrage.arrivee, k = a.niveau, z = 0.02, n = a.axe.length, B = a.contour.map((p, i) => [...p, a.axe[i < n ? i : 2 * n - 1 - i][2] + z]);
    this.ruban(lot(k, "rampe", 0), pli(k, "moyen", 0), { axe: a.axe.map((p) => [p[0], p[1], p[2] + z]), largeur: a.largeur });
    for (const G of [B.slice(0, n), B.slice(n)]) if (trait) this.gardeTrait(pli(k, "fin", 0), G); else this.gardeCorps(lot(k, "garde", 0), G);
  }
  // Fonds, marquages, hachures et bornes.
  places(S, lot, pli) {
    const teinte = [null, "pmr", "irve", "pmr_irve"], mi = (a, b, k) => a.map((v, i) => v + (b[i] - v) * k), leve = (p, e) => [p[0], p[1], p[2] + e];
    for (const p of S.places) {
      const Q = p.q.map((q, i) => [q[0], q[1], p.z[i]]), m = pli(p.niveau, "marque");
      this.quad(lot(p.niveau, "place"), ...Q.map((q) => leve(q, 0.005)));
      if (p.k) { const [a, b, c, d] = Q.map((q) => leve(q, 0.012)), k = 0.08; this.quad(lot(p.niveau, teinte[p.k]), mi(mi(a, b, k), mi(d, c, k), k), mi(mi(b, a, k), mi(c, d, k), k), mi(mi(c, d, k), mi(b, a, k), k), mi(mi(d, c, k), mi(a, b, k), k)); }
      for (const [a, b] of [[0, 3], [1, 2], [0, 1]]) m.push(...leve(Q[a], 0.02), ...leve(Q[b], 0.02));
      if (p.borne) { const c = mi(mi(Q[0], Q[1], 0.5), mi(Q[3], Q[2], 0.5), 0.03); this.tige(lot(p.niveau, "borne"), c, leve(c, 1.35), 0.12); }
    }
    for (const z of S.zebras) { const [a, b, c, d] = z.map((q) => leve(q, 0.02)), m = pli(S.ngf && S.niveaux.length > 1 && z[0][2] > S.niveaux[1].z - 1 ? 1 : 0, "marque"); for (let k = 0.04; k < 0.98; k += 0.08) m.push(...mi(a, d, k), ...mi(b, c, Math.min(1, k + 0.12))); }
  }
  // Rampe de silo : dalle balayée le long de son axe.
  ruban(t, l, r) {
    const A = r.axe, bord = A.map((p, i) => { const a = A[Math.max(0, i - 1)], b = A[Math.min(A.length - 1, i + 1)], n = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1, v = [-(b[1] - a[1]) / n, (b[0] - a[0]) / n], [g, d] = r.demi ? r.demi[i] : [r.largeur / 2, r.largeur / 2]; return [[p[0] - v[0] * d, p[1] - v[1] * d, p[2]], [p[0] + v[0] * g, p[1] + v[1] * g, p[2]]]; });
    const sous = (p) => [p[0], p[1], p[2] - 0.25];
    for (let i = 1; i < A.length; i++) { const [a, b] = bord[i - 1], [d, c] = bord[i]; this.quad(t, a, b, c, d); this.quad(t, ...[a, b, c, d].map(sous)); this.quad(t, sous(a), sous(d), d, a); this.quad(t, sous(b), sous(c), c, b); l.push(...a, ...d, ...b, ...c, ...sous(a), ...sous(d), ...sous(b), ...sous(c)); }
    for (const [a, b] of [bord[0], bord[A.length - 1]]) { this.quad(t, sous(a), sous(b), b, a); l.push(...a, ...b, ...sous(a), ...sous(b), ...a, ...sous(a), ...b, ...sous(b)); }
  }
  fleche(t, l, f) {
    const a = f.a * Math.PI / 180, c = Math.cos(a), s = Math.sin(a), P = [[-1.2, -0.08], [0.2, -0.08], [0.2, -0.38], [1.2, 0], [0.2, 0.38], [0.2, 0.08], [-1.2, 0.08]].map(([x, y]) => [f.p[0] + x * c - y * s, f.p[1] + x * s + y * c, f.z + 0.018]);
    this.quad(t, P[0], P[1], P[5], P[6]); t.push(...P[2], ...P[3], ...P[4]); P.forEach((p, i) => l.push(...p, ...P[(i + 1) % 7]));
  }
  gardeTrait(l, P) {
    let reste = 0; const montant = (p) => l.push(...p, p[0], p[1], p[2] + 1); montant(P[0]);
    for (let i = 1; i < P.length; i++) { const a = P[i - 1], b = P[i], n = Math.hypot(b[0] - a[0], b[1] - a[1]); for (const e of [1, 0.5]) l.push(a[0], a[1], a[2] + e, b[0], b[1], b[2] + e); for (reste += n; reste >= 1.5; reste -= 1.5) { const k = 1 - (reste - 1.5) / n; montant(a.map((v, j) => v + (b[j] - v) * k)); } }
  }
  // Berlines sur la part de places choisie, toujours les mêmes ; inclinées avec le sol. Au trait, leurs plis s'ajoutent à `l`.
  voitures(L, G, l) {
    const T = this.T, h = (i) => { const s = Math.sin(i * 127.1 + 11.7) * 43758.5453; return s - Math.floor(s); };
    const O = L.filter(([, i]) => h(i * 3.1 + 7) < tauxVehicules() / 100); if (!O.length) return;
    const profil = (P, e) => new T.ExtrudeGeometry(new T.Shape(P.map((p) => new T.Vector2(p[0], p[1]))), { depth: e, bevelEnabled: true, bevelSize: 0.06, bevelThickness: 0.08, bevelSegments: 1 }).translate(0, 0, -e / 2).rotateX(Math.PI / 2);
    this.caisse ||= [profil([[-2.15, 0.28], [2.12, 0.28], [2.18, 0.62], [2.05, 0.82], [1.15, 0.94], [-1.95, 0.98], [-2.18, 0.8]], 1.62), profil([[-1.75, 0.98], [1.1, 0.94], [0.35, 1.42], [-0.9, 1.47], [-1.45, 1.38]], 1.36)];
    const m = new T.Matrix4(), p3 = new T.Vector3(), V = (a, b) => new T.Vector3(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    this.caisse.forEach((g, v) => {
      const I = new T.InstancedMesh(g, this.matiere(v ? "vitrage" : "carrosserie"), O.length), plis = l && new T.EdgesGeometry(g, 38).attributes.position; I.name = v ? "vitrage" : "carrosserie"; I.userData.garde = true; I.castShadow = I.receiveShadow = true;
      O.forEach(([p, i], j) => {
        const Q = p.q.map((q, n) => [q[0], q[1], p.z[n] + this.au(...q)]), c = [0, 1, 2].map((n) => (Q[0][n] + Q[1][n] + Q[2][n] + Q[3][n]) / 4), x = V(Q[0], Q[3]).normalize(), z = x.clone().cross(V(Q[0], Q[1])).normalize(); if (z.z < 0) z.negate();
        if (h(i + 40) < 0.25) x.negate();
        I.setMatrixAt(j, m.makeBasis(x, z.clone().cross(x), z).setPosition(c[0], c[1], c[2] + 0.02));
        if (plis) for (let k = 0; k < plis.count; k++) { p3.fromBufferAttribute(plis, k).applyMatrix4(m); l.push(p3.x, p3.y, p3.z); }
      });
      G.add(I);
    });
  }
  // Boules sur tige ; au trait, trois cercles et un tronc.
  arbres(A, l) {
    if (!A.length) return;
    if (l) { for (const a of A) { const c = (a.h - 1.8) / 2, z = a.z + a.h - c, n = 20; l.push(...a.p, a.z, ...a.p, z); for (const f of [(u, v) => [u * a.r, v * a.r, 0], (u, v) => [u * a.r, 0, v * c], (u, v) => [0, u * a.r, v * c]]) for (let i = 0; i < n; i++) for (const k of [i, i + 1]) { const w = f(Math.cos(k / n * 2 * Math.PI), Math.sin(k / n * 2 * Math.PI)); l.push(a.p[0] + w[0], a.p[1] + w[1], z + w[2]); } } return; }
    const T = this.T, m = new T.Matrix4(), s = new T.Vector3();
    this.arbre ||= [new T.CylinderGeometry(0.12, 0.18, 1, 6).rotateX(Math.PI / 2).translate(0, 0, 0.5), new T.IcosahedronGeometry(1, 2)];
    this.feuilles = this.arbre.map((g, k) => {
      const I = new T.InstancedMesh(g, this.matiere(k ? "feuillage" : "tronc"), A.length); I.name = k ? "feuillage" : "tronc"; I.userData.garde = true; I.castShadow = I.receiveShadow = true;
      A.forEach((a, i) => { const c = (a.h - 1.8) / 2; m.makeRotationZ(i * 2.4).scale(k ? s.set(a.r, a.r, c) : s.set(1, 1, a.h - c)).setPosition(a.p[0], a.p[1], a.z + (k ? a.h - c : -0.1)); I.setMatrixAt(i, m); });
      return I;
    });
  }

  // ---------------------------------------------------------------- terrain et abords
  cadre(S) {
    const P = [...outline(), S.min, S.max], c = (i, f) => f(...P.map((p) => p[i])), marge = baseShown() ? 45 : 10, b = [c(0, Math.min), c(1, Math.min), c(0, Math.max), c(1, Math.max)].map((v, i) => (i < 2 ? Math.floor((v - marge) / 5) : Math.ceil((v + marge) / 5)) * 5), r = baseShown() && basemap.rect;
    return r ? [Math.max(b[0], r.x0), Math.max(b[1], r.y0), Math.min(b[2], r.x1), Math.min(b[3], r.y1)] : b;
  }
  terrain(S, B) {
    this.vider(this.decor);
    const T = this.T, [x0, y0, x1, y1] = B, w = x1 - x0, h = y1 - y0, pas = this.relief ? Math.max(1, Math.sqrt(w * h / (this.tactile ? 25000 : 50000))) : 5, nx = Math.ceil(w / pas), ny = Math.ceil(h / pas), b = baseShown() ? basemap : null, trait = RENDU === "trait";
    const g = new T.PlaneGeometry(w, h, nx, ny), P = g.attributes.position, boites = S.vides.map((v) => [0, 1].map((i) => Math.min(...v.map((q) => q[i]))).concat([0, 1].map((i) => Math.max(...v.map((q) => q[i]))))), creux = (x, y) => S.vides.some((v, i) => x > boites[i][0] && x < boites[i][2] && y > boites[i][1] && y < boites[i][3] && pointInPoly([x, y], v)); let bas = Infinity; const dedans = [];
    for (let i = 0; i < P.count; i++) { const x = P.getX(i) + x0 + w / 2, y = P.getY(i) + y0 + h / 2, z = this.sol(x, y); bas = Math.min(bas, z); P.setXYZ(i, x, y, z); dedans.push(creux(x, y)); }
    const I = g.index.array, garde = []; for (let i = 0; i < I.length; i += 3) if (!(dedans[I[i]] && dedans[I[i + 1]] && dedans[I[i + 2]])) garde.push(I[i], I[i + 1], I[i + 2]); // le terrain n'existe pas sous l'étude ; la texture en découpe le bord
    g.setIndex(garde); g.computeVertexNormals(); this.pied = Math.min(bas - (this.relief ? 5 : 1.5), S.fond ? this.au(0, 0) - S.fond : Infinity);
    const tx = new T.CanvasTexture(this.peindre(S, B)); tx.colorSpace = T.SRGBColorSpace; tx.anisotropy = 8;
    const m = new T.Mesh(g, new T.MeshLambertMaterial({ map: tx, alphaTest: 0.5, side: T.DoubleSide, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 40 })); m.userData.texture = true; m.receiveShadow = m.castShadow = true; this.decor.add(m);
    // Tranche de la maquette, et raccord entre le terrain et la plate-forme.
    const t = [], bord = [], moyen = [], jupe = (a, c, z, l) => { const n = Math.max(1, Math.ceil(Math.hypot(c[0] - a[0], c[1] - a[1]) / pas)); for (let i = 0; i < n; i++) { const [p, q, m] = [i / n, (i + 1) / n, (i + 0.5) / n].map((k) => [a[0] + (c[0] - a[0]) * k, a[1] + (c[1] - a[1]) * k]); this.quad(t, [...p, z(p, m)], [...q, z(q, m)], [...q, this.sol(...q)], [...p, this.sol(...p)]); l.push(...p, this.sol(...p), ...q, this.sol(...q)); } l.push(...a, z(a), ...c, z(c), ...a, z(a), ...a, this.sol(...a)); };
    const tour = (F, z, l) => F.forEach((a, i) => jupe(a, F[(i + 1) % F.length], z, l));
    tour([[x0, y0], [x1, y0], [x1, y1], [x0, y1]], () => this.pied, moyen);
    // Contour coupé là où un mur ou la rampe d'accès l'atteint : le sol y change de hauteur.
    const A = this.fini && this.fini.acces, bouts = mursSurface(this.fini).flatMap((M) => [M[0], M[M.length - 1]]); if (A) { const s = bordsAcces(A, A.sol); bouts.push(s[0], s[s.length - 1]); }
    const contour = outline().flatMap((a, i, F) => { const c = F[(i + 1) % F.length], l = Math.hypot(c[0] - a[0], c[1] - a[1]) || 1, d = [(c[0] - a[0]) / l, (c[1] - a[1]) / l]; return [a, ...bouts.map((p) => [(p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1], Math.abs((p[0] - a[0]) * d[1] - (p[1] - a[1]) * d[0])]).filter(([k, e]) => e < 0.3 && k > 0.05 && k < l - 0.05).sort((u, v) => u[0] - v[0]).map(([k]) => [a[0] + d[0] * k, a[1] + d[1] * k])]; });
    if (this.relief && !S.ngf && !S.naturel) tour(contour, (p, m) => this.au(...p, m), []);
    this.decor.add(this.maille("terre", t), this.traits("moyen", moyen));
    // Limite de la parcelle, relevée du sol.
    contour.forEach((a, i, F) => { const c = F[(i + 1) % F.length], n = Math.ceil(Math.hypot(c[0] - a[0], c[1] - a[1])), en = (k) => [a[0] + (c[0] - a[0]) * k / n, a[1] + (c[1] - a[1]) * k / n], at = (k, m) => { const p = en(k); return [...p, Math.max(this.sol(...p), S.ngf || S.naturel || !this.relief ? -Infinity : this.au(...p, m)) + 0.12]; }; for (let k = 0; k < n; k++) bord.push(...at(k, en(k + 0.5)), ...at(k + 1, en(k + 0.5))); });
    this.decor.add(this.traits("limite", bord));
    if (!b) return;
    // Courbes de niveau, cadastre et rives des routes : de vrais traits, nets à tous les zooms, hors de l'étude.
    const suivre = (l, R, ferme, z = (q) => this.sol(...q) + 0.15) => { const n = R.length - (ferme ? 0 : 1); for (let i = 0; i < n; i++) { const p = R[i], q = R[(i + 1) % R.length], k = Math.max(1, Math.ceil(Math.hypot(q[0] - p[0], q[1] - p[1]))); for (let j = 0; j < k; j++) { const [u, v] = [j / k, (j + 1) / k].map((f) => [p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f]); if ([u, v].some((c) => c[0] < x0 || c[0] > x1 || c[1] < y0 || c[1] > y1) || creux((u[0] + v[0]) / 2, (u[1] + v[1]) / 2)) continue; l.push(...u, z(u), ...v, z(v)); } } };
    const ajouter = (nom, f) => { const l = []; f(l); if (l.length) this.decor.add(this.traits(nom, l)); };
    if (VIS.courbes && b.contours) for (const maitresse of [false, true]) ajouter(maitresse ? "maitresse" : "courbe", (l) => { for (const q of b.contours.courbes) if (!!q.m === maitresse) suivre(l, q.p, q.f, () => q.z); });
    if (VIS.parcelles) ajouter("cadastre", (l) => { for (const f of b.layers.parcelles) for (const q of f.polys) for (const r of q) suivre(l, r, true); });
    if (VIS.ovoirie && trait) ajouter("fin", (l) => { if (b.occ) for (const f of b.occ.voirie) for (const q of f.polys) for (const r of q) suivre(l, r, true); });
    if (VIS.bati) this.voisins(S, B);
  }
  // Bâtiments existants, sauf ceux que l'étude remplace.
  voisins(S, B) {
    const ab = basemap.abords && basemap.abords.batis, F = ab && ab.length ? ab : basemap.layers.bati || [], P = outline(), t = [], l = [], garder = params.pente && params.pente_batis !== false;
    for (const f of F) {
      if (f.bb[0] < B[0] || f.bb[1] < B[1] || f.bb[2] > B[2] || f.bb[3] > B[3]) continue;
      if (!garder && pointInPoly([(f.bb[0] + f.bb[2]) / 2, (f.bb[1] + f.bb[3]) / 2], P)) continue;
      for (const R of f.polys) { const z = Math.min(...R[0].map((p) => this.sol(p[0], p[1]))), h = z + (+(f.p && f.p.hauteur) || HAUTEUR_VOISIN), O = R.map((r) => (r.length > 3 && r[0][0] === r[r.length - 1][0] && r[0][1] === r[r.length - 1][1] ? r.slice(0, -1) : r)); this.prisme(t, O, z - 0.5, h); this.aretes(l, O, z, h); }
    }
    if (t.length) this.decor.add(this.maille("voisin", t), this.traits("moyen", l));
  }
  // Le sol vu du dessus : photo ou couleur, routes ; troué sous l'étude.
  peindre(S, B) {
    const [x0, y0, x1, y1] = B, k = Math.min((this.tactile ? 2048 : 4096) / Math.max(x1 - x0, y1 - y0), 16), c = document.createElement("canvas"), g = c.getContext("2d"), b = baseShown() ? basemap : null, N = this.nuit;
    c.width = Math.round((x1 - x0) * k); c.height = Math.round((y1 - y0) * k);
    const X = (x) => (x - x0) * k, Y = (y) => (y1 - y) * k, ligne = (P, f) => { P.forEach((p, i) => (i ? g.lineTo(X(p[0]), Y(p[1])) : g.moveTo(X(p[0]), Y(p[1])))); if (f) g.closePath(); };
    g.fillStyle = RENDU === "trait" ? RENDUS.trait(N).papier : N ? "#262B2E" : MATIERES.terrain; g.fillRect(0, 0, c.width, c.height); g.lineJoin = g.lineCap = "round";
    if (RENDU === "photo" && b && b.img && !b.tainted) g.drawImage(b.img, X(b.rect.x0), Y(b.rect.y1), (b.rect.x1 - b.rect.x0) * k, (b.rect.y1 - b.rect.y0) * k);
    else if (RENDU !== "trait" && b && VIS.ovoirie) {
      if (b.occ) { g.beginPath(); for (const f of b.occ.voirie) for (const q of f.polys) for (const r of q) ligne(r, true); g.fillStyle = N ? "#33393C" : "#BFC4C0"; g.fill("evenodd"); }
      for (const r of b.abords ? b.abords.routes : layout.pente ? [{ axe: layout.pente.axe_route, largeur: layout.pente.route[0] }] : []) { g.beginPath(); ligne(r.axe); g.strokeStyle = N ? "#3A4145" : "#8D9497"; g.lineWidth = r.largeur * k; g.stroke(); }
    }
    g.globalCompositeOperation = "destination-out"; for (const v of S.vides) { g.beginPath(); ligne(v, true); g.fill(); }
    return c;
  }

  // ---------------------------------------------------------------- suivi du plan
  suivre(poser = !(drag && drag.en3d)) {
    const S = layout.scene, relief = baseShown() && basemap.relief || null, vu = this.vu; if (!S) return;
    this.nuit = new this.T.Color(C.ground).g < 0.2;
    if (relief !== this.relief) { this.relief = relief; if (relief) { const c = relief.z.filter((z) => z >= 0); this.moyen = c.reduce((s, z) => s + z, 0) / c.length / 100; } vu.S = null; }
    // Relief sans aucun point dans la parcelle : posé à l'altitude de son premier sommet.
    this.fini = S.ngf || !relief ? null : plateforme() || { cote: this.sol(...outline()[0]), montee: [0, 0], repere: [0, 0] };
    this.dalle = this.fini && S.naturel ? layout.ouvrage.dalle : null;
    const calques = JSON.stringify([VIS, RENDU, this.nuit, tauxVehicules()]), B = this.cadre(S), decor = JSON.stringify([B, S.vides, this.fini && [this.fini.cote, this.fini.montee, this.fini.niveaux, this.fini.liaisons, this.fini.acces], layout.pente && layout.pente.axe_route, calques, params.pente && params.pente_batis]), change = S !== vu.S || calques !== vu.calques;
    if (change) this.construire(S);
    // Pendant qu'on déplace le parc, le terrain, plus long à refaire, se recoupe dès que le doigt s'arrête.
    const sol = decor !== vu.decor || basemap !== vu.fond || (basemap && basemap.abords !== vu.abords); clearTimeout(this.pause);
    if (sol && poser) this.terrain(S, B); else if (sol) this.pause = setTimeout(() => EN3D && lay() && this.suivre(true), 150);
    Object.assign(vu, { S, calques }, sol && !poser ? {} : { decor, fond: basemap, abords: basemap && basemap.abords });
    const teinte = PARTIE + calques; if (change || teinte !== vu.teinte) this.eclairer(B); vu.teinte = teinte;
    const emprise = [...S.min, ...S.max, S.haut].join(); if (emprise !== vu.emprise && vu.emprise && !this.bouge) this.cadrer(true); vu.emprise = emprise;
    this.montrer(); this.rendre();
  }
  // Niveau affiché : ceux du dessus s'effacent, et avec eux les poutres qui les portent.
  montrer() {
    const a = nivActif(), { sol, surface } = this.rang, x = layout.ouvrage && a !== "eclate" ? etage() : null, haut = !nivListe().length || a === "eclate" || a === "surface" || (a === "dernier" && surface === null) ? Infinity : x ? x.de : a === "rdc" ? 0 : 1;
    // Parc enterré : un niveau profond se montre à la place de R-1, au fond de la fouille ; éclaté, sans le sol.
    this.leve = surface !== null && haut < surface ? this.S.niveaux[surface - 1].z - this.S.niveaux[haut].z : 0;
    for (const [n, g] of this.niveaux) { g.visible = surface !== null && n === sol ? a !== "eclate" : n <= haut; if (layout.ouvrage) for (const o of g.children) if (o.name === "poutre") o.visible = n < haut; }
    const dep = a === "eclate" ? 1 : 0; if (dep !== this.dep) { this.dep = dep; if (dep) setSel(null); this.cadrer(true); }
    this.r.shadowMap.needsUpdate = true;
  }
  // Éclaté : chaque niveau monte à la verticale jusqu'à découvrir en entier celui du dessous, l'un après l'autre.
  eclater(D) {
    const N = this.S.niveaux, K = N.length - 1, r = K > 0 ? Math.min(0.14, 0.45 / K) : 0;
    for (const [n, g] of this.niveaux) { const k = lisse(Math.min(1, Math.max(0, (D - (K - n) * r) / (1 - K * r)))); g.position.z = N[n] ? (n * this.ecart - N[n].z + N[0].z) * k + (this.leve || 0) * (1 - k) : 0; }
    this.decor.visible = D < 0.02; this.soleil.shadow.intensity = (RENDUS[RENDU](this.nuit).ombre || 0) * (1 - D); // un niveau écarté ne fait pas d'ombre à celui du dessous
  }
  eclairer(B) {
    const T = this.T, R = RENDUS[RENDU](this.nuit), papier = R.papier;
    const choisies = (partie() || {}).mats || [];
    for (const [nom, m] of this.mats) m.color.set(choisies.includes(nom) ? C.accent : papier ? AU_TRAIT[+this.nuit][nom] || papier : MATIERES[nom]);
    for (const [nom, m] of this.plumes) { const fine = nom === "courbe" || nom === "cadastre"; m.color.set(nom === "marque" ? R.marque : fine || nom === "maitresse" ? R[nom === "cadastre" ? "cadastre" : "courbe"] : nom === "limite" ? C["parcel-edge"] : R.arete); m.linewidth = nom === "limite" ? 1.4 : nom === "maitresse" ? 1.3 : R.plumes[nom] || (papier ? 0.7 : 1); m.opacity = ["fort", "moyen", "fin"].includes(nom) ? R.opacite : fine && RENDU === "photo" ? 0.5 : 1; }
    this.s.background = new T.Color(C.ground);
    // Au trait, une lumière égale partout : les faces n'ont que la couleur du papier.
    this.ciel.intensity = papier ? Math.PI : R.ciel; this.ciel.groundColor.set(papier ? 0xFFFFFF : R.bas); this.soleil.visible = !papier; this.soleil.intensity = R.soleil || 0;
    const c = [(B[0] + B[2]) / 2, (B[1] + B[3]) / 2], D = Math.hypot(B[2] - B[0], B[3] - B[1]) / 2 + 14, z = this.sol(...c), o = this.soleil.shadow.camera;
    this.soleil.target.position.set(...c, z); this.soleil.position.set(c[0] - D, c[1] - D * 0.55, z + D * 1.6); // ouest-sud-ouest, assez haut
    Object.assign(o, { left: -D, right: D, top: D, bottom: -D, near: 0.5, far: D * 4 }); o.updateProjectionMatrix();
  }

  // ---------------------------------------------------------------- caméra : axonométrie ; point visé, pixels par mètre, azimut, hauteur, décalage de l'image
  axes() { const { az, el } = this.vue, e = Math.min(1.5705, el), c = Math.cos(az), s = Math.sin(az); return { d: [c, s, 0], h: [-s * Math.sin(e), c * Math.sin(e), Math.cos(e)], fr: [-s * Math.cos(e), c * Math.cos(e), -Math.sin(e)] }; }
  placer() {
    const v = this.vue, { h, fr } = this.axes(), c = this.cam; c.position.set(v.x - fr[0] * 1500, v.y - fr[1] * 1500, v.z - fr[2] * 1500); c.up.set(...h); c.lookAt(v.x, v.y, v.z);
    c.left = (-this.w / 2 + v.mx) / v.s; c.right = (this.w / 2 + v.mx) / v.s; c.top = (this.h / 2 - v.my) / v.s; c.bottom = (-this.h / 2 - v.my) / v.s; c.updateProjectionMatrix();
    if (this.S) this.eclater(v.dep);
  }
  taille() { this.w = this.cv.clientWidth || 1; this.h = this.cv.clientHeight || 1; this.r.setSize(this.w, this.h, false); if (this.soin) this.soin.setSize(this.w, this.h); }
  // À la demande : image simple pendant un mouvement, occlusion ambiante au repos.
  rendre() {
    clearTimeout(this.repos); if (this.image || !EN3D) return;
    this.image = requestAnimationFrame((t) => {
      this.image = 0; const c = this.cible;
      if (c) { c.t0 ??= t; const k = Math.min(1, (t - c.t0) / c.ms), e = lisse(k); for (const q in c.vers) this.vue[q] = q === "s" ? c.de.s * (c.vers.s / c.de.s) ** e : c.de[q] + (c.vers[q] - c.de[q]) * e; if (k >= 1) { this.cible = null; c.fin && c.fin(); } else this.rendre(); }
      this.placer(); this.r.render(this.s, this.cam); relier(); this.tracerFile(); if (!this.cible && RENDU !== "trait") this.repos = setTimeout(() => this.soigner(), 140);
    });
  }
  soigner() {
    if (!EN3D || this.image || this.cible) return; const T = this.T;
    if (!this.soin) {
      this.soin = new T.EffectComposer(this.r, new T.WebGLRenderTarget(1, 1, { type: T.HalfFloatType, samples: 4 })); this.soin.setPixelRatio(this.r.getPixelRatio()); this.soin.addPass(new T.RenderPass(this.s, this.cam));
      const ao = new T.GTAOPass(this.s, this.cam, this.w, this.h); ao.blendIntensity = 0.85; ao.updateGtaoMaterial({ radius: 1.2, distanceExponent: 1.5, thickness: 1.5, scale: 1, samples: 16 });
      const rendu = ao.render.bind(ao), traits = (v) => this.s.traverse((o) => { if (o.name === "trait") o.visible = v; }); ao.render = (...a) => { traits(false); rendu(...a); traits(true); }; // les traits n'entrent pas dans le calcul
      this.soin.addPass(ao); this.soin.addPass(new T.OutputPass()); this.soin.setSize(this.w, this.h);
    }
    this.soin.render();
  }
  aller(vers, ms, fin) { if (!ms || matchMedia("(prefers-reduced-motion: reduce)").matches) { Object.assign(this.vue, vers); this.cible = null; fin && fin(); } else this.cible = { de: { ...this.vue }, vers, ms, fin }; this.rendre(); }
  // La pose qui montre la même chose que le plan : à la verticale, le nord en haut, à la même échelle.
  aplomb() { const m = toW(this.w / 2, this.h / 2); return { x: m[0], y: m[1], z: this.sol(...m), s: view.s, az: Math.round(this.vue.az / (2 * Math.PI)) * 2 * Math.PI, el: 1.5705, mx: 0, my: 0, dep: 0 }; }
  // L'étude entière dans la partie libre de l'écran : en pente vue depuis l'aval, sinon du sud-ouest. Déployée, sous l'angle courant.
  cadrer(anime) {
    const S = this.S; if (!S) return; this.bouge = false; // l'étude reste cadrée tant que la vue n'est pas déplacée à la main
    const p = layout.pente, z = (q) => (S.ngf ? q[2] : this.au(q[0], q[1])), dep = +(nivActif() === "eclate"), D = (n) => (p ? p.niveaux[n].dalle : layout.ouvrage.dalle), coins = [[S.min[0], S.min[1]], [S.max[0], S.min[1]], [S.max[0], S.max[1]], [S.min[0], S.max[1]]], P = [];
    if (p) { for (const n of p.niveaux) n.dalle.forEach((c, i) => P.push([...c, n.altitudes[i] + 1.5])); for (const c of p.poteaux) P.push([...c.p, c.bas]); if (p.rampe) for (const c of p.rampe.contour) P.push([...c, p.rampe.altitudes[0]]); }
    else if (!dep && enterre()) for (const c of D(0)) P.push([...c, z(c) - enterre().profondeur], [...c, z(c) + 2]);
    else if (!dep) for (const c of layout.ouvrage ? D(0) : [...outline(), ...coins.filter((c) => pointInPoly(c, outline()))]) P.push([...c, z(c)], [...c, z(c) + S.haut]); // un silo remplit l'écran, un parc de surface montre sa parcelle
    let az = -0.62; // en pente, l'aval est en q[3] − q[0] ; éclaté, le grand côté est presque à l'horizontale
    if (p) { const [o, , , f] = p.niveaux[0].dalle; az = Math.atan2(f[0] - o[0], -(f[1] - o[1])) + 0.42; }
    else if (dep) { const [a, b] = D(0).map((q, i, F) => [q, F[(i + 1) % F.length]]).sort(([a, b], [c, d]) => Math.hypot(d[0] - c[0], d[1] - c[1]) - Math.hypot(b[0] - a[0], b[1] - a[1]))[0], u = Math.atan2(b[1] - a[1], b[0] - a[0]) - 0.42; az = u - Math.round((u - az) / Math.PI) * Math.PI; }
    az += Math.round((this.vue.az - az) / (2 * Math.PI)) * 2 * Math.PI;
    const a = freeArea(4, 3, 14), avant = this.vue, el = enterre() ? PLONGE : PENCHE; this.vue = { ...avant, az, el }; const { d, h } = this.axes(); this.vue = avant;
    if (dep) { // écart : la plus grande hauteur d'un plateau à l'écran
      const N = S.niveaux, plat = (q) => [q[0] * d[0] + q[1] * d[1], q[0] * h[0] + q[1] * h[1]]; let e = 0;
      for (const n of N.keys()) { const F = D(n).map(plat), x = F.map((q) => q[0]), [u, v] = [Math.min(...x), Math.max(...x)]; for (let i = 1; i < 40; i++) { const c = u + (v - u) * i / 40, Y = F.flatMap((q, k) => { const s = F[(k + 1) % F.length]; return (q[0] > c) === (s[0] > c) ? [] : [q[1] + (s[1] - q[1]) * (c - q[0]) / (s[0] - q[0])]; }); e = Math.max(e, Math.max(...Y) - Math.min(...Y)); } }
      this.ecart = (e + 4) / h[2]; for (const n of N.keys()) for (const c of D(n)) P.push([...c, (S.ngf ? 0 : z(c)) + N[0].z + n * this.ecart + 1.5]);
    }
    const sc = (u, v) => u[0] * v[0] + u[1] * v[1] + u[2] * v[2], X = P.map((q) => sc(q, d)), Y = P.map((q) => sc(q, h)), [ax, bx, ay, by] = [Math.min(...X), Math.max(...X), Math.min(...Y), Math.max(...Y)], c0 = P[0], c = c0.map((v, i) => v + d[i] * ((ax + bx) / 2 - X[0]) + h[i] * ((ay + by) / 2 - Y[0]));
    this.aller({ x: c[0], y: c[1], z: c[2], s: 0.94 * Math.min((a.x1 - a.x0) / (bx - ax), (a.y1 - a.y0) / (by - ay)), az, el, mx: this.w / 2 - (a.x0 + a.x1) / 2, my: this.h / 2 - (a.y0 + a.y1) / 2, dep }, anime ? 900 : 0);
  }

  // Point visible d'une matière qui rend `loin` le plus petit, à l'écran ; à défaut, un point caché.
  ancre(noms, dedans, loin) {
    const T = this.T, V = new T.Vector3(), M = new T.Matrix4(), L = []; if (!this.S) return null; this.placer(); this.cam.updateMatrixWorld();
    for (const g of this.niveaux.values()) if (g.visible) for (const o of g.children) if (noms.includes(o.name) && o.visible) {
      const P = o.geometry.attributes.position, n = o.isInstancedMesh ? o.count : P.count, pas = Math.max(1, Math.floor(n / 240) * 3 || 3);
      for (let i = 0; i + (o.isInstancedMesh ? 0 : 2) < n; i += o.isInstancedMesh ? 1 : pas) {
        if (o.isInstancedMesh) { o.getMatrixAt(i, M); V.setFromMatrixPosition(M); } else V.set(0, 0, 0).add(new T.Vector3().fromBufferAttribute(P, i)).add(new T.Vector3().fromBufferAttribute(P, i + 1)).add(new T.Vector3().fromBufferAttribute(P, i + 2)).divideScalar(3);
        V.z += g.position.z; V.project(this.cam); const s = [(V.x + 1) / 2 * this.w, (1 - V.y) / 2 * this.h]; if (dedans(s)) L.push({ d: loin(s), s });
      }
    }
    L.sort((a, b) => a.d - b.d); // huit essais au plus : le tracé suit la vue pendant qu'elle tourne
    for (let k = 0; k < 8 && k < L.length; k++) { const { s } = L[Math.floor(k * L.length / 8)]; if (noms.includes(this.sous(...s)[0])) return s; }
    return L.length ? L[0].s : null;
  }
  // Matières sous un point de l'écran, de la plus proche à la plus lointaine.
  sous(x, y) {
    const R = this.rayon ||= new this.T.Raycaster(); this.placer(); this.cam.updateMatrixWorld(); R.setFromCamera(new this.T.Vector2(x / this.w * 2 - 1, 1 - y / this.h * 2), this.cam);
    return R.intersectObjects([...this.niveaux.values()].filter((g) => g.visible).flatMap((g) => g.children).filter((o) => o.isMesh && o.name !== "trait" && o.visible), false).map((h) => h.object.name);
  }
  // Partie sous un point de la page.
  toucher(x, y) { const b = this.cv.getBoundingClientRect(); for (const m of this.sous(x - b.left, y - b.top)) { const id = partieDe(m === "marque" ? "place" : m); if (id) return id; } return null; }

  // ---------------------------------------------------------------- façade d'un parc en pente : le trait du plan, lisible par-dessus l'ouvrage
  // Ses bouts et l'entrée, à l'altitude du plateau haut ; rien quand les niveaux sont écartés.
  file() {
    if (!fileOn() || this.vue.dep > 0.02) return null; const { file, porte, niveaux: [n] } = pte(), [p, q] = n.dalle, [zp, zq] = n.altitudes, u = [q[0] - p[0], q[1] - p[1]], l2 = u[0] ** 2 + u[1] ** 2 || 1;
    return [...file, porte].map((m) => [...m, zp + (zq - zp) * ((m[0] - p[0]) * u[0] + (m[1] - p[1]) * u[1]) / l2 + 0.3]);
  }
  ecran(p) { const v = this.vue, { d, h } = this.axes(), q = [p[0] - v.x, p[1] - v.y, p[2] - v.z], sc = (a) => a[0] * q[0] + a[1] * q[1] + a[2] * q[2]; return [sc(d) * v.s + this.w / 2 - v.mx, this.h / 2 - v.my - sc(h) * v.s]; }
  tracerFile() {
    const g = $("#file3d"), F = this.file(); g.toggleAttribute("hidden", !F); if (!F) return;
    const [a, b, e] = F.map((p) => this.ecran(p)), v = versAval(), f = this.ecran([F[2][0] + v[0], F[2][1] + v[1], F[2][2]]), k = drag && drag.en3d && drag.kind === "fbout" ? drag.hit.k : -1, [t1, t2, c1, c2, m] = g.children;
    for (const t of [t1, t2]) for (const [n, x] of [["x1", a[0]], ["y1", a[1]], ["x2", b[0]], ["y2", b[1]]]) t.setAttribute(n, x);
    [[c1, a], [c2, b]].forEach(([c, p], i) => { c.setAttribute("cx", p[0]); c.setAttribute("cy", p[1]); c.setAttribute("r", i === k ? 12 : 9); });
    m.setAttribute("transform", `translate(${e[0]} ${e[1]}) rotate(${Math.atan2(f[1] - e[1], f[0] - e[0]) * 180 / Math.PI})`); m.classList.toggle("on", !!sel && sel.type === "file");
  }
  // Ce qui se prend du trait sous un point de la page, et à quelle altitude.
  prise(x, y) { const F = this.file(), b = this.cv.getBoundingClientRect(), hit = F && priseFile([x - b.left, y - b.top], F.map((p) => this.ecran(p))); return hit && { hit, z: F[hit.kind === "fbout" ? hit.k : 2][2] }; }
  saisir(x, y) {
    const { hit, z } = this.prise(x, y) || {}, w = hit && this.point(x, y, z); if (!w) return false;
    drag = { ...prendreFile(hit, w), en3d: true, z, sp: [x, y] }; return true;
  }
  tirer(x, y) {
    if (!drag.moved && Math.hypot(x - drag.sp[0], y - drag.sp[1]) < 4) return; const w = this.point(x, y, drag.z); if (!w) return;
    if (!drag.moved) setSel({ type: "file" }); drag.moved = true; tirerFile(drag, w); updateSelbar(); requestSolve(true);
  }
  lacher() { const d = drag; drag = null; if (d.moved) { solve(false); poserFile(d); commit(); markMine(); } else setSel({ type: "file" }); this.rendre(); }

  // ---------------------------------------------------------------- gestes : un doigt tourne, deux doigts déplacent, zooment et pivotent
  point(px, py, z = this.vue.z) { // sur le plan horizontal du point visé, ou à l'altitude `z`
    const b = this.cv.getBoundingClientRect(), v = this.vue, { d, h, fr } = this.axes(); if (fr[2] > -0.03) return null;
    const u = (px - b.left - this.w / 2 + v.mx) / v.s, w = (this.h / 2 - (py - b.top) - v.my) / v.s, t = (z - v.z - h[2] * w) / fr[2]; return [v.x + d[0] * u + h[0] * w + fr[0] * t, v.y + d[1] * u + h[1] * w + fr[1] * t];
  }
  glisser(de, vers) { const a = this.point(...de), b = this.point(...vers); if (a && b) { this.vue.x += a[0] - b[0]; this.vue.y += a[1] - b[1]; } }
  zoomer(k, p) { const a = this.point(...p); this.vue.s = Math.min(200, Math.max(0.4, this.vue.s / k)); const b = this.point(...p); if (a && b) { this.vue.x += a[0] - b[0]; this.vue.y += a[1] - b[1]; } }
  tourner(da, de) { this.vue.az += da; this.vue.el = Math.min(1.5705, Math.max(0.06, this.vue.el + de)); }
  gestes() {
    const D = new Map(), cv = this.cv, paire = () => { const [a, b] = [...D.values()]; return { l: Math.hypot(a[0] - b[0], a[1] - b[1]), a: Math.atan2(b[1] - a[1], b[0] - a[0]), m: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2] }; };
    cv.addEventListener("pointerdown", (e) => {
      closeMenus(); if (drag && drag.en3d) { if (drag.moved) return; D.set(this.tient, drag.sp); drag = null; } // un second doigt posé d'emblée zoome ; le parc déjà en mouvement, il ne compte pas
      cv.setPointerCapture(e.pointerId); this.cible = null; this.bouge = true; if (!D.size && !e.button && this.saisir(e.clientX, e.clientY)) { this.tient = e.pointerId; return; }
      D.set(e.pointerId, [e.clientX, e.clientY, e.button || e.shiftKey]); this.appui = D.size === 1 && !e.button ? [e.clientX, e.clientY] : null;
    });
    cv.addEventListener("pointermove", (e) => {
      if (drag && drag.en3d) { if (e.pointerId === this.tient) this.tirer(e.clientX, e.clientY); return; }
      const p = D.get(e.pointerId); if (!p) { if (e.pointerType === "mouse") cv.classList.toggle("prise", !!this.prise(e.clientX, e.clientY)); return; } const q = [e.clientX, e.clientY, p[2]];
      if (D.size === 1) { D.set(e.pointerId, q); if (p[2]) this.glisser(p, q); else this.tourner((p[0] - q[0]) * 0.006, (q[1] - p[1]) * 0.005); }
      else if (D.size === 2) { const a = paire(); D.set(e.pointerId, q); const b = paire(); this.glisser(a.m, b.m); this.zoomer(a.l / Math.max(1, b.l), b.m); this.tourner(Math.atan2(Math.sin(b.a - a.a), Math.cos(b.a - a.a)), 0); }
      this.rendre();
    });
    for (const n of ["pointerup", "pointercancel"]) cv.addEventListener(n, (e) => { if (drag && drag.en3d) { if (e.pointerId === this.tient) this.lacher(); return; } if (n === "pointerup" && D.size === 1 && this.appui && Math.hypot(e.clientX - this.appui[0], e.clientY - this.appui[1]) < 5) { setSel(null); const id = this.toucher(e.clientX, e.clientY); if (id) ouvrirPartie(id); else fermerPartie(); } D.delete(e.pointerId); });
    cv.addEventListener("contextmenu", (e) => e.preventDefault());
    cv.addEventListener("wheel", (e) => { e.preventDefault(); this.cible = null; this.bouge = true; this.zoomer(Math.exp(e.deltaY * (e.deltaMode ? 0.04 : 0.0012)), [e.clientX, e.clientY]); this.rendre(); }, { passive: false });
    cv.addEventListener("keydown", (e) => { const k = { ArrowLeft: [-0.1, 0], ArrowRight: [0.1, 0], ArrowUp: [0, 0.08], ArrowDown: [0, -0.08] }[e.key], z = { "+": 0.9, "-": 1.1 }[e.key]; if (!k && !z) return; e.preventDefault(); e.stopPropagation(); this.bouge = true; if (k) this.tourner(...k); else this.vue.s /= z; this.rendre(); });
  }
}

const lisse = (t) => (t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2);

// ---------------------------------------------------------------- bascule entre le plan et la 3D
async function chargerTrois() {
  const M = await Promise.all(["", "/addons/lines/LineSegments2.js", "/addons/lines/LineSegmentsGeometry.js", "/addons/lines/LineMaterial.js", "/addons/postprocessing/EffectComposer.js", "/addons/postprocessing/RenderPass.js", "/addons/postprocessing/GTAOPass.js", "/addons/postprocessing/OutputPass.js"].map((f) => import("three" + f)));
  return Object.assign({}, ...M);
}
async function ouvrir3D() {
  const b = $("#b-3d"); if (EN3D || b.getAttribute("aria-busy") === "true" || !layout || layout.error) return;
  if (!vue3) {
    b.setAttribute("aria-busy", "true");
    try {
      const T = await chargerTrois().catch(() => { toast("La vue 3D a besoin d'une connexion internet à sa première ouverture"); });
      if (T) vue3 = new Vue3D(T, $("#vue3d"));
    } catch (e) { toast("Cet appareil n'affiche pas la 3D"); }
    b.removeAttribute("aria-busy"); if (!vue3) return;
  }
  closeMenus(); setMode("edit"); EN3D = true; nivPlan = NIV; NIV = "dernier"; vue3.dep = 0;
  document.body.classList.add("en3d"); updateCoupe(); commandes3D(); vue3.taille();
  solve(false); vue3.suivre(); Object.assign(vue3.vue, vue3.aplomb(), { az: 0 }); vue3.cadrer(true);
}
function quitter3D(anime) {
  if (!EN3D) return;
  const fin = () => { EN3D = false; NIV = nivPlan; document.body.classList.remove("en3d"); commandes3D(); updateNiv(); updateCoupe(); redraw(); };
  if (anime) vue3.aller(vue3.aplomb(), 500, fin); else fin();
}
// Ce qui se dessine sur le plan attend le retour au plan.
function commandes3D() { $("#b-add").disabled = EN3D; $("#b-gir").disabled = EN3D || !!params.pente; majVues(); majRendu(); syncDressUI(); updateParties(); }
function majRendu() { const photo = baseShown() && basemap.img && !basemap.tainted; if (RENDU === "photo" && !photo) RENDU = "maquette"; for (const b of document.querySelectorAll("#rendu button")) { b.setAttribute("aria-pressed", String(b.dataset.r === RENDU)); b.hidden = b.dataset.r === "photo" && !photo; } }
for (const b of document.querySelectorAll("#rendu button")) b.addEventListener("click", () => { RENDU = b.dataset.r; try { localStorage.setItem("parkimo.rendu", RENDU); } catch (e) { /* stockage indisponible */ } majRendu(); redraw(); });
