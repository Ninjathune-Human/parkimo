// ============================================================================
// Vue 3D des trois types d'étude : la scène décrite par le moteur (src/scene.rs), posée sur le relief
// et rendue par three.js, chargé à la première ouverture. La vue ne décide rien : elle suit le plan.
// ============================================================================
const TROIS = "https://cdn.jsdelivr.net/npm/three@0.187.0/build/three.module.js";
let EN3D = false, vue3 = null, nivPlan = NIV, coupePlan = null;

const TEINTES = {
  terrain: 0xC9D3BD, terre: 0xB9A987, enrobe: 0x747B7D, place: 0x82898B, plante: 0x9DBD8B, noue: 0x86AE86, bassin: 0x94B7A6, trottoir: 0xD3D0C6,
  batiment: 0xF1EFE8, acrotere: 0xDEDBD1, porte: 0x3A4446, auvent: 0xC9CDCB, dalle: 0xDAD8D0, poteau: 0xE4E1D8, poutre: 0xE4E1D8, mur: 0xCFCABD,
  noyau: 0xD5D0C4, garde_corps: 0xEDEBE4, garde: 0x3A4446, ombriere: 0x2E4058, rampe: 0x747B7D, marque: 0xFAFBFA, voisin: 0xECE9E1, borne: 0x2E9C63,
  carrosserie: 0xFFFFFF, vitrage: 0x20282B, tronc: 0x6D5A46, feuillage: 0x7F9A68,
};
const PEINTS = { enrobe: 1, place: 2, noue: 2, marque: 4 }; // posés sur un sol : avancés d'autant de crans
const ARETES = new Set(["batiment", "acrotere", "dalle", "poteau", "poutre", "noyau", "garde_corps", "voisin", "ombriere"]);
const SUR_PLACE = new Set(["batiment", "acrotere", "porte", "auvent", "poteau"]); // d'aplomb, même sur un sol en pente
const HAUTEUR_VOISIN = 6; // m, faute de la connaître
const MAILLE = 2; // m : maille des triangles couchés sur le relief

