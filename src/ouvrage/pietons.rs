//! Circulation des piétons d'un silo : une bande dans chaque allée, au ras des places, et des passages
//! rayés d'équerre là où il faut traverser (charte des principes : réseau d'un seul tenant, le moins
//! de traversées possible, bandes du côté des escaliers, à défaut côté façade).

use super::giration::touche;
use super::plateau::Plan;
use crate::geom::{v2, V2};

/// Largeur d'une bande : 0,80 m au moins, 1,60 m au plus.
pub const LARGEUR: (f64, f64) = (0.80, 1.60);

#[derive(Clone, Debug, Default)]
pub struct Pietons {
    pub largeur: f64,
    /// Emprises des bandes.
    pub bandes: Vec<[V2; 4]>,
    /// Passages : `q[0]` à `q[1]` dans le sens de la marche.
    pub passages: Vec<[V2; 4]>,
}

/// Allée et sa bande. `long` : l'allée suit les rangées (sinon elle est transversale).
struct Voie {
    long: bool,
    lo: V2,
    hi: V2,
    /// Bande du côté bas (v ou u petit).
    bas: bool,
    portes: usize,
}

impl Voie {
    /// Étendue de la bande en travers de l'allée.
    fn bande(&self, w: f64) -> (f64, f64) {
        let (a, b) = if self.long { (self.lo.y, self.hi.y) } else { (self.lo.x, self.hi.x) };
        if self.bas { (a, a + w) } else { (b - w, b) }
    }
}

fn bornes(q: &[V2; 4]) -> (V2, V2) {
    q.iter().fold((v2(f64::MAX, f64::MAX), v2(f64::MIN, f64::MIN)), |(a, b), p| (v2(a.x.min(p.x), a.y.min(p.y)), v2(b.x.max(p.x), b.y.max(p.y))))
}

fn rect((x0, x1): (f64, f64), (y0, y1): (f64, f64)) -> [V2; 4] {
    [v2(x0, y0), v2(x1, y0), v2(x1, y1), v2(x0, y1)]
}

/// Passage de `a` à `b` en x (`long`) ou en y, large de `t` en travers de la marche.
fn passage(en_x: bool, marche: (f64, f64), t: (f64, f64)) -> [V2; 4] {
    if en_x {
        rect(marche, t)
    } else {
        [v2(t.0, marche.0), v2(t.0, marche.1), v2(t.1, marche.1), v2(t.1, marche.0)]
    }
}

/// Rayures d'un passage : bandes de 0,50 m tous les mètres, d'équerre sur la marche (`q[0]` à `q[1]`).
pub fn rayures(q: &[[f64; 2]; 4]) -> Vec<[[f64; 2]; 4]> {
    let mi = |a: [f64; 2], b: [f64; 2], t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    let l = (q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1]);
    let n = (l - 0.25).floor().max(1.0) as usize;
    let debut = (l - (n as f64 - 0.5)) / 2.0;
    (0..n).map(|i| { let (a, b) = ((debut + i as f64) / l, (debut + i as f64 + 0.5) / l); [mi(q[0], q[1], a), mi(q[0], q[1], b), mi(q[3], q[2], b), mi(q[3], q[2], a)] }).collect()
}

