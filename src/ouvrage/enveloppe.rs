//! Voiles et façades d'un silo : parois entre files de poteaux, dans l'épaisseur de rive, et contrôle
//! des ouvertures d'un parc largement ventilé (PS 3).
//!
//! Hypothèses Parkimo, à confirmer par le bureau d'études : voiles de 0,20 m entre deux poteaux, une
//! travée par façade (deux au-delà de 40 m), aussi loin que possible des entrées et des cages.

use super::plateau::{lettre, Plan};
use crate::geom::{v2, V2};
use serde::Deserialize;

/// Nature des façades aux niveaux couverts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Parement {
    /// Garde-corps seul.
    #[default]
    Ouverte,
    /// Lames horizontales devant la rive.
    Ventelles,
    /// Mur de remplissage, percé de baies régulières.
    Maconnerie,
}

impl Parement {
    pub fn nom(self) -> &'static str {
        match self {
            Parement::Ouverte => "ouverte",
            Parement::Ventelles => "ventelles",
            Parement::Maconnerie => "maconnerie",
        }
    }
}

/// Façades qui reçoivent des voiles de contreventement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Voiles {
    #[default]
    Aucun,
    /// Façades en travers des allées.
    Pignons,
    /// Façades le long des allées.
    Longs,
    Tous,
}

/// Épaisseur des voiles et des murs de façade (m).
pub const MUR: f64 = 0.20;
/// Garde-corps d'une façade ouverte : plein sur cette hauteur (m).
pub const GARDE_CORPS: f64 = 1.0;
/// Part de vide qu'un mur percé peut offrir : allège, linteau et trumeaux déduits.
pub const VIDE_MAX: f64 = 0.70;

/// Côté de la dalle : 0 et 1 le long des allées (v = 0, puis v = largeur), 2 et 3 en travers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cote {
    pub i: usize,
    /// Position du nu extérieur, en travers du côté ; étendue le long du côté.
    nu: f64,
    pub t: (f64, f64),
}

impl Cote {
    /// Emprise de `t0` à `t1` le long du côté, de `d0` à `d1` du nu extérieur vers l'intérieur.
    pub fn boite(&self, (t0, t1): (f64, f64), (d0, d1): (f64, f64)) -> [V2; 4] {
        let s = if self.i % 2 == 0 { 1.0 } else { -1.0 };
        let pt = |t: f64, d: f64| if self.i < 2 { v2(t, self.nu + s * d) } else { v2(self.nu + s * d, t) };
        [pt(t0, d0), pt(t1, d0), pt(t1, d1), pt(t0, d1)]
    }
    /// Abscisse le long du côté et profondeur d'un point.
    pub fn repere(&self, p: V2) -> (f64, f64) {
        let s = if self.i % 2 == 0 { 1.0 } else { -1.0 };
        if self.i < 2 { (p.x, s * (p.y - self.nu)) } else { (p.y, s * (p.x - self.nu)) }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Enveloppe {
    /// Voiles : emprise et clé.
    pub voiles: Vec<([V2; 4], String)>,
    /// Façades d'un niveau courant, puis de celui par lequel on entre, où les entrées les coupent.
    pub parois: Vec<(Cote, (f64, f64))>,
    pub parois_entree: Vec<(Cote, (f64, f64))>,
    /// Part ouverte des deux façades opposées les plus ouvertes, à moins de 75 m l'une de l'autre.
    pub ouvert: Option<f64>,
    /// Surface ouverte d'un niveau, toutes façades (m²).
    pub surface: f64,
}

/// Intervalles de `(a, b)` que `trous` laisse, de 0,30 m au moins.
fn reste((a, b): (f64, f64), trous: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut l = vec![(a, b)];
    for &(x, y) in trous {
        l = l.into_iter().flat_map(|(a, b)| if y <= a || x >= b { vec![(a, b)] } else { vec![(a, x), (y, b)] }).collect();
    }
    l.retain(|(a, b)| b - a > 0.30);
    l
}

fn etendue(l: impl Iterator<Item = f64>) -> (f64, f64) {
    l.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)))
}

/// Les quatre côtés de la dalle.
fn quatre(plan: &Plan) -> [Cote; 4] {
    let (x0, x1, large) = (plan.retrait, plan.longueur() - plan.retrait, plan.largeur());
    let c = |i: usize, nu: f64, t: (f64, f64)| Cote { i, nu, t };
    [c(0, 0.0, (x0, x1)), c(1, large, (x0, x1)), c(2, x0, (0.0, large)), c(3, x1, (0.0, large))]
}

