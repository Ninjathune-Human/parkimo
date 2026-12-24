//! Le parc retenu, décrit en volumes pour la vue 3D : plateaux, poutres, poteaux, mur, rampe, route
//! élargie, terre creusée. Altitudes NGF ; le niveau 0 est le plus bas.

use super::parc::{esquisse::*, Parc, PointRampe, Usage};
use super::p2;
use crate::geom::V2;
use crate::model::{Layout, P2};
use crate::scene::{r3, Bloc, Garde, Matiere, Nappe, Niveau, Place, Scene, P3};

/// Détails de représentation (m) : largeur des poutres, rive des plateaux, joint de dilatation.
const POUTRE_LARGEUR: f64 = 0.34;
const RIVE: (f64, f64) = (0.50, 0.12);
const JOINT: f64 = 0.015;
/// Semelle : demi-côté et épaisseur.
const SEMELLE: (f64, f64) = (0.45, 0.50);
/// Tablier de la rampe, bordure de son trottoir, parois qui retiennent la terre.
const TABLIER: f64 = 0.35;
const BORDURE: f64 = 0.13;
const PAROI: f64 = 0.22;
/// Chaussée posée sur le terrain ou sur la dalle.
const CHAUSSEE: f64 = 0.03;
/// Sol fini : débord sous le terrain naturel, qui cache le raccord entre les deux.
const DEBORD: f64 = 0.35;
/// Vide au-delà duquel un garde-corps borde la rampe.
const CHUTE: f64 = 0.50;

struct Dessin<'a> {
    x: &'a Parc<'a>,
    s: Scene,
}

fn p3(q: V2, z: f64) -> P3 {
    [r3(q.x), r3(q.y), r3(z)]
}

/// Point de la rampe, décalé de `k` vers la gauche et de `dz` vers le haut.
fn cote(q: &PointRampe, k: f64, dz: f64) -> P3 {
    p3(q.p + q.u.left() * k, q.z + dz)
}