pub fn placer(plan: &Plan, largeur: f64) -> Pietons {
    let w = largeur.clamp(LARGEUR.0, LARGEUR.1);
    let mut voies: Vec<Voie> = plan
        .allees
        .iter()
        .filter(|(_, c)| ["AL/M", "AL/D", "AL/X"].iter().any(|p| c.starts_with(p)))
        .map(|(q, c)| {
            let (lo, hi) = bornes(q);
            let long = !c.starts_with("AL/X");
            // Côté façade : celle dont l'allée est la plus proche.
            let bas = if long { lo.y + hi.y < plan.largeur() } else { lo.x + hi.x < plan.longueur() };
            Voie { long, lo, hi, bas, portes: 0 }
        })
        .collect();
    // Portes des cages : allée touchée, côté, abscisse le long de l'allée, présence d'un ascenseur.
    let portes: Vec<(usize, bool, f64, bool)> = plan
        .noyaux
        .iter()
        .flat_map(|n| {
            let faces = if n.liaison { vec![(n.q[0], n.q[1]), (n.q[2], n.q[3])] } else { vec![(n.q[2], n.q[3])] };
            faces.into_iter().map(move |(a, b)| ((a + b) * 0.5, n.ascenseur))
        })
        .filter_map(|(m, asc)| {
            voies.iter().enumerate().find_map(|(i, v)| {
                let (t, d, (a, b), (l0, l1)) = if v.long { (m.x, m.y, (v.lo.y, v.hi.y), (v.lo.x, v.hi.x)) } else { (m.y, m.x, (v.lo.x, v.hi.x), (v.lo.y, v.hi.y)) };
                let bas = (d - a).abs() < 0.05;
                ((bas || (d - b).abs() < 0.05) && t > l0 - 0.05 && t < l1 + 0.05).then_some((i, bas, t, asc))
            })
        })
        .collect();
    for (i, v) in voies.iter_mut().enumerate() {
        let compte = |cote: bool| portes.iter().filter(|p| p.0 == i && p.1 == cote).count();
        let (bas, haut) = (compte(true), compte(false));
        v.portes = bas + haut;
        if v.long && bas != haut {
            v.bas = bas > haut;
        }
        // Une tour empiète sur l'allée transversale qui la dessert : la bande passe de l'autre côté.
        let gene = |v: &Voie| {
            let q = if v.long { rect((v.lo.x, v.hi.x), v.bande(w)) } else { rect(v.bande(w), (v.lo.y, v.hi.y)) };
            plan.rampes.iter().any(|r| touche(&r.contour, q[0] + v2(0.02, 0.02), q[2] - v2(0.02, 0.02)))
        };
        if gene(v) {
            v.bas = !v.bas;
            if gene(v) {
                v.bas = !v.bas;
            }
        }
    }

    // Arbre des liaisons entre allées et allées transversales : d'abord celle de l'ascenseur, puis
    // celles des escaliers. Une transversale sans porte, au bout d'une seule liaison, ne sert pas.
    let ascenseur = |x: usize| portes.iter().any(|p| p.0 == x && p.3);
    let mut liens: Vec<(usize, usize)> = Vec::new();
    for (x, vx) in voies.iter().enumerate().filter(|(_, v)| !v.long) {
        for (i, v) in voies.iter().enumerate().filter(|(_, v)| v.long) {
            let touche = (v.lo.x - vx.hi.x).abs() < 0.05 || (vx.lo.x - v.hi.x).abs() < 0.05;
            if touche && v.lo.y > vx.lo.y - 0.05 && v.hi.y < vx.hi.y + 0.05 {
                liens.push((x, i));
            }
        }
    }
    liens.sort_by_key(|&(x, i)| (!ascenseur(x), voies[x].portes == 0, x, i));
    let mut groupe: Vec<usize> = (0..voies.len()).collect();
    liens.retain(|&(x, i)| {
        let (a, b) = (groupe[x], groupe[i]);
        groupe.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
        a != b
    });
    let utile = |x: usize, l: &[(usize, usize)]| voies[x].portes > 0 || l.iter().filter(|l| l.0 == x).count() > 1;
    let liens: Vec<(usize, usize)> = liens.iter().copied().filter(|&(x, _)| utile(x, &liens)).collect();

    let mut p = Pietons { largeur: w, ..Default::default() };
    // Bande de `m.0` à `m.1` le long de x (`en_x`) ou de y, sur l'étendue `t` ; à la porte d'une tour,
    // où elle coupe la voie de la rampe, un passage la remplace.
    let poser = |p: &mut Pietons, en_x: bool, m: (f64, f64), t: (f64, f64)| {
        const PAS: f64 = 0.25;
        let n = ((m.1 - m.0) / PAS).ceil().max(1.0) as usize;
        let x = |i: usize| m.0 + (m.1 - m.0) * i as f64 / n as f64;
        let prise = |i: usize| {
            let q = if en_x { rect((x(i), x(i + 1)), t) } else { rect(t, (x(i), x(i + 1))) };
            plan.rampes.iter().any(|r| touche(&r.contour, q[0] + v2(0.01, 0.01), q[2] - v2(0.01, 0.01)))
        };
        let mut i = 0;
        while i < n {
            let (debut, coupe) = (i, prise(i));
            while i < n && prise(i) == coupe {
                i += 1;
            }
            let part = (x(debut), x(i));
            if coupe {
                p.passages.push(passage(en_x, part, t));
            } else {
                p.bandes.push(if en_x { rect(part, t) } else { rect(t, part) });
            }
        }
    };
    for (i, v) in voies.iter().enumerate() {
        let b = v.bande(w);
        // Traversées vers les portes de l'autre côté de l'allée.
        for &(_, _, t, _) in portes.iter().filter(|x| x.0 == i && x.1 != v.bas) {
            let (a, c) = if v.long { (v.lo.y, v.hi.y) } else { (v.lo.x, v.hi.x) };
            let marche = if v.bas { (b.1, c) } else { (a, b.0) };
            p.passages.push(passage(!v.long, marche, (t - w / 2.0, t + w / 2.0)));
        }
        if v.long {
            poser(&mut p, true, (v.lo.x, v.hi.x), b);
            continue;
        }
        // Transversale : de la première à la dernière allée ou porte qu'elle relie.
        let mut t: Vec<f64> = portes.iter().filter(|x| x.0 == i).flat_map(|x| [x.2 - w / 2.0, x.2 + w / 2.0]).collect();
        for &(_, m) in liens.iter().filter(|l| l.0 == i) {
            let e = voies[m].bande(w);
            t.extend([e.0, e.1]);
            // Traversée de la transversale, sauf quand sa bande longe déjà le bout des rangées.
            let marche = if (voies[m].lo.x - v.hi.x).abs() < 0.05 { (b.1, v.hi.x) } else { (v.lo.x, b.0) };
            if marche.1 - marche.0 > 0.05 {
                p.passages.push(passage(true, marche, e));
            }
        }
        if t.is_empty() {
            continue;
        }
        let (mut a, c) = t.iter().fold((f64::MAX, f64::MIN), |(a, c), &x| (a.min(x), c.max(x)));
        // Le long des rangées, la bande coupe la bouche des allées : passage rayé.
        let mut bouches: Vec<(f64, f64)> = voies
            .iter()
            .filter(|m| m.long && ((m.lo.x - b.1).abs() < 0.05 || (m.hi.x - b.0).abs() < 0.05))
            .map(|m| (m.lo.y.max(a), m.hi.y.min(c)))
            .filter(|(x, y)| y - x > w + 0.05)
            .collect();
        bouches.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (x, y) in bouches {
            if x - a > 0.05 {
                poser(&mut p, false, (a, x), b);
            }
            p.passages.push(passage(false, (x, y), b));
            a = y;
        }
        if c - a > 0.05 {
            poser(&mut p, false, (a, c), b);
        }
    }
    p
}
