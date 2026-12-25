//! Relief du terrain : grille d'altitudes de l'IGN (LiDAR HD, à défaut RGE ALTI), courbes de
//! niveau, et pente des places posées sur le terrain naturel.
//!
//! Le relief observe le plan, il ne le modifie pas : les places restent celles du calcul à plat.

use crate::geom::{v2, Region};
use crate::layout::adaptee;
use crate::model::{Layout, Programme, Site, P2};
use crate::normes::{accessibilite, nf};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Grille régulière d'altitudes, dans le repère local du plan (y vers le nord).
#[derive(Deserialize, Clone, Debug)]
pub struct Relief {
    /// Modèle de terrain de l'IGN : « LiDAR HD » ou « RGE ALTI ».
    #[serde(default)]
    pub source: String,
    /// Premier nœud, au sud-ouest.
    pub o: P2,
    /// Écart entre nœuds, en x et en y (m).
    pub pas: P2,
    /// Nœuds par ligne.
    pub nx: usize,
    /// Altitude du zéro de `z` (m NGF).
    pub base: f64,
    /// Centimètres au-dessus de `base`, ligne par ligne du sud au nord ; négatif : pas de donnée.
    pub z: Vec<i32>,
}

impl Relief {
    pub(crate) fn ny(&self) -> usize {
        self.z.len() / self.nx.max(1)
    }

    fn point(&self, i: f64, j: f64) -> P2 {
        [self.o[0] + i * self.pas[0], self.o[1] + j * self.pas[1]]
    }

    pub(crate) fn noeud(&self, i: usize, j: usize) -> Option<f64> {
        let z = self.z[j * self.nx + i];
        (z >= 0).then(|| (self.base * 100.0 + z as f64) / 100.0)
    }

    /// Altitude au point `p`, interpolée entre les quatre nœuds voisins (m NGF).
    pub fn altitude(&self, p: P2) -> Option<f64> {
        let (nx, ny) = (self.nx, self.ny());
        let (u, v) = ((p[0] - self.o[0]) / self.pas[0], (p[1] - self.o[1]) / self.pas[1]);
        if nx < 2 || ny < 2 || !(0.0..=(nx - 1) as f64).contains(&u) || !(0.0..=(ny - 1) as f64).contains(&v) {
            return None;
        }
        let (i, j) = ((u as usize).min(nx - 2), (v as usize).min(ny - 2));
        let (s, t) = (u - i as f64, v - j as f64);
        let sud = self.noeud(i, j)? * (1.0 - s) + self.noeud(i + 1, j)? * s;
        let nord = self.noeud(i, j + 1)? * (1.0 - s) + self.noeud(i + 1, j + 1)? * s;
        Some(sud * (1.0 - t) + nord * t)
    }

    /// Nœuds renseignés à l'intérieur d'un contour : position et altitude.
    pub(crate) fn dans(&self, contour: &[P2]) -> Vec<(P2, f64)> {
        let zone = Region::new(vec![contour.iter().map(|p| v2(p[0], p[1])).collect()]);
        let noeuds = (0..self.ny()).flat_map(|j| (0..self.nx).map(move |i| (i, j)));
        noeuds
            .map(|(i, j)| (self.point(i as f64, j as f64), i, j))
            .filter(|(p, ..)| zone.contains(v2(p[0], p[1])))
            .filter_map(|(p, i, j)| Some((p, self.noeud(i, j)?)))
            .collect()
    }

    /// Altitudes la plus basse et la plus haute dans un contour (m NGF).
    pub fn extremes(&self, contour: &[P2]) -> Option<P2> {
        self.dans(contour).into_iter().map(|(_, z)| [z, z]).reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
    }