impl Dessin<'_> {
    fn p(&self, s: f64, d: f64, z: f64) -> P3 {
        p3(self.x.cadre.pos(s, d), z)
    }

    /// Pièce posée dans le repère du parc, entre deux surfaces.
    fn piece(&mut self, matiere: Matiere, niveau: u32, [s0, s1, d0, d1]: [f64; 4], bas: impl Fn(f64, f64) -> f64, haut: impl Fn(f64, f64) -> f64) {
        if s1 - s0 < 0.01 || d1 - d0 < 0.01 {
            return;
        }
        let coins = [(s0, d0), (s1, d0), (s1, d1), (s0, d1)];
        let bloc = Bloc { matiere, niveau, bas: coins.map(|(s, d)| self.p(s, d, bas(s, d))), haut: coins.map(|(s, d)| self.p(s, d, haut(s, d))) };
        self.s.blocs.push(bloc);
    }

    /// Paroi entre deux points, épaisse de `PAROI` vers `n` : pied et tête à chaque bout.
    fn paroi(&mut self, a: V2, b: V2, pied: [f64; 2], tete: [f64; 2], n: V2) {
        let (c, d) = (b + n * PAROI, a + n * PAROI);
        let anneau = |[za, zb]: [f64; 2]| [p3(a, za), p3(b, zb), p3(c, zb), p3(d, za)];
        self.s.blocs.push(Bloc { matiere: Matiere::Mur, niveau: 0, bas: anneau(pied), haut: anneau(tete) });
    }

    fn garde(&mut self, niveau: u32, axe: Vec<P3>) {
        if axe.len() > 1 {
            self.s.gardes.push(Garde { axe, niveau });
        }
    }

    fn nappe(&mut self, matiere: Matiere, nx: usize, points: Vec<P3>) {
        self.s.nappes.push(Nappe { matiere, nx, points, niveau: 0 });
    }

    /// Un plateau : dalle, poutres, rives, voies, garde-corps ; ouvert au droit de l'escalier.
    fn plateau(&mut self, k: usize) {
        let x = self.x;
        let (n, c, l) = (&x.plateaux[k], x.cadre, x.cadre.l);
        let (niveau, large) = ((x.plateaux.len() - 1 - k) as u32, n.largeur);
        let z = |s: f64, d: f64| x.z(k, s, d);
        let bas = k == 1;
        let tremie = (k == 0).then(|| x.marches()).flatten().map(|(s0, d0, giron, m)| (s0 - 0.05, (d0 + giron * m as f64 + 0.15).min(large)));

        let bords: Vec<f64> = x.joints.iter().map(|&i| c.portique(i)).chain([l]).collect();
        let mut debut = 0.0;
        for (i, &fin) in bords.iter().enumerate() {
            let dernier = i + 1 == bords.len();
            let fin = if dernier { l } else { fin - JOINT };
            let mut dalle = |s0: f64, s1: f64, d0: f64, d1: f64| self.piece(Matiere::Dalle, niveau, [s0, s1, d0, d1], |s, d| z(s, d) - DALLE, z);
            match tremie.filter(|_| dernier) {
                Some((s, d)) => {
                    dalle(debut, s, 0.0, large);
                    dalle(s, l, 0.0, 0.3);
                    dalle(s, l, d, large);
                }
                None => dalle(debut, fin, 0.0, large),
            }
            debut = fin + 2.0 * JOINT;
        }
        for i in 0..=c.trames {
            let s = c.portique(i);
            for s in if x.joints.contains(&i) { vec![s - 0.25, s + 0.25] } else { vec![s] } {
                let e = POUTRE_LARGEUR / 2.0;
                self.piece(Matiere::Poutre, niveau, [s - e, s + e, 0.0, large - 0.12], |s, d| z(s, d) - n.poutre, |s, d| z(s, d) - DALLE);
            }
        }
        let rive = |s: f64, d: f64| z(s, d) - RIVE.0;
        let dessus = |s: f64, d: f64| z(s, d) + RIVE.1;
        self.piece(Matiere::Dalle, niveau, [0.0, l, large - 0.12, large + 0.10], rive, dessus);
        // Le pignon d'arrivée de la rampe reste ouvert.
        if !(bas && x.rampe.is_some()) {
            self.piece(Matiere::Dalle, niveau, [-0.10, 0.12, 0.0, large + 0.10], rive, dessus);
        }
        self.piece(Matiere::Dalle, niveau, [l - 0.12, l + 0.10, 0.0, large + 0.10], rive, dessus);
        for v in n.bandes.iter().filter(|b| b.voie) {
            let points = [(0.0, v.d0), (l, v.d0), (0.0, v.d1), (l, v.d1)].map(|(s, d)| self.p(s, d, z(s, d) + 0.01)).to_vec();
            self.s.nappes.push(Nappe { matiere: Matiere::Enrobe, nx: 2, points, niveau });
        }

        let pied = |s: f64, d: f64| self.p(s, d, z(s, d) + RIVE.1);
        let mut lignes = vec![vec![pied(0.0, large), pied(l, large)], vec![pied(l, large), pied(l, tremie.map_or(0.0, |t| t.1))]];
        match (bas && x.rampe.is_some(), n.bandes.iter().find(|b| b.voie)) {
            (true, Some(v)) => lignes.push(vec![pied(0.0, v.d1 + 0.1), pied(0.0, large)]),
            _ => lignes.push(vec![pied(0.0, 0.0), pied(0.0, large)]),
        }
        if let Some((s, d)) = tremie {
            lignes.push(vec![pied(s, 0.35), pied(s, d)]);
            lignes.push(vec![pied(l, d), pied(l, 0.3)]);
            if d < large - 0.2 {
                lignes.push(vec![pied(s, d), pied(l, d)]);
            }
        }
        for axe in lignes {
            self.garde(niveau, axe);
        }
    }

    /// Mur sous la route, poteaux et semelles, poteaux entre les deux plateaux, piles de la rampe.
    fn structure(&mut self) {
        let (x, l, e) = (self.x, self.x.cadre.l, self.x.gabarit.poteau / 2.0);
        let n = l.ceil() as usize;
        for i in 0..n {
            let (a, b) = (l * i as f64 / n as f64, l * (i + 1) as f64 / n as f64);
            let ([a0, a1], [b0, b1]) = (x.mur(a), x.mur(b));
            let entre = |va: f64, vb: f64| move |s: f64, _: f64| if s == a { va } else { vb };
            self.piece(Matiere::Mur, 0, [a, b, -MUR, 0.0], entre(a0 - 0.1, b0 - 0.1), entre(a1 + 0.02, b1 + 0.02));
        }
        for q in &x.poteaux {
            self.piece(Matiere::Poteau, 0, [q.s - e, q.s + e, q.d - e, q.d + e], |_, _| q.z0 - 0.3, |_, _| q.z1);
            if q.z1 - q.z0 > 0.4 {
                self.piece(Matiere::Mur, 0, [q.s - SEMELLE.0, q.s + SEMELLE.0, q.d - SEMELLE.0, q.d + SEMELLE.0], |_, _| q.z0 - SEMELLE.1, |_, _| q.z0 + 0.10);
            }
        }
        if let [haut, bas] = &x.plateaux[..] {
            let dessous = |s: f64, d: f64| x.z(0, s, d) - haut.poutre;
            for q in x.poteaux.iter().filter(|q| q.d < bas.largeur && haut.files.iter().any(|f| (f - q.d).abs() < 0.01)) {
                self.piece(Matiere::Poteau, 1, [q.s - e, q.s + e, q.d - e, q.d + e], |s, d| x.z(1, s, d), dessous);
            }
        }
        for &(q, z0, z1) in &x.piles {
            let (u, v) = (x.cadre.u * e, x.cadre.v * e);
            let coins = [q - u - v, q + u - v, q + u + v, q - u + v];
            self.s.blocs.push(Bloc { matiere: Matiere::Poteau, niveau: 0, bas: coins.map(|p| p3(p, z0 - 0.4)), haut: coins.map(|p| p3(p, z1)) });
        }
    }

    /// Sol fini sous le parc, et parois là où il est creusé.
    fn sol(&mut self) {
        let (x, l, large) = (self.x, self.x.cadre.l, self.x.largeur());
        let (ns, nd) = ((l / 0.8).ceil() as usize, (large / 0.6).ceil() as usize);
        let (ds, dd) = (l / ns as f64, large / nd as f64);
        // Une maille de plus sur trois côtés, glissée sous le terrain.
        let cran = |i: usize, n: usize, pas: f64| if i == 0 { (-DEBORD, true) } else if i > n + 1 { (n as f64 * pas + DEBORD, true) } else { ((i - 1) as f64 * pas, false) };
        let points = (1..=nd + 2)
            .flat_map(|j| (0..=ns + 2).map(move |i| (cran(i, ns, ds), cran(j, nd, dd))))
            .map(|((s, a), (d, b))| self.p(s, d, if a || b { x.naturel(s, d) - 0.25 } else { x.sol(s, d) }))
            .collect();
        self.nappe(Matiere::Terre, ns + 3, points);
        let mut bord = |a: (f64, f64), b: (f64, f64), n: V2| {
            let (na, nb, fa, fb) = (x.naturel(a.0, a.1), x.naturel(b.0, b.1), x.sol(a.0, a.1), x.sol(b.0, b.1));
            if na - fa > 0.05 || nb - fb > 0.05 {
                self.paroi(x.cadre.pos(a.0, a.1), x.cadre.pos(b.0, b.1), [fa - 0.1, fb - 0.1], [na + 0.12, nb + 0.12], n);
            }
        };
        for j in 0..nd {
            let (a, b) = (j as f64 * dd, (j + 1) as f64 * dd);
            bord((0.0, a), (0.0, b), x.cadre.u * -1.0);
            bord((l, a), (l, b), x.cadre.u);
        }
        for i in 0..ns {
            bord((i as f64 * ds, large), ((i + 1) as f64 * ds, large), x.cadre.v);
        }
    }

    /// Route élargie, puis trottoir jusqu'au parc ; chaussée d'un seul tenant quand les places se
    /// prennent depuis la route. Murets là où la terre remise dépasse du terrain.
    fn route(&mut self) {
        let x = self.x;
        let leve = |(q, z): (V2, f64)| p3(q, z + CHAUSSEE);
        self.nappe(Matiere::Enrobe, 2, x.raccords.iter().flat_map(|r| [leve(r.route), leve(r.elargie)]).collect());
        let rive = if x.entree.is_some() { Matiere::Trottoir } else { Matiere::Enrobe };
        self.nappe(rive, 2, x.raccords.iter().flat_map(|r| [leve(r.elargie), leve(r.rive)]).collect());
        for w in x.raccords.windows(2).filter(|w| w[1].s <= 0.0 || w[0].s >= x.cadre.l) {
            let (a, b) = (w[0].rive, w[1].rive);
            let (ta, tb) = (x.lieu.terrain.z(a.0), x.lieu.terrain.z(b.0));
            if (a.1 - ta).abs() + (b.1 - tb).abs() > 0.1 && (b.0 - a.0).len() > 0.05 {
                self.paroi(a.0, b.0, [ta.min(a.1) - 0.3, tb.min(b.1) - 0.3], [ta.max(a.1) + 0.08, tb.max(b.1) + 0.08], x.cadre.v);
            }
        }
        if let Some([a, b]) = x.entree {
            let pres = |s: f64| x.raccords.iter().min_by(|p, q| (p.s - s).abs().total_cmp(&(q.s - s).abs())).map(|r| r.elargie);
            if let (Some(p), Some(q)) = (pres(a - 1.0), pres(b + 1.0)) {
                let z = |s: f64| x.z(0, s, 0.0) + 0.05;
                let fond = x.plateaux[0].bandes[0].d1;
                let dalle = |s: f64, d: f64| self.p(s, d, x.z(0, s, d) + 0.01);
                let points = vec![p3(p.0, p.1 + 0.05), p3(q.0, q.1 + 0.05), self.p(a, 0.0, z(a)), self.p(b, 0.0, z(b)), dalle(a, 0.1), dalle(b, 0.1), dalle(a, fond), dalle(b, fond)];
                self.s.nappes.push(Nappe { matiere: Matiere::Enrobe, nx: 2, points, niveau: x.plateaux.len() as u32 - 1 });
            }
        }
    }

    /// Rampe : tablier, chaussée, trottoir, terre creusée dessous, parois et garde-corps.
    fn rampe(&mut self) {
        let x = self.x;
        let Some(r) = &x.rampe else { return };
        // Le trottoir est à l'intérieur du virage, du côté le plus large.
        let gauche = r.points.iter().any(|q| q.g > q.d + 1e-6);
        let w = x.lieu.trottoir;
        let bords = |q: &PointRampe| if gauche { (q.g, q.g - w, -q.d) } else { (-q.d, -q.d + w, q.g) };
        let t = |q: &V2| x.lieu.terrain.z(*q);
        self.nappe(Matiere::Rampe, 2, r.points.iter().flat_map(|q| { let b = bords(q); [cote(q, b.1, 0.01), cote(q, b.2, 0.01)] }).collect());
        self.nappe(Matiere::Trottoir, 3, r.points.iter().flat_map(|q| { let b = bords(q); [cote(q, b.0, BORDURE), cote(q, b.1, BORDURE), cote(q, b.1, 0.0)] }).collect());
        // Tablier : un côté, le dessous, l'autre côté.
        self.nappe(Matiere::Dalle, 4, r.points.iter().flat_map(|q| { let b = bords(q); [cote(q, b.0, BORDURE), cote(q, b.0, -TABLIER), cote(q, b.2, -TABLIER), cote(q, b.2, RIVE.1)] }).collect());
        const TRAVERS: usize = 7;
        let sol = r.points.iter().flat_map(|q| {
            (0..TRAVERS + 2).map(move |j| {
                let bord = j == 0 || j > TRAVERS;
                let k = if j == 0 { -q.d - DEBORD } else if bord { q.g + DEBORD } else { -q.d + (q.g + q.d) * (j - 1) as f64 / (TRAVERS - 1) as f64 };
                let p = q.p + q.u.left() * k;
                p3(p, if bord { t(&p) - 0.25 } else { t(&p).min(q.z - TABLIER - 0.05) })
            })
        });
        self.nappe(Matiere::Terre, TRAVERS + 2, sol.collect());
        for sens in [1.0, -1.0] {
            let bord = |q: &PointRampe| q.p + q.u.left() * if sens > 0.0 { q.g } else { -q.d };
            let mut suite: Vec<P3> = Vec::new();
            for (i, q) in r.points.iter().enumerate() {
                let (p, tz) = (bord(q), t(&bord(q)));
                if q.s > 1.0 && q.z - tz > CHUTE {
                    suite.push(p3(p, q.z + RIVE.1));
                } else {
                    self.garde(0, std::mem::take(&mut suite));
                }
                let Some(a) = i.checked_sub(1).map(|i| &r.points[i]) else { continue };
                let (pa, ta) = (bord(a), t(&bord(a)));
                if tz > q.z + 0.05 || ta > a.z + 0.05 {
                    self.paroi(pa, p, [a.z - TABLIER, q.z - TABLIER], [a.z.max(ta) + 0.15, q.z.max(tz) + 0.15], q.u.left() * sens);
                }
            }
            self.garde(0, suite);
        }
    }

    /// Escalier du niveau bas, marche par marche.
    fn escalier(&mut self) {
        let x = self.x;
        let Some((s0, d0, giron, n)) = x.marches() else { return };
        let (s1, z, h) = (x.cadre.l - 0.05, x.z(0, s0, 0.0), x.etage / n as f64);
        for i in 1..n {
            let (d, t) = (d0 + (i - 1) as f64 * giron, z - i as f64 * h);
            self.piece(Matiere::Dalle, 0, [s0, s1, d, d + giron], |_, _| t - 0.32, |_, _| t);
        }
        let pied = |i: usize| self.p(s0, d0 + i as f64 * giron, z - i as f64 * h);
        let axe = vec![pied(0), pied(n - 1)];
        self.garde(0, axe);
    }
}