class Vue3D {
  constructor(T, cv) {
    this.T = T; this.cv = cv; this.tactile = matchMedia("(pointer: coarse)").matches;
    const r = this.r = new T.WebGLRenderer({ canvas: cv, antialias: true, powerPreference: "high-performance" });
    r.setPixelRatio(Math.min(devicePixelRatio || 1, 2)); r.shadowMap.enabled = true; r.shadowMap.type = T.PCFShadowMap; r.shadowMap.autoUpdate = false;
    this.s = new T.Scene(); this.cam = new T.PerspectiveCamera(30, 1, 1, 4000);
    this.ciel = new T.HemisphereLight(0xEAF2F5, 0xA39A86, 1.15); this.soleil = new T.DirectionalLight(0xFFF1DC, 2.7);
    const c = this.tactile ? 2048 : 4096; Object.assign(this.soleil, { castShadow: true }); this.soleil.shadow.mapSize.set(c, c); this.soleil.shadow.bias = -0.0005; this.soleil.shadow.normalBias = 0.05;
    this.decor = new T.Group(); this.parc = new T.Group(); this.s.add(this.ciel, this.soleil, this.soleil.target, this.decor, this.parc);
    this.mats = new Map(); this.vu = {}; this.vue = { x: 0, y: 0, z: 0, d: 100, az: 0, el: 1.5, mx: 0, my: 0 };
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
  // Sous un plan calculé à plat, les creux et bosses de moins de quelques mètres sont lissés.
  solDoux(x, y) { let z = 0; for (const [a, b] of [[0, 0], [2, 0], [-2, 0], [0, 2], [0, -2], [1.5, 1.5], [-1.5, 1.5], [1.5, -1.5], [-1.5, -1.5]]) z += this.sol(x + a, y + b); return z / 9; }

  // ---------------------------------------------------------------- maillage
  matiere(nom) {
    if (!this.mats.has(nom)) this.mats.set(nom, new this.T.MeshLambertMaterial({ color: TEINTES[nom] ?? nom, side: this.T.DoubleSide, polygonOffset: true, polygonOffsetFactor: 0, polygonOffsetUnits: -40 * (PEINTS[nom] || 0) }));
    return this.mats.get(nom);
  }
  // Triangles d'un prisme : dessus, dessous, côtés ; le dessus seul si `z0` manque.
  prisme(t, R, z0, z1) {
    const { Vector2, ShapeUtils } = this.T, P = R.flat(), V = R.map((r) => r.map((p) => new Vector2(p[0], p[1])));
    for (const f of ShapeUtils.triangulateShape(V[0], V.slice(1))) for (const z of z0 === null ? [z1] : [z1, z0]) for (const i of f) t.push(P[i][0], P[i][1], z);
    if (z0 === null) return;
    for (const r of R) r.forEach((a, i) => { const b = r[(i + 1) % r.length]; this.quad(t, [...a, z0], [...b, z0], [...b, z1], [...a, z1]); });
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
  // Le sol lissé, en facettes sur une maille commune : ce qui est couché dessus reste parallèle, sans se traverser.
  drape(x, y) {
    const i = Math.floor(x / MAILLE), j = Math.floor(y / MAILLE), s = x / MAILLE - i, t = y / MAILLE - j, N = this.noeuds, z = (a, b) => { const k = (i + a) * 65536 + j + b; let v = N.get(k); if (v === undefined) N.set(k, v = this.solDoux((i + a) * MAILLE, (j + b) * MAILLE)); return v; };
    const o = z(1, 0), n = z(0, 1); if (s + t <= 1) { const c = z(0, 0); return c + (o - c) * s + (n - c) * t; } const c = z(1, 1); return c + (n - c) * (1 - s) + (o - c) * (1 - t);
  }
  // Pose des triangles : décalés de `z` d'un bloc, ou recoupés selon la maille puis couchés sur le sol.
  poser(t, z) {
    if (z !== "relief") { if (z) for (let i = 2; i < t.length; i += 3) t[i] += z; return t; }
    // Partie d'un polygone convexe où `f` reste du bon côté de `borne`.
    const garder = (P, f, borne, sens) => P.flatMap((p, i) => {
      const q = P[(i + 1) % P.length], u = (f(p) - borne) * sens, v = (f(q) - borne) * sens, m = u / (u - v);
      return [...(u > -1e-9 ? [p] : []), ...(Math.abs(u) > 1e-9 && Math.abs(v) > 1e-9 && u * v < 0 ? [p.map((c, n) => c + (q[n] - c) * m)] : [])];
    });
    const out = [], tranches = (P, f, suite) => {
      const F = P.map(f), k0 = Math.floor(Math.min(...F) + 1e-9), k1 = Math.max(k0 + 1, Math.ceil(Math.max(...F) - 1e-9));
      if (k1 === k0 + 1) return suite(P);
      for (let k = k0; k < k1; k++) { const Q = garder(garder(P, f, k, 1), f, k + 1, -1); if (Q.length > 2) suite(Q); }
    };
    for (let i = 0; i < t.length; i += 9) tranches([t.slice(i, i + 3), t.slice(i + 3, i + 6), t.slice(i + 6, i + 9)], (p) => p[0] / MAILLE, (P) => tranches(P, (p) => p[1] / MAILLE, (Q) => tranches(Q, (p) => (p[0] + p[1]) / MAILLE, (R) => { for (let k = 2; k < R.length; k++) for (const p of [R[0], R[k - 1], R[k]]) out.push(p[0], p[1], p[2] + this.drape(p[0], p[1])); })));
    return out;
  }
  maille(nom, t, pose) {
    const T = this.T, g = new T.BufferGeometry(), G = new T.Group(); g.setAttribute("position", new T.Float32BufferAttribute(t, 3)); g.computeVertexNormals();
    // Couché sur le relief : éclairé selon la pente du sol, sans facettes.
    if (pose === "relief") { const N = g.attributes.normal, h = MAILLE; for (let i = 0, k = 0; i < N.count; i++, k += 3) if (Math.abs(N.getZ(i)) > 0.5) { const x = t[k], y = t[k + 1], a = this.drape(x - h, y) - this.drape(x + h, y), b = this.drape(x, y - h) - this.drape(x, y + h), l = Math.hypot(a, b, 2 * h); N.setXYZ(i, a / l, b / l, 2 * h / l); } }
    const m = new T.Mesh(g, this.matiere(nom)); m.receiveShadow = true; m.castShadow = !PEINTS[nom] && nom !== "terrain" && nom !== "terre"; G.add(m); G.name = nom;
    if (ARETES.has(nom)) G.add(new T.LineSegments(new T.EdgesGeometry(g, 25), this.trait ||= new T.LineBasicMaterial({ color: 0x1B2624, transparent: true, opacity: 0.32 })));
    return G;
  }
  // Chaussée ou terre : surface continue, éclairée sans facettes.
  nappe(n) {
    const T = this.T, g = new T.BufferGeometry(), I = []; g.setAttribute("position", new T.Float32BufferAttribute(n.points.flat(), 3));
    for (let i = 0; i + n.nx < n.points.length; i++) if ((i + 1) % n.nx) I.push(i, i + 1, i + n.nx + 1, i, i + n.nx + 1, i + n.nx);
    g.setIndex(I); g.computeVertexNormals(); const m = new T.Mesh(g, this.matiere(n.matiere)); m.receiveShadow = true; return m;
  }
  vider(g) { g.traverse((o) => { if (o.geometry && !o.userData.garde) o.geometry.dispose(); if (o.isInstancedMesh) o.dispose(); if (o.userData.texture) { o.material.map.dispose(); o.material.dispose(); } }); g.clear(); }

  // ---------------------------------------------------------------- l'étude
  construire(S) {
    this.vider(this.parc); this.S = S;
    // En pente, l'ouvrage est donné en altitudes ; un parc de surface suit le relief ; un silo est posé à plat, à l'altitude moyenne de son terrain.
    const dalle = layout.ouvrage && layout.ouvrage.dalle, lots = new Map();
    this.pose = S.ngf || !this.relief ? 0 : dalle ? dalle.reduce((s, p) => s + this.sol(p[0], p[1]), 0) / dalle.length : "relief";
    const lot = (niveau, nom, pose = this.pose) => { const k = niveau + "|" + nom + "|" + pose; if (!lots.has(k)) lots.set(k, { niveau, nom, pose, t: [] }); return lots.get(k).t; };
    const local = (p) => (this.pose === "relief" ? this.drape(p[0], p[1]) : this.pose), centre = (P) => P.reduce((c, p) => [c[0] + p[0] / P.length, c[1] + p[1] / P.length], [0, 0]);
    for (const v of S.volumes) {
      const aplomb = this.pose === "relief" && SUR_PLACE.has(v.matiere);
      this.prisme(lot(v.niveau, v.matiere, aplomb ? local(centre(v.anneaux[0])) : this.pose), v.anneaux, v.matiere === "terrain" ? null : v.z0 - (v.matiere === "batiment" ? 3 : 0), v.z1);
    }
    for (const b of S.blocs) this.piece(lot(b.niveau, b.matiere), b.bas, b.haut);
    const lisses = [];
    for (const n of S.nappes) { if (n.matiere === "enrobe" || n.matiere === "terre") { lisses.push(n); continue; } const t = lot(n.niveau, n.matiere), P = n.points; for (let i = 0; i + n.nx < P.length; i++) if ((i + 1) % n.nx) this.quad(t, P[i], P[i + 1], P[i + n.nx + 1], P[i + n.nx]); }
    for (const g of S.gardes) this.gardeCorps(lot(g.niveau, "garde"), g.axe);
    for (const r of S.rampes) this.ruban(lot(r.niveau, "rampe"), r);
    this.places(S, lot);
    for (const f of S.fleches) this.fleche(lot(0, "marque"), f);
    this.niveaux = new Map();
    const groupe = (n) => { if (!this.niveaux.has(n)) { const g = new this.T.Group(); this.niveaux.set(n, g); this.parc.add(g); } return this.niveaux.get(n); };
    for (const { niveau, nom, pose, t } of lots.values()) if (t.length) groupe(niveau).add(this.maille(nom, this.poser(t, pose), pose));
    for (const n of lisses) groupe(n.niveau).add(this.nappe(n));
    if (VIS.vehicules) for (const n of new Set(S.places.map((p) => p.niveau))) this.voitures(S.places.map((p, i) => [p, i]).filter(([p]) => p.niveau === n), local, groupe(n));
    if (VIS.arbres) this.arbres(S.arbres.map((a) => ({ ...a, z: a.z + local(a.p) })), groupe(0));
  }
  // Fonds, marquages, hachures et bornes.
  places(S, lot) {
    const { pmr, irve } = C, teinte = [null, pmr, irve, C["pmr-irve"]], bande = (t, a, b, w) => { const l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1, n = [-(b[1] - a[1]) / l * w / 2, (b[0] - a[0]) / l * w / 2]; this.quad(t, [a[0] - n[0], a[1] - n[1], a[2]], [b[0] - n[0], b[1] - n[1], b[2]], [b[0] + n[0], b[1] + n[1], b[2]], [a[0] + n[0], a[1] + n[1], a[2]]); };
    const mi = (a, b, k) => a.map((v, i) => v + (b[i] - v) * k), leve = (p, e) => [p[0], p[1], p[2] + e];
    for (const p of S.places) {
      const Q = p.q.map((q, i) => [q[0], q[1], p.z[i]]), m = lot(p.niveau, "marque");
      this.quad(lot(p.niveau, "place"), ...Q.map((q) => leve(q, 0.005)));
      if (p.k) { const t = lot(p.niveau, teinte[p.k]), [a, b, c, d] = Q.map((q) => leve(q, 0.012)), k = 0.08; this.quad(t, mi(mi(a, b, k), mi(d, c, k), k), mi(mi(b, a, k), mi(c, d, k), k), mi(mi(c, d, k), mi(b, a, k), k), mi(mi(d, c, k), mi(a, b, k), k)); PEINTS[teinte[p.k]] = 3; }
      for (const [a, b] of [[0, 3], [1, 2], [0, 1]]) bande(m, leve(Q[a], 0.018), leve(Q[b], 0.018), 0.1);
      if (p.borne) { const c = mi(mi(Q[0], Q[1], 0.5), mi(Q[3], Q[2], 0.5), 0.03); this.tige(lot(p.niveau, "borne"), c, leve(c, 1.35), 0.12); }
    }
    for (const z of S.zebras) { const [a, b, c, d] = z.map((q) => leve(q, 0.018)), t = lot(S.ngf && S.niveaux.length > 1 && z[0][2] > S.niveaux[1].z - 1 ? 1 : 0, "marque"); for (let k = 0.06; k < 0.98; k += 0.12) bande(t, mi(a, d, k), mi(b, c, Math.min(1, k + 0.12)), 0.1); }
  }
  // Rampe de silo : dalle balayée le long de son axe.
  ruban(t, r) {
    const A = r.axe, w = r.largeur / 2, bord = A.map((p, i) => { const a = A[Math.max(0, i - 1)], b = A[Math.min(A.length - 1, i + 1)], l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1, n = [-(b[1] - a[1]) / l * w, (b[0] - a[0]) / l * w]; return [[p[0] - n[0], p[1] - n[1], p[2]], [p[0] + n[0], p[1] + n[1], p[2]]]; });
    const sous = (p) => [p[0], p[1], p[2] - 0.25];
    for (let i = 1; i < A.length; i++) { const [a, b] = bord[i - 1], [d, c] = bord[i]; this.piece(t, [a, b, c, d].map(sous), [a, b, c, d]); }
  }
  fleche(t, f) {
    const a = f.a * Math.PI / 180, c = Math.cos(a), s = Math.sin(a), P = [[-1.2, -0.08], [0.2, -0.08], [0.2, -0.38], [1.2, 0], [0.2, 0.38], [0.2, 0.08], [-1.2, 0.08]].map(([x, y]) => [f.p[0] + x * c - y * s, f.p[1] + x * s + y * c, f.z + 0.018]);
    this.quad(t, P[0], P[1], P[5], P[6]); t.push(...P[2], ...P[3], ...P[4]);
  }
  // Berlines sur sept places sur dix, toujours les mêmes ; inclinées avec le sol.
  voitures(L, local, G) {
    const T = this.T, h = (i) => { const s = Math.sin(i * 127.1 + 11.7) * 43758.5453; return s - Math.floor(s); };
    const O = L.filter(([, i]) => h(i * 3.1 + 7) < 0.7); if (!O.length) return;
    const profil = (P, l) => new T.ExtrudeGeometry(new T.Shape(P.map((p) => new T.Vector2(p[0], p[1]))), { depth: l, bevelEnabled: true, bevelSize: 0.06, bevelThickness: 0.08, bevelSegments: 1 }).translate(0, 0, -l / 2).rotateX(Math.PI / 2);
    this.caisse ||= [profil([[-2.15, 0.28], [2.12, 0.28], [2.18, 0.62], [2.05, 0.82], [1.15, 0.94], [-1.95, 0.98], [-2.18, 0.8]], 1.62), profil([[-1.75, 0.98], [1.1, 0.94], [0.35, 1.42], [-0.9, 1.47], [-1.45, 1.38]], 1.36)];
    const teintes = [0xF2F2EE, 0x2D3436, 0x8D979B, 0xB9C0C2, 0x7D2F25, 0x33506B, 0xD9D3C4], m = new T.Matrix4(), k = new T.Color(), V = (a, b) => new T.Vector3(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    this.caisse.forEach((g, v) => {
      const I = new T.InstancedMesh(g, this.matiere(v ? "vitrage" : "carrosserie"), O.length); I.userData.garde = true; I.castShadow = I.receiveShadow = true;
      O.forEach(([p, i], j) => {
        const Q = p.q.map((q, n) => [q[0], q[1], p.z[n] + local(q)]), c = [0, 1, 2].map((n) => (Q[0][n] + Q[1][n] + Q[2][n] + Q[3][n]) / 4), x = V(Q[0], Q[3]).normalize(), z = x.clone().cross(V(Q[0], Q[1])).normalize(); if (z.z < 0) z.negate();
        if (h(i + 40) < 0.25) x.negate();
        I.setMatrixAt(j, m.makeBasis(x, z.clone().cross(x), z).setPosition(c[0], c[1], c[2] + 0.02)); if (!v) I.setColorAt(j, k.set(teintes[Math.floor(h(i * 7) * teintes.length)]));
      });
      G.add(I);
    });
  }
  arbres(A, G) {
    if (!A.length) return;
    const T = this.T, m = new T.Matrix4(), s = new T.Vector3();
    this.arbre ||= [new T.CylinderGeometry(0.12, 0.18, 1, 6).rotateX(Math.PI / 2).translate(0, 0, 0.5), new T.IcosahedronGeometry(1, 1).translate(0, 0, 0)];
    this.arbre.forEach((g, k) => {
      const I = new T.InstancedMesh(g, this.matiere(k ? "feuillage" : "tronc"), A.length); I.userData.garde = true; I.castShadow = true;
      A.forEach((a, i) => { const c = (a.h - 1.8) / 2; m.makeRotationZ(i * 2.4).scale(k ? s.set(a.r, a.r, c) : s.set(1, 1, a.h - c)).setPosition(a.p[0], a.p[1], a.z + (k ? a.h - c : -0.1)); I.setMatrixAt(i, m); });
      G.add(I);
    });
  }

  // ---------------------------------------------------------------- terrain et abords
  cadre(S) {
    const P = [...outline(), S.min, S.max], c = (i, f) => f(...P.map((p) => p[i])), marge = baseShown() ? 45 : 10, b = [c(0, Math.min), c(1, Math.min), c(0, Math.max), c(1, Math.max)].map((v, i) => (i < 2 ? Math.floor((v - marge) / 5) : Math.ceil((v + marge) / 5)) * 5), r = baseShown() && basemap.rect;
    return r ? [Math.max(b[0], r.x0), Math.max(b[1], r.y0), Math.min(b[2], r.x1), Math.min(b[3], r.y1)] : b;
  }
  terrain(S, B) {
    this.vider(this.decor);
    const T = this.T, [x0, y0, x1, y1] = B, w = x1 - x0, h = y1 - y0, pas = this.relief ? Math.max(1, Math.sqrt(w * h / (this.tactile ? 25000 : 50000))) : Math.max(w, h), nx = Math.ceil(w / pas), ny = Math.ceil(h / pas);
    const g = new T.PlaneGeometry(w, h, nx, ny), P = g.attributes.position; let bas = Infinity;
    for (let i = 0; i < P.count; i++) { const x = P.getX(i) + x0 + w / 2, y = P.getY(i) + y0 + h / 2, z = this.sol(x, y); bas = Math.min(bas, z); P.setXYZ(i, x, y, z); }
    g.computeVertexNormals(); this.pied = bas - (this.relief ? 5 : 1.5);
    const tx = new T.CanvasTexture(this.peindre(S, B)); tx.colorSpace = T.SRGBColorSpace; tx.anisotropy = 8;
    const m = new T.Mesh(g, new T.MeshLambertMaterial({ map: tx, alphaTest: 0.5, side: T.DoubleSide })); m.userData.texture = true; m.receiveShadow = m.castShadow = true; this.decor.add(m);
    // Tranche de la maquette, et raccord entre le terrain et une étude calculée à plat.
    const t = [], jupe = (a, b, z) => { const n = Math.max(1, Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / pas)); for (let i = 0; i < n; i++) { const [p, q] = [i / n, (i + 1) / n].map((k) => [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]); this.quad(t, [...p, z(p)], [...q, z(q)], [...q, this.sol(...q)], [...p, this.sol(...p)]); } };
    const tour = (F, z) => F.forEach((a, i) => jupe(a, F[(i + 1) % F.length], z));
    tour([[x0, y0], [x1, y0], [x1, y1], [x0, y1]], () => this.pied);
    if (this.relief && !S.ngf) tour(outline(), (p) => (this.pose === "relief" ? this.drape(...p) : this.pose));
    this.decor.add(this.maille("terre", t));
    // Limite de la parcelle, relevée du sol.
    const F = outline(), L = []; F.forEach((a, i) => { const b = F[(i + 1) % F.length], n = Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1])); for (let k = 0; k < n; k++) { const p = [a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n]; L.push(new T.Vector3(...p, Math.max(this.sol(...p), S.ngf || !this.relief ? -Infinity : this.pose === "relief" ? this.drape(...p) : this.pose) + 0.12)); } });
    const l = new T.LineLoop(new T.BufferGeometry().setFromPoints(L), this.limite ||= new T.LineDashedMaterial({ color: 0x1B2624, dashSize: 1.6, gapSize: 1 })); l.computeLineDistances(); this.decor.add(l);
    if (VIS.bati && baseShown()) this.voisins(S, B);
  }
  // Bâtiments existants, sauf ceux que l'étude remplace.
  voisins(S, B) {
    const ab = basemap.abords && basemap.abords.batis, F = ab && ab.length ? ab : basemap.layers.bati || [], P = outline(), t = [], garder = params.pente && params.pente_batis !== false;
    for (const f of F) {
      if (f.bb[0] < B[0] || f.bb[1] < B[1] || f.bb[2] > B[2] || f.bb[3] > B[3]) continue;
      if (!garder && pointInPoly([(f.bb[0] + f.bb[2]) / 2, (f.bb[1] + f.bb[3]) / 2], P)) continue;
      for (const R of f.polys) { const z = Math.min(...R[0].map((p) => this.sol(p[0], p[1]))); this.prisme(t, R, z - 0.5, z + (+(f.p && f.p.hauteur) || HAUTEUR_VOISIN)); }
    }
    if (t.length) this.decor.add(this.maille("voisin", t));
  }
  // Le sol vu du dessus : photo ou couleur, routes, courbes de niveau, parcelles ; troué sous l'étude.
  peindre(S, B) {
    const [x0, y0, x1, y1] = B, k = Math.min((this.tactile ? 2048 : 4096) / Math.max(x1 - x0, y1 - y0), 16), c = document.createElement("canvas"), g = c.getContext("2d"), b = baseShown() ? basemap : null;
    c.width = Math.round((x1 - x0) * k); c.height = Math.round((y1 - y0) * k);
    const X = (x) => (x - x0) * k, Y = (y) => (y1 - y) * k, ligne = (P, f) => { P.forEach((p, i) => (i ? g.lineTo(X(p[0]), Y(p[1])) : g.moveTo(X(p[0]), Y(p[1])))); if (f) g.closePath(); }, plume = (couleur, w, a = 1) => { g.strokeStyle = couleur; g.lineWidth = Math.max(1, w * k); g.globalAlpha = a; g.stroke(); g.globalAlpha = 1; };
    g.fillStyle = "#C9D3BD"; g.fillRect(0, 0, c.width, c.height); g.lineJoin = g.lineCap = "round";
    const photo = b && VIS.photo && b.img && !b.tainted;
    if (photo) { g.globalAlpha = PHOTO_OPACITY; g.drawImage(b.img, X(b.rect.x0), Y(b.rect.y1), (b.rect.x1 - b.rect.x0) * k, (b.rect.y1 - b.rect.y0) * k); g.globalAlpha = 1; }
    else if (b && VIS.ovoirie) {
      if (b.occ) { g.beginPath(); for (const f of b.occ.voirie) for (const q of f.polys) for (const r of q) ligne(r, true); g.fillStyle = "#A4A9A6"; g.fill("evenodd"); }
      const R = b.abords ? b.abords.routes : layout.pente ? [{ axe: layout.pente.axe_route, largeur: layout.pente.route[0] }] : [];
      for (const r of R) { g.beginPath(); ligne(r.axe); plume("#747B7D", r.largeur); }
    }
    if (b && VIS.courbes && b.contours) for (const q of b.contours.courbes) { g.beginPath(); ligne(q.p, q.f); plume(photo ? "#FFFFFF" : "#6E6A52", q.m ? 0.22 : 0.1, q.m ? 0.6 : 0.35); }
    if (b && VIS.parcelles) { g.beginPath(); for (const f of b.layers.parcelles) for (const q of f.polys) for (const r of q) ligne(r, true); plume(C.cad, 0.12, 0.7); }
    g.globalCompositeOperation = "destination-out"; for (const v of S.vides) { g.beginPath(); ligne(v, true); g.fill(); } g.globalCompositeOperation = "source-over";
    return c;
  }

  // ---------------------------------------------------------------- suivi du plan
  suivre() {
    const S = layout.scene, relief = baseShown() && basemap.relief || null, vu = this.vu; if (!S) return;
    if (relief !== this.relief) { this.relief = relief; if (relief) { const c = relief.z.filter((z) => z >= 0); this.moyen = c.reduce((s, z) => s + z, 0) / c.length / 100; } this.noeuds = new Map(); vu.S = null; }
    const calques = JSON.stringify([VIS, PHOTO_OPACITY, C.ground]), B = this.cadre(S), decor = JSON.stringify([B, S.vides, layout.pente && layout.pente.axe_route, calques, params.pente && params.pente_batis]), change = S !== vu.S || calques !== vu.calques;
    if (change) this.construire(S);
    if (decor !== vu.decor || basemap !== vu.fond || (basemap && basemap.abords !== vu.abords) || this.pose !== vu.pose) this.terrain(S, B);
    Object.assign(vu, { S, calques, decor, fond: basemap, abords: basemap && basemap.abords, pose: this.pose });
    if (change) this.eclairer(B, S);
    const emprise = [...S.min, ...S.max, S.haut].join(); if (emprise !== vu.emprise && vu.emprise && !this.bouge) this.cadrer(true); vu.emprise = emprise;
    this.montrer(); this.rendre();
  }
  // Niveau affiché : ceux du dessus s'effacent, et avec eux les poutres qui les portent.
  montrer() {
    const a = nivActif(), haut = !nivListe().length || a === "dernier" ? Infinity : a === "rdc" ? 0 : 1;
    for (const [n, g] of this.niveaux) { g.visible = n <= haut; if (layout.ouvrage) for (const o of g.children) if (o.name === "poutre") o.visible = n < haut; }
    this.r.shadowMap.needsUpdate = true;
  }
  eclairer(B, S) {
    const fond = new this.T.Color(C.ground), nuit = fond.g < 0.2;
    this.s.background = fond; this.ciel.intensity = nuit ? 0.75 : 1.15; this.soleil.intensity = nuit ? 2.1 : 2.7;
    const c = [(B[0] + B[2]) / 2, (B[1] + B[3]) / 2], D = Math.hypot(B[2] - B[0], B[3] - B[1]) / 2 + 6, z = this.sol(...c), o = this.soleil.shadow.camera;
    this.soleil.target.position.set(...c, z); this.soleil.position.set(c[0] - D * 1.35, c[1] - D * 1.0, z + D * 1.75);
    Object.assign(o, { left: -D, right: D, top: D, bottom: -D, near: D * 0.4, far: D * 5 }); o.updateProjectionMatrix();
    this.limite && this.limite.color.set(C["parcel-edge"]);
  }

  // ---------------------------------------------------------------- caméra : point visé, distance, azimut, hauteur, décalage de l'image
  placer() {
    const v = this.vue, e = Math.min(1.5705, v.el), c = this.cam;
    c.position.set(v.x + Math.sin(v.az) * Math.cos(e) * v.d, v.y - Math.cos(v.az) * Math.cos(e) * v.d, v.z + Math.sin(e) * v.d); c.up.set(-Math.sin(v.az) * Math.sin(e), Math.cos(v.az) * Math.sin(e), Math.cos(e));
    c.position.z = Math.max(c.position.z, this.sol(c.position.x, c.position.y) + 1.6); c.lookAt(v.x, v.y, v.z); // jamais sous le terrain
    c.near = Math.max(0.5, v.d * 0.04); c.far = v.d * 4 + 600; c.setViewOffset(this.w, this.h, v.mx, v.my, this.w, this.h);
  }
  taille() { this.w = this.cv.clientWidth || 1; this.h = this.cv.clientHeight || 1; this.r.setSize(this.w, this.h, false); this.cam.aspect = this.w / this.h; }
  rendre() {
    if (this.image || !EN3D) return;
    this.image = requestAnimationFrame((t) => {
      this.image = 0; const c = this.cible;
      if (c) { c.t0 ??= t; const k = Math.min(1, (t - c.t0) / c.ms), e = k < 0.5 ? 4 * k ** 3 : 1 - (2 - 2 * k) ** 3 / 2; for (const q in c.vers) this.vue[q] = c.de[q] + (c.vers[q] - c.de[q]) * e; if (k >= 1) { this.cible = null; c.fin && c.fin(); } else this.rendre(); }
      this.placer(); this.r.render(this.s, this.cam);
    });
  }
  aller(vers, ms, fin) { if (!ms || matchMedia("(prefers-reduced-motion: reduce)").matches) { Object.assign(this.vue, vers); this.cible = null; fin && fin(); } else this.cible = { de: { ...this.vue }, vers, ms, fin }; this.rendre(); }
  // La pose qui montre la même chose que le plan : à la verticale, le nord en haut, à la même échelle.
  aplomb() { const m = toW(this.w / 2, this.h / 2); return { x: m[0], y: m[1], z: this.sol(...m), d: this.h / (2 * view.s * Math.tan(Math.PI / 12)), az: Math.round(this.vue.az / (2 * Math.PI)) * 2 * Math.PI, el: 1.5705, mx: 0, my: 0 }; }
  // L'étude entière dans la partie libre de l'écran : en pente vue depuis l'aval, sinon du sud-ouest.
  cadrer(anime) {
    const S = this.S; if (!S) return; this.bouge = false; // l'étude reste cadrée tant que la vue n'est pas déplacée à la main
    const p = layout.pente, z = (q) => (S.ngf ? q[2] : this.pose === "relief" ? this.drape(q[0], q[1]) : this.pose), P = [];
    for (const q of p ? [...p.niveaux.flatMap((n) => n.dalle.map((c, i) => [...c, n.altitudes[i]])), ...p.poteaux.map((c) => [...c.p, c.bas]), ...(p.rampe ? p.rampe.contour.map((c) => [...c, p.rampe.altitudes[0]]) : [])] : outline().flatMap((c) => [c, c])) P.push([q[0], q[1], z(q)]);
    if (!p) { const h = this.pose === "relief" || !S.ngf ? S.haut : 0; for (const q of [[S.min[0], S.min[1]], [S.max[0], S.min[1]], [S.max[0], S.max[1]], [S.min[0], S.max[1]]]) if (pointInPoly(q, outline())) P.push([...q, z(q) + h]); if (layout.ouvrage) for (const q of layout.ouvrage.dalle) P.push([...q, z(q) + S.haut]); }
    let az = -0.62; if (p) { const [o, , , f] = p.niveaux[0].dalle; az = Math.atan2(f[0] - o[0], -(f[1] - o[1])) + 0.42; } // l'aval est en q[3] − q[0]
    const a = freeArea(4, 3, 14), e = p ? 0.5 : 0.62, el = e, fr = [-Math.sin(az) * Math.cos(e), Math.cos(az) * Math.cos(e), -Math.sin(e)], d = [Math.cos(az), Math.sin(az), 0], h = [-Math.sin(az) * Math.sin(e), Math.cos(az) * Math.sin(e), Math.cos(e)], sc = (u, v) => u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    const t = Math.tan(Math.PI / 12) / this.h * 0.94, tx = t * (a.x1 - a.x0), ty = t * (a.y1 - a.y0); let c = [0, 1, 2].map((i) => P.reduce((s, q) => s + q[i], 0) / P.length), D = 60;
    for (let n = 0; n < 14; n++) {
      const Q = P.map((q) => { const r = q.map((v, i) => v - c[i]), f = D + sc(r, fr); return [sc(r, d) / f, sc(r, h) / f]; }), x = Q.map((q) => q[0]), y = Q.map((q) => q[1]), [ax, bx, ay, by] = [Math.min(...x), Math.max(...x), Math.min(...y), Math.max(...y)];
      c = c.map((v, i) => v + (d[i] * (ax + bx) / 2 + h[i] * (ay + by) / 2) * D); D *= Math.max((bx - ax) / 2 / tx, (by - ay) / 2 / ty) * 0.8 + 0.2;
    }
    const tours = Math.round((this.vue.az - az) / (2 * Math.PI)) * 2 * Math.PI;
    this.aller({ x: c[0], y: c[1], z: c[2], d: D, az: az + tours, el, mx: this.w / 2 - (a.x0 + a.x1) / 2, my: this.h / 2 - (a.y0 + a.y1) / 2 }, anime ? 800 : 0);
  }

  // ---------------------------------------------------------------- gestes : un doigt tourne, deux doigts déplacent, zooment et pivotent
  point(px, py) { // sur le plan horizontal du point visé
    this.placer(); this.cam.updateMatrixWorld(); this.cam.updateProjectionMatrix();
    const b = this.cv.getBoundingClientRect(), k = new this.T.Raycaster(); k.setFromCamera(new this.T.Vector2((px - b.left) / b.width * 2 - 1, 1 - (py - b.top) / b.height * 2), this.cam);
    const { origin: o, direction: d } = k.ray; if (d.z > -0.03) return null; const t = (this.vue.z - o.z) / d.z; return [o.x + d.x * t, o.y + d.y * t];
  }
  glisser(de, vers) { const a = this.point(...de), b = this.point(...vers); if (a && b) { this.vue.x += a[0] - b[0]; this.vue.y += a[1] - b[1]; } }
  zoomer(k, p) { const a = this.point(...p); this.vue.d = Math.min(1500, Math.max(12, this.vue.d * k)); const b = this.point(...p); if (a && b) { this.vue.x += a[0] - b[0]; this.vue.y += a[1] - b[1]; } }
  tourner(da, de) { this.vue.az += da; this.vue.el = Math.min(1.5705, Math.max(0.06, this.vue.el + de)); }
  gestes() {
    const D = new Map(), cv = this.cv, paire = () => { const [a, b] = [...D.values()]; return { l: Math.hypot(a[0] - b[0], a[1] - b[1]), a: Math.atan2(b[1] - a[1], b[0] - a[0]), m: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2] }; };
    cv.addEventListener("pointerdown", (e) => { closeMenus(); cv.setPointerCapture(e.pointerId); D.set(e.pointerId, [e.clientX, e.clientY, e.button || e.shiftKey]); this.cible = null; this.bouge = true; });
    cv.addEventListener("pointermove", (e) => {
      const p = D.get(e.pointerId); if (!p) return; const q = [e.clientX, e.clientY, p[2]];
      if (D.size === 1) { D.set(e.pointerId, q); if (p[2]) this.glisser(p, q); else this.tourner((p[0] - q[0]) * 0.006, (q[1] - p[1]) * 0.005); }
      else if (D.size === 2) { const a = paire(); D.set(e.pointerId, q); const b = paire(); this.glisser(a.m, b.m); this.zoomer(a.l / Math.max(1, b.l), b.m); this.tourner(Math.atan2(Math.sin(b.a - a.a), Math.cos(b.a - a.a)), 0); }
      this.rendre();
    });
    for (const n of ["pointerup", "pointercancel"]) cv.addEventListener(n, (e) => D.delete(e.pointerId));
    cv.addEventListener("contextmenu", (e) => e.preventDefault());
    cv.addEventListener("wheel", (e) => { e.preventDefault(); this.cible = null; this.bouge = true; this.zoomer(Math.exp(e.deltaY * (e.deltaMode ? 0.04 : 0.0012)), [e.clientX, e.clientY]); this.rendre(); }, { passive: false });
    cv.addEventListener("keydown", (e) => { const k = { ArrowLeft: [-0.1, 0], ArrowRight: [0.1, 0], ArrowUp: [0, 0.08], ArrowDown: [0, -0.08] }[e.key], z = { "+": 0.9, "-": 1.1 }[e.key]; if (!k && !z) return; e.preventDefault(); e.stopPropagation(); this.bouge = true; if (k) this.tourner(...k); else this.vue.d *= z; this.rendre(); });
  }
}

