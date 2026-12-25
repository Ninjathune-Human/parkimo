//! Rampe d'accès d'un parc de surface : de la voie, à l'entrée, jusqu'à la plate-forme. Une droite
//! depuis la limite, un virage au besoin, une droite, puis un palier sur le niveau desservi.

use crate::geom::{clean_ring, signed_area, v2, Quad, V2};
use crate::model::{Params, Site, P2};
use crate::normes::nf;
use crate::terrasses::{Coupe, MUR};
use serde::{Deserialize, Serialize};

/// Demi-largeur entre murs, en ligne droite, et élargissement des deux voies en courbe.
const DEMI: f64 = nf::VOIE_DROITE_DOUBLE_SENS.v / 2.0;
const COURBE: [f64; 2] = [nf::VOIE_COURBE_INTERIEURE.v, nf::VOIE_COURBE_EXTERIEURE.v];
/// Rayon du virage, à la limite des deux voies : bord extérieur de la voie intérieure.
pub const RAYON: f64 = nf::RAYON_EXTERIEUR_MIN.v;
/// Passage de la largeur d'une droite à celle d'une courbe (m).
const BISEAU: f64 = 3.0;
/// En courbe, la pente se mesure dans l'axe de la voie intérieure (NF P 91-100, § 3.4) : un mètre de
/// l'axe de la rampe y vaut moins.
const INTERIEUR: f64 = (RAYON - COURBE[0] / 2.0) / RAYON;
/// Entre la rampe et la limite de parcelle, un reste plus étroit suit la rampe au lieu du niveau (m).
const RESTE: f64 = 8.0;

/// Rampe choisie par le calcul, repérée depuis l'entrée.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Acces {
    /// Droite depuis la limite (m), direction après le virage, longueur totale (m).
    pub l1: f64,
    pub sens: P2,
    pub l: f64,
    /// Côté du parc à l'arrivée : 1 à gauche en entrant, -1 à droite.
    pub cote: f64,
    /// Une voie longe la rampe, au lieu de places.
    pub voie: bool,
}

/// Tracé : tous les mètres au plus, position, direction et demi-largeurs à gauche et à droite.
#[derive(Clone, Debug)]
pub struct Trace {
    pub acces: Acces,
    pub pas: f64,
    pub axe: Vec<V2>,
    pub dir: Vec<V2>,
    pub demi: Vec<[f64; 2]>,
    /// Longueur parcourue dans l'axe de la voie intérieure, qui porte le profil en long.
    pub interieur: Vec<f64>,
    /// Ce qui suit la rampe de chaque côté, murs compris, jusqu'à la limite si elle est proche.
    pub sol: Vec<[f64; 2]>,
}

/// Point d'entrée et direction vers l'intérieur de la première entrée.
pub fn entree(site: &Site) -> Option<(V2, V2)> {
    let parcelle = clean_ring(&site.parcel.iter().map(|p| v2(p[0], p[1])).collect::<Vec<_>>());
    let e = site.entries.first().filter(|e| e.edge < parcelle.len())?;
    let (a, b) = (parcelle[e.edge], parcelle[(e.edge + 1) % parcelle.len()]);
    Some((a + (b - a) * e.t.clamp(0.0, 1.0), (b - a).norm().left() * signed_area(&parcelle).signum()))
}