    /// Altitudes adoucies (moyenne pondérée 1-2-1 dans les deux sens), pour des courbes sans tremblé.
    fn adouci(&self) -> Vec<Option<f64>> {
        let (nx, ny) = (self.nx, self.ny());
        let voisin = |i: usize, d: usize, n: usize| (i + d).checked_sub(1).filter(|&k| k < n);
        let mut out = Vec::with_capacity(nx * ny);
        for j in 0..ny {
            for i in 0..nx {
                out.push(self.noeud(i, j).map(|ici| {
                    let mut somme = 0.0;
                    for (dj, pj) in [1.0, 2.0, 1.0].into_iter().enumerate() {
                        for (di, pi) in [1.0, 2.0, 1.0].into_iter().enumerate() {
                            // Voisin absent : le nœud lui-même, pour ne pas tirer la moyenne.
                            let z = voisin(i, di, nx).zip(voisin(j, dj, ny)).and_then(|(i, j)| self.noeud(i, j));
                            somme += z.unwrap_or(ici) * pi * pj;
                        }
                    }
                    somme / 16.0
                }));
            }
        }
        out
    }
}

// ---------------------------------------------------------------- courbes de niveau

/// Courbe de niveau.
#[derive(Serialize, Clone, Debug)]
pub struct Courbe {
    /// Altitude (m NGF).
    pub z: f64,
    /// Courbe maîtresse : trait fort et altitude inscrite.
    pub m: bool,
    /// Fermée ; sinon arrêtée au bord du relief.
    pub f: bool,
    pub p: Vec<P2>,
}

#[derive(Serialize, Default)]
pub struct Courbes {
    /// Écart d'altitude entre deux courbes, et entre deux courbes maîtresses (m).
    pub equidistance: f64,
    pub maitresse: f64,
    /// Distance moyenne en plan entre deux courbes (m).
    pub espacement: f64,
    pub courbes: Vec<Courbe>,
}

/// Équidistance et pas des courbes maîtresses selon le dénivelé de l'emprise.
fn equidistance(denivele: f64) -> (f64, f64) {
    match denivele {
        d if d < 2.5 => (0.25, 1.0),
        d if d < 8.0 => (0.5, 2.0),
        d if d < 150.0 => (1.0, 5.0),
        d if d < 400.0 => (2.0, 10.0),
        _ => (5.0, 25.0),
    }
}

/// Courbes de niveau de tout le relief (carrés mobiles sur les altitudes adoucies).
pub fn courbes(r: &Relief) -> Courbes {
    let (nx, ny, z) = (r.nx, r.ny(), r.adouci());
    let (min, max) = z.iter().flatten().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    if min > max {
        return Courbes::default();
    }
    let (eq, maitresse) = equidistance(max - min);
    // Par niveau, les côtés de mailles que la courbe coupe et ceux qu'elle joint. Un côté a pour
    // numéro 2·nœud s'il part vers l'est, 2·nœud + 1 vers le nord.
    let mut niveaux: BTreeMap<i64, HashMap<usize, Vec<usize>>> = BTreeMap::new();
    let mut mailles = 0;
    for k in (0..z.len()).filter(|k| k % nx + 1 < nx && k / nx + 1 < ny) {
        let [Some(a), Some(b), Some(c), Some(d)] = [z[k], z[k + 1], z[k + nx + 1], z[k + nx]] else { continue };
        mailles += 1;
        let coins = [a, b, c, d];
        let cotes = [2 * k, 2 * (k + 1) + 1, 2 * (k + nx), 2 * k + 1]; // sud, est, nord, ouest
        let (bas, haut) = coins.iter().fold((f64::MAX, f64::MIN), |(m, n), &v| (m.min(v), n.max(v)));
        for n in (bas / eq).floor() as i64 + 1..=(haut / eq).floor() as i64 {
            let h = n as f64 * eq;
            let dessus = coins.map(|v| v >= h);
            let coupes: Vec<usize> = (0..4).filter(|&i| dessus[i] != dessus[(i + 1) % 4]).collect();
            let paires = match coupes[..] {
                [p, q] => vec![(p, q)],
                // Col : le centre de la maille dit quels coins se rejoignent.
                [_, _, _, _] if (coins.iter().sum::<f64>() / 4.0 >= h) == dessus[0] => vec![(0, 1), (2, 3)],
                [_, _, _, _] => vec![(0, 3), (1, 2)],
                _ => vec![],
            };
            let joints = niveaux.entry(n).or_default();
            for (p, q) in paires {
                joints.entry(cotes[p]).or_default().push(cotes[q]);
                joints.entry(cotes[q]).or_default().push(cotes[p]);
            }
        }
    }
    let mut out = Courbes { equidistance: eq, maitresse, ..Default::default() };
    let mut longueur = 0.0;
    for (n, joints) in &niveaux {
        let h = *n as f64 * eq;
        for (suite, f) in chaines(joints) {
            let pts: Vec<P2> = suite
                .into_iter()
                .map(|cote| {
                    let (k, nord) = (cote / 2, cote % 2 == 1);
                    let (z0, z1) = (z[k].unwrap(), z[if nord { k + nx } else { k + 1 }].unwrap());
                    let (t, i, j) = ((h - z0) / (z1 - z0), (k % nx) as f64, (k / nx) as f64);
                    if nord { r.point(i, j + t) } else { r.point(i + t, j) }
                })
                .collect();
            let l: f64 = pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
            longueur += l;
            // Une bosse de quelques décimètres dans le semis de points n'est pas une forme du terrain.
            if l >= 4.0 * r.pas[0] {
                let m = (h / maitresse).fract() == 0.0;
                out.courbes.push(Courbe { z: h, m, f, p: simplifier(&pts, 0.12) });
            }
        }
    }
    if longueur > 0.0 {
        out.espacement = mailles as f64 * r.pas[0] * r.pas[1] / longueur;
    }
    out
}