pub fn scene(x: &Parc, lay: &Layout) -> Scene {
    let mut v = Dessin { x, s: Scene { ngf: true, ..Default::default() } };
    let (l, large, c) = (x.cadre.l, x.largeur(), x.cadre);
    v.s.vides = vec![[(0.0, 0.0), (l, 0.0), (l, large), (0.0, large)].iter().map(|&(s, d)| p2(c.pos(s, d))).collect::<Vec<P2>>(), x.elargissement().into_iter().map(p2).collect()];
    v.s.vides.extend(x.rampe.as_ref().map(|r| r.contour(0.0).into_iter().map(p2).collect()));
    v.sol();
    v.route();
    v.rampe();
    v.structure();
    v.escalier();
    let mut rang = 0;
    for (k, n) in x.plateaux.iter().enumerate() {
        v.plateau(k);
        let niveau = (x.plateaux.len() - 1 - k) as u32;
        for q in &n.places {
            let (poly, z) = (x.poly(q).0.map(p2), [(q.s, q.fond), (q.s + q.l, q.fond), (q.s + q.l, q.front), (q.s, q.front)].map(|(s, d)| r3(x.z(k, s, d) + 0.01)));
            if q.usage == Usage::Retournement {
                v.s.zebras.push([0, 1, 2, 3].map(|i| [poly[i][0], poly[i][1], z[i]]));
                continue;
            }
            let st = &lay.stalls[rang];
            v.s.places.push(Place { q: poly, z, k: st.k, borne: st.e, niveau });
            rang += 1;
        }
        v.s.niveaux.insert(0, Niveau { z: r3(x.z(k, 0.0, 0.0)), nom: if k == 0 { "Haut" } else { "Bas" }.into() });
    }
    let [a, b] = x.transfert;
    let profondeur = x.plateaux[0].places.iter().find(|q| q.usage == Usage::Adaptee).map_or(0.0, |q| q.front.max(q.fond));
    if b - a > 0.1 && profondeur > 0.0 {
        let bande = [(a, 0.0), (b, 0.0), (b, profondeur), (a, profondeur)].map(|(s, d)| v.p(s, d, x.z(0, s, d) + 0.01));
        v.s.zebras.push(bande);
    }
    v.s.borner();
    v.s
}