impl Trace {
    pub fn new(site: &Site, acces: Acces) -> Option<Trace> {
        let (p0, d0) = entree(site)?;
        let d1 = v2(acces.sens[0], acces.sens[1]);
        let phi = d0.cross(d1).atan2(d0.dot(d1));
        let arc = if phi.abs() < 0.02 { 0.0 } else { RAYON * phi.abs() };
        let (l1, l) = (acces.l1.min(acces.l), acces.l);
        let n = l.ceil().max(1.0) as usize;
        let pas = l / n as f64;
        let c = p0 + d0 * l1 + d0.left() * (RAYON * phi.signum());
        let mut t = Trace { acces, pas, axe: Vec::new(), dir: Vec::new(), demi: Vec::new(), interieur: vec![0.0], sol: Vec::new() };
        let mut avant = 0.0;
        for s in (0..=n).map(|i| pas * i as f64) {
            let (p, d) = if s <= l1 || arc == 0.0 {
                (p0 + d0 * s, d0)
            } else {
                let a = ((s - l1).min(arc) / RAYON) * phi.signum();
                let d = d0.rot(a.cos(), a.sin());
                (c - d.left() * (RAYON * phi.signum()) + d * (s - l1 - arc).max(0.0), d)
            };
            // Largeurs : 1 dans la courbe, 0 au-delà du biseau.
            let loin = (l1 - s).max(s - l1 - arc).max(0.0);
            let k = if arc == 0.0 { 0.0 } else { (1.0 - loin / BISEAU).max(0.0) };
            if !t.axe.is_empty() {
                let parcouru = t.interieur[t.interieur.len() - 1];
                t.interieur.push(parcouru + pas * (1.0 - (1.0 - INTERIEUR) * (k + avant) / 2.0));
            }
            avant = k;
            let [int, ext] = COURBE.map(|v| DEMI + (v - DEMI) * k);
            t.axe.push(p);
            t.dir.push(d);
            t.demi.push(if phi > 0.0 { [int, ext] } else { [ext, int] });
        }
        t.sol = t.demi.iter().map(|d| d.map(|x| x + MUR)).collect();
        // Reste entre la rampe et la limite.
        let parcelle: Vec<V2> = site.parcel.iter().map(|p| v2(p[0], p[1])).collect();
        for i in 0..t.axe.len() {
            for (k, signe) in [(0, 1.0), (1, -1.0)] {
                let (o, u) = (t.axe[i], t.dir[i].left() * signe);
                let limite = (0..parcelle.len()).filter_map(|j| croise(o, u, parcelle[j], parcelle[(j + 1) % parcelle.len()])).fold(f64::MAX, f64::min);
                if limite - t.sol[i][k] < RESTE {
                    t.sol[i][k] = limite.max(t.sol[i][k]);
                }
            }
        }
        Some(t)
    }

    /// Longueur qui sert au profil en long.
    pub fn portee(&self) -> f64 {
        self.interieur[self.interieur.len() - 1]
    }

    pub fn bout(&self) -> V2 {
        self.axe[self.axe.len() - 1]
    }

    /// Bords à `d` mètres au-delà de la chaussée : gauche, puis droite.
    fn bords(&self, d: f64) -> [Vec<V2>; 2] {
        [0, 1].map(|k| (0..self.axe.len()).map(|i| self.axe[i] + self.dir[i].left() * ((self.demi[i][k] + d) * if k == 0 { 1.0 } else { -1.0 })).collect())
    }

    /// Emprise de la rampe et de ses murs, `d` mètres au-delà : un quadrilatère par tronçon.
    pub fn emprise(&self, d: f64) -> Vec<Quad> {
        let [g, r] = self.bords(d);
        (1..self.axe.len()).map(|i| Quad([r[i - 1], r[i], g[i], g[i - 1]])).collect()
    }

    /// Même chose avec ce qui suit la rampe jusqu'à la limite.
    pub fn emprise_sol(&self) -> Vec<Quad> {
        let b = |i: usize, k: usize| self.axe[i] + self.dir[i].left() * (self.sol[i][k] * if k == 0 { 1.0 } else { -1.0 });
        (1..self.axe.len()).map(|i| Quad([b(i - 1, 1), b(i, 1), b(i, 0), b(i - 1, 0)])).collect()
    }

    /// Ce qui suit la rampe au tronçon `i`, à gauche (0) ou à droite (1) : du milieu du mur à la limite,
    /// ou au mur là où il revient.
    fn reste(&self, i: usize, k: usize) -> Option<[[V2; 2]; 2]> {
        let mur = |j: usize| self.demi[j][k] + MUR / 2.0;
        let large = |j: usize| self.sol[j][k] > self.demi[j][k] + MUR + 0.01;
        let b = |j: usize, y: f64| self.axe[j] + self.dir[j].left() * (y * if k == 0 { 1.0 } else { -1.0 });
        let fond = |j: usize| b(j, if large(j) { self.sol[j][k] } else { mur(j) });
        (large(i - 1) || large(i)).then(|| [[b(i - 1, mur(i - 1)), b(i, mur(i))], [fond(i - 1), fond(i)]])
    }