/// Suites de côtés joints, d'un bout à l'autre ; vrai si la suite se referme.
fn chaines(joints: &HashMap<usize, Vec<usize>>) -> Vec<(Vec<usize>, bool)> {
    let mut departs: Vec<usize> = joints.keys().copied().collect();
    departs.sort_by_key(|c| (joints[c].len(), *c)); // les bouts ouverts d'abord
    let (mut vus, mut out) = (HashSet::new(), Vec::new());
    for depart in departs {
        if !vus.insert(depart) {
            continue;
        }
        let (mut suite, mut fin) = (vec![depart], depart);
        while let Some(&s) = joints[&fin].iter().find(|s| !vus.contains(*s)) {
            vus.insert(s);
            suite.push(s);
            fin = s;
        }
        let fermee = suite.len() > 2 && joints[&fin].contains(&depart);
        out.push((suite, fermee));
    }
    out
}

/// Ligne allégée des points à moins de `tol` de la corde (Douglas-Peucker), au centimètre.
fn simplifier(p: &[P2], tol: f64) -> Vec<P2> {
    let mut garde = vec![false; p.len()];
    (garde[0], garde[p.len() - 1]) = (true, true);
    let mut pile = vec![(0, p.len() - 1)];
    while let Some((a, b)) = pile.pop() {
        let d = [p[b][0] - p[a][0], p[b][1] - p[a][1]];
        let ecart = |q: P2| {
            let v = [q[0] - p[a][0], q[1] - p[a][1]];
            let t = ((v[0] * d[0] + v[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0.0, 1.0);
            (v[0] - d[0] * t).hypot(v[1] - d[1] * t)
        };
        let loin = (a + 1..b).map(|i| (i, ecart(p[i]))).max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, _)) = loin.filter(|l| l.1 > tol) {
            garde[i] = true;
            pile.extend([(a, i), (i, b)]);
        }
    }
    p.iter().zip(garde).filter(|(_, g)| *g).map(|(q, _)| q.map(|v| (v * 100.0).round() / 100.0)).collect()
}

// ---------------------------------------------------------------- pente des places