// ---------------------------------------------------------------- bascule entre le plan et la 3D
async function ouvrir3D() {
  const b = $("#b-3d"); if (EN3D || b.getAttribute("aria-busy") === "true" || !layout || layout.error) return;
  if (!vue3) {
    b.setAttribute("aria-busy", "true");
    try {
      const T = await import(TROIS).catch(() => { toast("La vue 3D a besoin d'une connexion internet à sa première ouverture"); });
      if (T) vue3 = new Vue3D(T, $("#vue3d"));
    } catch (e) { toast("Cet appareil n'affiche pas la 3D"); }
    b.removeAttribute("aria-busy"); if (!vue3) return;
  }
  closeMenus(); setMode("edit"); EN3D = true; nivPlan = NIV; NIV = "dernier";
  coupePlan = $("#coupe-head").getAttribute("aria-expanded"); $("#coupe-head").setAttribute("aria-expanded", "false"); // l'écran à la maquette, la coupe reste à portée
  document.body.classList.add("en3d"); b.setAttribute("aria-pressed", "true"); commandes3D(); vue3.taille();
  solve(false); vue3.suivre(); Object.assign(vue3.vue, vue3.aplomb(), { az: 0 }); vue3.cadrer(true);
}
function quitter3D(anime) {
  if (!EN3D) return;
  const fin = () => { EN3D = false; NIV = nivPlan; $("#coupe-head").setAttribute("aria-expanded", coupePlan); document.body.classList.remove("en3d"); $("#b-3d").setAttribute("aria-pressed", "false"); commandes3D(); updateNiv(); updateCoupe(); redraw(); };
  if (anime) vue3.aller(vue3.aplomb(), 500, fin); else fin();
}
// Ce qui se dessine sur le plan attend le retour au plan.
function commandes3D() { $("#b-add").disabled = EN3D; $("#b-mod").disabled = $("#b-gir").disabled = EN3D || !!params.pente; }
$("#b-3d").addEventListener("click", () => (EN3D ? quitter3D(true) : ouvrir3D()));