    /// Les mêmes, tronçon par tronçon.
    pub fn restes(&self) -> Vec<Quad> {
        [0, 1].into_iter().flat_map(|k| (1..self.axe.len()).filter_map(move |i| self.reste(i, k))).map(|[[a, b], [d, c]]| Quad([a, b, c, d])).collect()
    }

    /// Chaussée seule, en tronçons plus longs qui se recouvrent un peu.
    pub fn chaussee(&self) -> Vec<Quad> {
        let [g, r] = self.bords(0.0);
        let n = self.axe.len() - 1;
        (0..n).step_by(3).map(|i| { let j = (i + 3).min(n); let e = self.dir[j] * 0.05; Quad([r[i], r[j] + e, g[j] + e, g[i]]) }).collect()
    }

    /// Ses premiers mètres, dans l'ordre d'une entrée : la limite, puis l'intérieur.
    pub fn seuil(&self) -> Quad {
        let ([g, r], j) = (self.bords(0.0), (6.0 / self.pas).round().min(self.axe.len() as f64 - 1.0) as usize);
        Quad([g[0], r[0], r[j], g[j]])
    }

    /// Axes des murs, avec leur abscisse le long de la rampe. Au droit d'un reste qui suit la rampe, il
    /// n'y a rien à retenir : le mur s'y retourne jusqu'à la limite.
    pub fn murs(&self) -> Vec<Vec<(V2, f64)>> {
        let mut murs = vec![Vec::new()];
        for (k, bord) in self.bords(MUR / 2.0).iter().enumerate() {
            let libre = |i: usize| self.sol[i][k] < self.demi[i][k] + MUR + 0.01;
            let limite = |i: usize| (self.axe[i] + self.dir[i].left() * (self.sol[i][k] * if k == 0 { 1.0 } else { -1.0 }), self.pas * i as f64);
            for i in 0..self.axe.len() {
                let suite = murs.last_mut().unwrap();
                if libre(i) {
                    if i > 0 && !libre(i - 1) {
                        suite.push(limite(i - 1));
                    }
                    suite.push((bord[i], self.pas * i as f64));
                } else if !suite.is_empty() {
                    suite.push(limite(i));
                    murs.push(Vec::new());
                }
            }
            murs.push(Vec::new());
        }
        murs.retain(|m| m.len() > 1);
        murs
    }

    /// La dernière droite, vue comme le pied d'une rampe entre deux niveaux : son palier s'ouvre du même côté.
    fn pied(&self) -> Coupe {
        let (o, w) = (self.bout(), self.dir[self.dir.len() - 1]);
        let u = w.left() * -self.acces.cote;
        Coupe { o: [o.x - w.x * 0.5, o.y - w.y * 0.5], amont: [u.x, u.y], sens: [w.x, w.y], l: 1.0, voies: [self.acces.voie; 2] }
    }

    /// Palier à l'arrivée, sans place, jusqu'à la voie.
    pub fn palier(&self, p: &Params) -> Quad {
        self.pied().paliers(p)[1]
    }

    /// Abscisse où se projette un point qui se trouve sur la rampe ou sur ce qui la suit.
    pub fn abscisse(&self, p: V2) -> Option<f64> {
        let mut mieux: Option<(f64, f64)> = None;
        for i in 1..self.axe.len() {
            // Entre les deux travers du tronçon, qui ne sont pas parallèles dans une courbe.
            let (a, b) = ((p - self.axe[i - 1]).dot(self.dir[i - 1]), (self.axe[i] - p).dot(self.dir[i]));
            if a < -0.005 || b < -0.005 {
                continue;
            }
            let t = (a / (a + b).max(1e-9)).clamp(0.0, 1.0);
            let [o, d] = [&self.axe, &self.dir].map(|v| v[i - 1] + (v[i] - v[i - 1]) * t);
            let y = d.norm().cross(p - o);
            let k = usize::from(y < 0.0);
            let mur = |j: usize| self.demi[j][k] + MUR / 2.0;
            let sur = y.abs() <= mur(i - 1) + (mur(i) - mur(i - 1)) * t + 0.01 || self.reste(i, k).is_some_and(|[_, [de, a]]| {
                let bord = (a - de).norm();
                bord.cross(p - de) * if k == 0 { -1.0 } else { 1.0 } > -0.01
            });
            if sur && mieux.is_none_or(|m| y.abs() < m.1) {
                mieux = Some((self.pas * (i as f64 - 1.0 + t), y.abs()));
            }
        }
        mieux.map(|m| m.0)
    }
}