/// Bouts d'allée qui touchent une façade : côté, et étendue le long de lui.
pub fn bouts(plan: &Plan) -> Vec<(Cote, f64, f64)> {
    let cotes = quatre(plan);
    let sur = |q: &[V2; 4], c: &Cote| {
        let (l, p): (Vec<f64>, Vec<f64>) = q.iter().map(|&x| c.repere(x)).unzip();
        let ((t0, t1), (d0, _)) = (etendue(l.into_iter()), etendue(p.into_iter()));
        (d0 < 0.60 && t1 - t0 > 2.5).then_some((*c, t0, t1))
    };
    plan.allees.iter().filter(|(_, c)| !c.starts_with("AL/P")).flat_map(|(q, _)| cotes.iter().filter_map(|c| sur(q, c)).collect::<Vec<_>>()).collect()
}

/// Coupure du niveau d'entrée pour une entrée de `large` mètres vue de `acces` : au bout de l'allée qui touche une
/// façade au plus près de lui ; sinon au point de façade le plus proche.
fn passage(plan: &Plan, cotes: &[Cote], acces: V2, large: f64) -> (usize, (f64, f64)) {
    let mut mieux: Option<(f64, usize, f64)> = None;
    let distance = |c: &Cote, t: f64| (c.boite((t, t), (0.0, 0.0))[0] - acces).len();
    for (c, t0, t1) in bouts(plan) {
        let m = (large / 2.0).min((t1 - t0) / 2.0);
        let t = c.repere(acces).0.clamp(t0 + m, t1 - m);
        if mieux.is_none_or(|b| distance(&c, t) < b.0) {
            mieux = Some((distance(&c, t), c.i, t));
        }
    }
    let (_, i, t) = mieux.unwrap_or_else(|| {
        cotes.iter().map(|c| { let t = c.repere(acces).0.clamp(c.t.0, c.t.1); (distance(c, t), c.i, t) }).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
    });
    (i, (t - large / 2.0, t + large / 2.0))
}

/// Position en travers des allées de l'entrée par le rez.
pub fn entree(plan: &Plan, acces: V2, large: f64) -> f64 {
    let cotes = quatre(plan);
    let (i, (a, b)) = passage(plan, &cotes, acces, large);
    cotes[i].boite((a, b), (0.0, 0.0)).iter().map(|p| p.y).sum::<f64>() / 4.0
}

pub struct Reglages {
    pub parement: Parement,
    pub voiles: Voiles,
    /// Part de vide des ventelles ou du mur.
    pub vide: f64,
    pub facade: f64,
    /// Hauteur libre sous dalle.
    pub libre: f64,
    pub entree: f64,
}