/// Pente du terrain naturel sous le plan.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Pentes {
    /// Pente du plan moyen de la parcelle (%), altitudes extrêmes (m NGF).
    pub moyenne: f64,
    pub min: f64,
    pub max: f64,
    /// Par place : pente dans son axe et plus grande pente (%), nul hors du relief. Vide pour un
    /// parc en ouvrage (places sur des planchers) et sur un relief trop lâche.
    pub places: Vec<Option<P2>>,
    /// Rangs des places au-delà des pentes admises dans un parc accessible au public.
    pub hors: Vec<usize>,
}

/// Écart entre nœuds au-delà duquel une place n'est pas jugée (m) : sa largeur. Au pas de 5 m, celui
/// du RGE ALTI, le verdict à 5 % change pour 6 à 29 % des places (quatre sites, contre le LiDAR HD).
const PAS_MAX: f64 = 2.5;

/// Pour cent, au dixième : la précision du relief ne permet pas mieux.
fn pct(x: f64) -> f64 {
    (x * 1000.0).round() / 10.0
}

/// Gradient du plan moyen (moindres carrés) de points cotés, en mètre par mètre.
fn gradient(pts: &[(P2, f64)]) -> Option<P2> {
    let n = pts.len() as f64;
    let m = pts.iter().fold([0.0; 3], |m, (p, z)| [m[0] + p[0] / n, m[1] + p[1] / n, m[2] + z / n]);
    let (mut xx, mut xy, mut yy, mut xz, mut yz) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (p, z) in pts {
        let (x, y, z) = (p[0] - m[0], p[1] - m[1], z - m[2]);
        xx += x * x;
        xy += x * y;
        yy += y * y;
        xz += x * z;
        yz += y * z;
    }
    let det = xx * yy - xy * xy;
    (det > 1e-9).then(|| [(xz * yy - yz * xy) / det, (yz * xx - xz * xy) / det])
}

/// Pente du terrain sous une place : dans son axe (de l'allée au fond), et la plus grande (%).
fn pente_place(r: &Relief, q: &[P2; 4]) -> Option<P2> {
    let mut pts = Vec::with_capacity(15);
    for v in [0.1, 0.3, 0.5, 0.7, 0.9] {
        for u in [0.1, 0.5, 0.9] {
            let p = [0, 1].map(|c| (q[0][c] * (1.0 - u) + q[1][c] * u) * (1.0 - v) + (q[3][c] * (1.0 - u) + q[2][c] * u) * v);
            pts.push((p, r.altitude(p)?));
        }
    }
    let g = gradient(&pts)?;
    let axe = [q[3][0] - q[0][0], q[3][1] - q[0][1]];
    Some([pct((g[0] * axe[0] + g[1] * axe[1]).abs() / axe[0].hypot(axe[1])), pct(g[0].hypot(g[1]))])
}

/// Pente de la parcelle et de ses places, si le relief est connu.
pub fn pentes(site: &Site, lay: &Layout) -> Option<Pentes> {
    let r = site.relief.as_ref()?;
    let g = gradient(&r.dans(&site.parcel))?;
    let [min, max] = r.extremes(&site.parcel)?;
    let juger = lay.ouvrage.is_none() && lay.pente.is_none() && r.pas[0].max(r.pas[1]) <= PAS_MAX;
    let stalls = if juger { &lay.stalls[..] } else { &[] };
    let places: Vec<Option<P2>> = stalls.iter().map(|s| pente_place(r, &s.q)).collect();
    let trop = |k: u8, p: P2| {
        let admises = if adaptee(k) { [accessibilite::PMR_DEVERS_MAX; 2] } else { [nf::PENTE_PLACE_AXE_MAX, nf::PENTE_PLACE_MAX] };
        p[0] > pct(admises[0].v) || p[1] > pct(admises[1].v)
    };
    let public = site.params.programme == Programme::Public;
    let hors = (0..places.len()).filter(|&i| public && places[i].is_some_and(|p| trop(stalls[i].k, p))).collect();
    Some(Pentes { moyenne: pct(g[0].hypot(g[1])), min, max, places, hors })
}