/// Distance de `o`, dans la direction `u`, au segment [a, b].
fn croise(o: V2, u: V2, a: V2, b: V2) -> Option<f64> {
    let d = b - a;
    let den = u.cross(d);
    if den.abs() < 1e-9 {
        return None;
    }
    let (t, s) = ((a - o).cross(d) / den, (a - o).cross(u) / den);
    (t > 0.0 && (-1e-9..=1.0 + 1e-9).contains(&s)).then_some(t)
}

/// Profil en long depuis la voie : 4 m à 5 % au plus (NF P 91-100, fig. 8), un raccord, une pente constante, un raccord.
/// `descend` : la voie est plus haute que la plate-forme.
#[derive(Clone, Copy, Debug)]
pub struct Profil {
    l: f64,
    h: f64,
    r: [f64; 2],
    pub pente: f64,
}

const P0: f64 = nf::PENTE_DEBOUCHE_MAX.v;
const L0: f64 = nf::LONGUEUR_DEBOUCHE.v;

fn rayons(descend: bool) -> [f64; 2] {
    let (s, p) = (nf::RAYON_SOMMET_MIN.v, nf::RAYON_PIED_MIN.v);
    if descend { [s, p] } else { [p, s] }
}

/// Dénivelé franchi sur la longueur `l`, à la pente `p` au plus.
pub fn denivele(l: f64, p: f64, descend: bool) -> f64 {
    let [r1, r2] = rayons(descend);
    let p = p.max(P0);
    let droite = l - L0 - r1 * (p - P0) - r2 * p;
    if droite < -1e-9 {
        return P0 * l; // trop court pour une rampe : la pente du débouché
    }
    P0 * L0 + r1 * (p * p - P0 * P0) / 2.0 + p * droite + r2 * p * p / 2.0
}

/// Longueur qu'il faut pour un dénivelé `h`, à la pente `p` au plus.
pub fn longueur(h: f64, p: f64, descend: bool) -> f64 {
    let [r1, r2] = rayons(descend);
    let p = p.max(P0);
    let courbes = L0 + r1 * (p - P0) + r2 * p;
    courbes + ((h - (P0 * L0 + r1 * (p * p - P0 * P0) / 2.0 + r2 * p * p / 2.0)) / p).max(0.0)
}

impl Profil {
    pub fn new(l: f64, h: f64, descend: bool) -> Profil {
        let r = rayons(descend);
        // h croît avec la pente : dichotomie, jusqu'à ce que les raccords se touchent.
        let max = ((l - L0 + r[0] * P0) / (r[0] + r[1])).max(P0);
        let (mut a, mut b) = (0.0, max);
        let haut = |p: f64| if p <= P0 { p * l } else { denivele(l, p, descend) };
        if haut(max) < h {
            // Plus raide que des raccords ne le permettent : la pente d'une droite après le débouché.
            return Profil { l, h, r, pente: ((h - P0 * L0) / (l - L0).max(0.5)).max(h / l) };
        }
        for _ in 0..50 {
            let m = (a + b) / 2.0;
            if haut(m) < h { a = m } else { b = m }
        }
        Profil { l, h, r, pente: b }
    }

    /// Dénivelé parcouru depuis la voie à l'abscisse `s`.
    pub fn a(&self, s: f64) -> f64 {
        let (p, [r1, r2]) = (self.pente, self.r);
        if p <= P0 {
            return self.h * s / self.l;
        }
        if denivele(self.l, p, r1 < r2) + 1e-6 < self.h || L0 + r1 * (p - P0) + r2 * p > self.l + 1e-6 {
            return if s < L0 { P0 * s } else { P0 * L0 + (self.h - P0 * L0) * (s - L0) / (self.l - L0) };
        }
        let (s1, s2) = (L0 + r1 * (p - P0), self.l - r2 * p);
        let h1 = P0 * L0 + r1 * (p * p - P0 * P0) / 2.0;
        if s < L0 {
            P0 * s
        } else if s < s1 {
            P0 * s + (s - L0).powi(2) / (2.0 * r1)
        } else if s < s2 {
            h1 + p * (s - s1)
        } else {
            self.h - (self.l - s).powi(2) / (2.0 * r2)
        }
    }
}