/// `acces` : entrées du site, dans le repère du plateau ; `controle` : voies du contrôle d'accès, qui
/// remplacent la première ; `arrivee` : passage d'une passerelle, qui les remplace toutes, et hauteur de terre au-dessus
/// du rez contre chaque côté, relevée à pas réguliers.
pub fn construire(plan: &Plan, r: &Reglages, acces: &[V2], controle: &[[V2; 4]], arrivee: Option<(usize, (f64, f64))>, terre: &[Vec<f64>; 4]) -> Enveloppe {
    let (x0, x1, large) = (plan.retrait, plan.longueur() - plan.retrait, plan.largeur());
    let cotes = quatre(plan);
    let acces = if arrivee.is_some() { &[] } else { acces };
    let mut passages: Vec<(usize, (f64, f64))> = acces.iter().skip(usize::from(!controle.is_empty())).map(|&a| passage(plan, &cotes, a, r.entree)).chain(arrivee).collect();
    if !controle.is_empty() {
        let c = cotes.iter().min_by(|a, b| {
            let d = |c: &Cote| controle.iter().flatten().map(|&p| c.repere(p).1.abs()).fold(f64::MAX, f64::min) * 100.0 + etendue(controle.iter().flatten().map(|&p| c.repere(p).1)).1;
            d(a).total_cmp(&d(b))
        }).unwrap();
        passages.push((c.i, etendue(controle.iter().flatten().map(|&p| c.repere(p).0))));
    }
    // Tours hélicoïdales qui coupent la rive.
    let tours: Vec<Vec<(f64, f64)>> = cotes
        .iter()
        .map(|c| {
            plan.rampes
                .iter()
                .filter_map(|x| {
                    let (a, b) = etendue(x.contour.iter().map(|&p| c.repere(p)).filter(|p| p.1 < 0.10 && p.0 > c.t.0 - 0.1 && p.0 < c.t.1 + 0.1).map(|p| p.0));
                    (b - a > 0.5).then_some((a, b))
                })
                .collect()
        })
        .collect();

    let mut e = Enveloppe::default();
    let mut par_cote: Vec<Vec<(f64, f64)>> = vec![Vec::new(); 4];
    for c in &cotes {
        let voulu = match r.voiles {
            Voiles::Aucun => false,
            Voiles::Pignons => c.i >= 2,
            Voiles::Longs => c.i < 2,
            Voiles::Tous => true,
        };
        if !voulu {
            continue;
        }
        let (files, autres) = if c.i < 2 { (&plan.axes_u, &plan.axes_v) } else { (&plan.axes_v, &plan.axes_u) };
        let nom = |k: usize, u: bool| if u { (k + 1).to_string() } else { lettre(k) };
        let file = nom(if c.i % 2 == 0 { 0 } else { autres.len() - 1 }, c.i >= 2);
        let l = c.t.1 - c.t.0;
        let n = if l > 40.0 { 2 } else { 1 };
        // Une travée entière, ou 5,00 m contre un poteau quand elle est plus longue que 8,00 m.
        let travees: Vec<(usize, (f64, f64))> = files.windows(2).enumerate().map(|(k, f)| (k, (f[0], if f[1] - f[0] > 8.0 { f[0] + 5.0 } else { f[1] }))).filter(|(_, (a, b))| b - a > 2.0).collect();
        let gene = |(a, b): (f64, f64)| {
            let croise = |t: &(f64, f64)| t.0 < b + 0.5 && t.1 > a - 0.5;
            tours[c.i].iter().any(croise) || passages.iter().any(|(i, t)| *i == c.i && croise(t))
        };
        let cage = |(a, b): (f64, f64)| plan.noyaux.iter().any(|x| { let q: Vec<(f64, f64)> = x.q.iter().map(|&p| c.repere(p)).collect(); etendue(q.iter().map(|p| p.1)).0 < 1.0 && { let t = etendue(q.iter().map(|p| p.0)); t.0 < b && t.1 > a } });
        for j in 0..n {
            let vise = c.t.0 + l * (2 * j + 1) as f64 / (2 * n) as f64;
            let choix = travees
                .iter()
                .filter(|(_, t)| !gene(*t) && !par_cote[c.i].contains(t))
                .min_by(|a, b| {
                    let cout = |t: (f64, f64)| ((t.0 + t.1) / 2.0 - vise).abs() + if cage(t) { 15.0 } else { 0.0 };
                    cout(a.1).total_cmp(&cout(b.1))
                });
            if let Some(&(k, t)) = choix {
                par_cote[c.i].push(t);
                e.voiles.push((c.boite(t, (r.facade - MUR, r.facade)), format!("VO/{file}/{}-{}", nom(k, c.i < 2), nom(k + 1, c.i < 2))));
            }
        }
    }

    let haut = match r.parement {
        Parement::Ouverte => (r.libre - GARDE_CORPS).max(0.0),
        _ => r.vide * r.libre,
    };
    let mut ouvertures = [0.0; 4];
    for c in &cotes {
        let mut trous = par_cote[c.i].clone();
        trous.extend(&tours[c.i]);
        // Un pignon de demi-niveaux change de hauteur en son milieu.
        if c.i >= 2 && plan.demi_niveaux() {
            trous.push((large / 2.0, large / 2.0));
        }
        let parois = reste(c.t, &trous);
        let (l, plein) = (c.t.1 - c.t.0, par_cote[c.i].iter().map(|t| t.1 - t.0).sum::<f64>());
        let tenu = parois.iter().map(|t| t.1 - t.0).sum::<f64>();
        ouvertures[c.i] = tenu * haut + (l - plein - tenu).max(0.0) * r.libre;
        // Aux angles, le mur d'un pignon s'arrête contre celui de la longue façade.
        let m = if c.i >= 2 && r.parement == Parement::Maconnerie { MUR } else { 0.0 };
        let pose = |t: (f64, f64)| (*c, (t.0.max(c.t.0 + m), t.1.min(c.t.1 - m)));
        e.parois.extend(parois.into_iter().map(pose));
        trous.extend(passages.iter().filter(|p| p.0 == c.i).map(|p| p.1));
        e.parois_entree.extend(reste(c.t, &trous).into_iter().map(pose));
    }
    // Contre la terre, une façade n'est ouverte qu'au-dessus d'elle : le niveau le plus fermé est le rez.
    let baie = if r.parement == Parement::Ouverte { haut } else { r.libre }.max(1e-9);
    let vide = |h: f64| ((r.libre - h) / baie).clamp(0.0, 1.0);
    for (o, h) in ouvertures.iter_mut().zip(terre).filter(|x| !x.1.is_empty()) {
        *o *= h.iter().map(|&h| vide(h)).sum::<f64>() / h.len() as f64;
    }
    e.surface = ouvertures.iter().sum();
    let max = super::normes::ps::PSLV_DISTANCE_FACADES.v;
    e.ouvert = [(0, large), (2, x1 - x0)]
        .into_iter()
        .filter(|&(_, distance)| distance < max)
        .map(|(i, _)| (ouvertures[i] + ouvertures[i + 1]) / (2.0 * (cotes[i].t.1 - cotes[i].t.0) * r.libre).max(1e-9))
        .fold(None, |m: Option<f64>, x| Some(m.map_or(x, |m| m.max(x))));
    e
}
