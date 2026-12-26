//! Le parc, à partir de sa file posée au bord de la route : plateaux, places, rampe, structure,
//! terre et hauteur. Dans le repère du parc, `s` court le long de la file depuis le pignon de la
//! rampe, `d` s'éloigne de la route.

use super::lieu::{plus_pres, Lieu, Passage};
use super::{Parti, Pente};
use crate::geom::{Quad, Region, V2};
use crate::model::Params;
use crate::normes::{accessibilite, nf, ps};

/// Hypothèses d'esquisse, à remplacer par celles du bureau d'études (m).
pub mod esquisse {
    pub const DALLE: f64 = 0.20;
    pub const POTEAU: f64 = 0.40;
    /// Hauteur des poutres, dalle comprise : portée / 22, 40 cm au moins.
    pub const ELANCEMENT: f64 = 22.0;
    pub const POUTRE_MIN: f64 = 0.40;
    pub const PORTE_A_FAUX: f64 = 1.25;
    pub const MUR: f64 = 0.30;
    /// Plus grande longueur sans joint de dilatation.
    pub const BLOC: f64 = 25.0;
    /// Du pignon au premier portique, et au dernier quand un escalier s'y loge.
    pub const BOUT: f64 = 1.25;
    pub const BOUT_ESCALIER: f64 = 1.50;
    /// Fouille sous les poutres.
    pub const FOUILLE: f64 = 0.15;
    /// Trottoir le long de la rampe, qui tient lieu d'escalier (PS 13, § 9).
    pub const TROTTOIR: f64 = 0.90;
    /// Bande libre à côté d'une place adaptée.
    pub const TRANSFERT: f64 = 1.20;
}
use esquisse::*;

/// Dévers des plateaux, vers l'aval.
const DEVERS: f64 = nf::PENTE_PLANCHER_MIN.v;

fn arrondi_haut(v: f64, pas: f64) -> f64 {
    (v / pas - 1e-6).ceil() * pas
}

// ---------------------------------------------------------------- la coupe

/// Bande d'un plateau : une rangée de places, ou une voie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bande {
    pub voie: bool,
    pub d0: f64,
    pub d1: f64,
}

pub fn bandes(coupe: &str, p: &Params) -> Vec<Bande> {
    let mut d = 0.0;
    coupe
        .chars()
        .map(|c| {
            let voie = c == 'v';
            let d0 = d;
            d += if voie { p.aisle } else { p.stall_d };
            Bande { voie, d0, d1: d }
        })
        .collect()
}

fn largeur(b: &[Bande]) -> f64 {
    b.last().map_or(0.0, |b| b.d1)
}

/// Files de poteaux d'un plateau : une près de la rive aval, d'autres si la portée l'exige, jamais
/// dans une voie du dessous ni à moins de 0,65 m d'elle. `imposees` : files qui montent plus haut.
fn files(b: &[Bande], dessous: &[Bande], o: &Pente, imposees: &[f64]) -> Vec<f64> {
    let (portee, fin, m) = (o.portee, largeur(b), nf::TAB3[0].0 + o.poteau() / 2.0);
    let voies = || dessous.iter().filter(|b| b.voie);
    let mut rive = fin - PORTE_A_FAUX;
    if let Some(v) = voies().find(|v| rive > v.d0 - m + 1e-6 && rive < v.d1 + m - 1e-6) {
        rive = if rive < (v.d0 + v.d1) / 2.0 { v.d0 - m } else { (v.d1 + m).min(fin) };
    }
    let mut f: Vec<f64> = imposees.iter().copied().filter(|&d| d < fin - 0.5).collect();
    if !imposees.iter().any(|&d| d < fin && (d - rive).abs() < 2.5) {
        f.push(rive);
    }
    f.sort_by(f64::total_cmp);
    f.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut i = 0;
    while i < f.len() {
        let x = if i > 0 { f[i - 1] } else { 0.0 };
        if f[i] - x <= portee + 1e-6 {
            i += 1;
            continue;
        }
        let milieu = (x + f[i]) / 2.0;
        let entre = |&d: &f64| d > x + 1.0 && d < f[i] - 1.0 && d - x <= portee;
        let libre = voies().flat_map(|v| [v.d0 - m, v.d1 + m]).filter(entre).min_by(|a, b| (a - milieu).abs().total_cmp(&(b - milieu).abs()));
        match libre.or(dessous.is_empty().then_some(milieu)) {
            Some(d) => f.insert(i, d),
            None => i += 1,
        }
    }
    f
}

pub fn portee(files: &[f64]) -> f64 {
    files.iter().scan(0.0, |x, &d| Some(d - std::mem::replace(x, d))).fold(0.0, f64::max)
}

/// Ce que la coupe d'un parti fixe avant toute implantation.
#[derive(Clone, Debug)]
pub struct Gabarit {
    pub parti: Parti,
    pub haut: Vec<Bande>,
    pub bas: Option<Vec<Bande>>,
    pub files: [Vec<f64>; 2],
    pub poutres: [f64; 2],
    /// Hauteur d'étage : 2,20 m libres sous les poutres, au moins.
    pub etage: f64,
    /// Côté des poteaux.
    pub poteau: f64,
    /// Le plus grand éloignement de la route.
    pub largeur: f64,
}

impl Gabarit {
    pub fn new(parti: Parti, p: &Params, o: &Pente) -> Gabarit {
        let (haut, bas) = parti.coupes();
        let (haut, bas) = (bandes(haut, p), bas.map(|b| bandes(b, p)));
        let fh = files(&haut, bas.as_deref().unwrap_or(&[]), o, &[]);
        let fb = bas.as_ref().map_or(Vec::new(), |b| files(b, &[], o, &fh));
        let poutre = |f: &[f64]| arrondi_haut(portee(f) / ELANCEMENT, 0.05).max(POUTRE_MIN);
        let poutres = [poutre(&fh), poutre(&fb)];
        Gabarit {
            parti,
            largeur: largeur(&haut).max(bas.as_ref().map_or(0.0, |b| largeur(b))),
            etage: arrondi_haut(nf::HAUTEUR_LIBRE.v + poutres[0] + 0.05, 0.05).max(o.etage.min(5.0)),
            poteau: o.poteau(),
            haut,
            bas,
            files: [fh, fb],
            poutres,
        }
    }

    /// Axe de la voie basse, où débouche la rampe.
    pub fn voie_basse(&self) -> Option<f64> {
        self.bas.as_ref()?.iter().find(|b| b.voie).map(|b| (b.d0 + b.d1) / 2.0)
    }

    /// Longueur hors trames : les deux bouts, dont l'un reçoit l'escalier du niveau bas.
    pub fn bouts(&self) -> f64 {
        BOUT + if self.bas.is_some() { BOUT_ESCALIER } else { BOUT }
    }

    /// Répartition pour `n` places par rangée : le groupe d'accès prend la place de quelques places
    /// courantes ; `None` si la file est trop courte pour lui.
    pub fn repartir(&self, n: usize, p: &Params) -> Option<Repartition> {
        let rangees = |b: &[Bande]| b.iter().filter(|b| !b.voie).count();
        let passage = if self.haut.iter().any(|b| b.voie) { nf::VOIE_DROITE_DOUBLE_SENS.v } else { 0.0 };
        let brut = rangees(&self.haut) * n + self.bas.as_ref().map_or(0, |b| rangees(b) * n - 1);
        (1..=n)
            .map(|pmr| {
                let prises = ((passage + pmr as f64 * p.pmr_w + TRANSFERT) / p.stall_w - 1e-6).ceil() as usize;
                Repartition { pmr, prises, places: (brut + pmr).saturating_sub(prises), passage }
            })
            .find(|r| (r.places as f64 * p.pmr_ratio - 1e-9).ceil() as usize <= r.pmr)
            .filter(|r| r.prises <= n)
    }
}

/// Places du parc, dont `pmr` adaptées ; le groupe d'accès (passage des voitures, places adaptées,
/// bande de transfert) occupe `prises` places courantes de la première rangée.
#[derive(Clone, Copy, Debug)]
pub struct Repartition {
    pub places: usize,
    pub pmr: usize,
    pub prises: usize,
    pub passage: f64,
}

// ---------------------------------------------------------------- l'implantation

/// Repère du parc : origine au pignon de la rampe, `u` le long de la route, `v` vers l'aval.
#[derive(Clone, Copy, Debug)]
pub struct Cadre {
    pub a: V2,
    pub u: V2,
    pub v: V2,
    pub trames: usize,
    /// Places entre deux portiques, et largeur d'une place.
    pub travee: usize,
    pub m: f64,
    pub l: f64,
}

impl Cadre {
    pub fn pos(&self, s: f64, d: f64) -> V2 {
        self.a + self.u * s + self.v * d
    }
    pub fn local(&self, q: V2) -> (f64, f64) {
        ((q - self.a).dot(self.u), (q - self.a).dot(self.v))
    }
    pub fn portique(&self, i: usize) -> f64 {
        BOUT + (i * self.travee) as f64 * self.m
    }
    /// Places par rangée.
    pub fn n(&self) -> usize {
        self.trames * self.travee
    }
}

/// Altitude du plateau haut : la route devant le parc, ramenée à une droite (moindres carrés) dont
/// la pente laisse les places adaptées à 2 % en tout sens.
#[derive(Clone, Copy, Debug)]
pub struct Altitude {
    pub z0: f64,
    /// Pente le long de la file.
    pub g: f64,
    /// Plus grand écart entre le plateau et la route.
    pub ecart: f64,
}

pub fn altitude(l: &Lieu, c: &Cadre) -> Altitude {
    let devant = |marge: f64| -> Vec<(f64, f64)> {
        l.route
            .releve
            .iter()
            .filter_map(|&(q, z)| {
                let (s, d) = c.local(q);
                (s > -marge && s < c.l + marge && d < 1.0 && d > -l.ecart - 6.0).then_some((s, z))
            })
            .collect()
    };
    let mut v = devant(0.5);
    if v.len() < 3 {
        v = devant(15.0);
    }
    if v.is_empty() {
        v = vec![(0.0, l.terrain.z(c.pos(0.0, 0.0))), (c.l, l.terrain.z(c.pos(c.l, 0.0)))];
    }
    let n = v.len() as f64;
    let (ms, mz) = (v.iter().map(|q| q.0).sum::<f64>() / n, v.iter().map(|q| q.1).sum::<f64>() / n);
    let (ss, sz) = v.iter().fold((0.0, 0.0), |(a, b), q| (a + (q.0 - ms).powi(2), b + (q.0 - ms) * (q.1 - mz)));
    let max = (accessibilite::PMR_DEVERS_MAX.v.powi(2) - DEVERS * DEVERS).sqrt() - 2e-4;
    let g = if ss > 1.0 { (sz / ss).clamp(-max, max) } else { 0.0 };
    let z0 = mz - g * ms;
    Altitude { z0, g, ecart: v.iter().map(|q| (z0 + g * q.0 - q.1).abs()).fold(0.0, f64::max) }
}

/// Distance du parc aux limites voisines : négative s'il sort du terrain ou couvre un obstacle.
pub fn recul(l: &Lieu, c: &Cadre, largeur: f64, plancher: f64) -> f64 {
    let sous = |q: V2| {
        let (s, d) = c.local(q);
        s > 0.0 && s < c.l && d > 0.0 && d < largeur
    };
    if l.obstacle_dans(sous) {
        return f64::NEG_INFINITY;
    }
    let pas = |long: f64| (long / 2.0).ceil().max(1.0) as usize;
    let (ns, nd) = (pas(c.l), pas(largeur - 1.0));
    let mut min = f64::INFINITY;
    let aval = (0..=ns).map(|i| c.pos(c.l * i as f64 / ns as f64, largeur));
    let pignons = (0..=nd).flat_map(|j| {
        let d = 1.0 + (largeur - 1.0) * j as f64 / nd as f64;
        [c.pos(0.0, d), c.pos(c.l, d)]
    });
    for q in aval.chain(pignons) {
        min = min.min(l.recul(q));
        if min < plancher {
            break;
        }
    }
    min
}

// ---------------------------------------------------------------- la rampe

/// Point de l'axe de la rampe ; demi-largeurs à gauche et à droite de la descente.
#[derive(Clone, Copy, Debug)]
pub struct PointRampe {
    pub p: V2,
    pub u: V2,
    pub s: f64,
    pub z: f64,
    pub g: f64,
    pub d: f64,
}

#[derive(Clone, Debug)]
pub struct Rampe {
    pub points: Vec<PointRampe>,
    pub longueur: f64,
    pub pente: f64,
}

impl Rampe {
    /// Bord gauche puis bord droit, élargis de `k`.
    pub fn bords(&self, k: f64) -> [Vec<V2>; 2] {
        [
            self.points.iter().map(|q| q.p + q.u.left() * (q.g + k)).collect(),
            self.points.iter().map(|q| q.p - q.u.left() * (q.d + k)).collect(),
        ]
    }
    pub fn contour(&self, k: f64) -> Vec<V2> {
        let [g, mut d] = self.bords(k);
        d.reverse();
        [g, d].concat()
    }
}

/// Profil en long d'une descente de hauteur `h` : `l0` mètres à la pente `p0` au départ, raccord de
/// rayon 10 m, pente constante `p`, raccord de rayon 15 m au pied.
pub struct Profil {
    pub l: f64,
    h: f64,
    p0: f64,
    l0: f64,
    pub p: f64,
}

impl Profil {
    const SOMMET: f64 = nf::RAYON_SOMMET_MIN.v;
    const PIED: f64 = nf::RAYON_PIED_MIN.v;

    /// Longueur qu'il faut pour descendre de `h` à la pente `p`, en partant à la pente du débouché.
    pub fn longueur(h: f64, p: f64) -> f64 {
        let (p0, l0) = (nf::PENTE_DEBOUCHE_MAX.v, nf::LONGUEUR_DEBOUCHE.v);
        let (sommet, pied) = (Self::SOMMET * (p - p0), Self::PIED * p);
        l0 + sommet + pied + (h - p0 * l0 - sommet * (p + p0) / 2.0 - pied * p / 2.0) / p
    }

    /// `None` si la descente est trop raide, ou si les deux raccords se touchent.
    fn new(l: f64, h: f64, p0: f64, l0: f64, max: f64) -> Option<Profil> {
        if h <= 0.0 {
            return None;
        }
        // Plus petite racine de h = c + b·p − r·p²/2, la descente cumulée des quatre tronçons.
        let pente = |r: f64, b: f64, c: f64| {
            let d = b * b - 2.0 * r * (h - c);
            (d >= 0.0).then(|| (b - d.sqrt()) / r)
        };
        let p = pente(Self::SOMMET + Self::PIED, l - l0 + Self::SOMMET * p0, p0 * l0 - Self::SOMMET * p0 * p0 / 2.0)?;
        // Descente douce : la même pente du départ au pied.
        let (p0, p) = if p < p0 { pente(Self::PIED, l, 0.0).map(|p| (p, p))? } else { (p0, p) };
        (p <= max).then_some(Profil { l, h, p0, l0, p })
    }

    /// Descente depuis le départ, à l'abscisse `s`.
    fn descente(&self, s: f64) -> f64 {
        let (p0, p, l0) = (self.p0, self.p, self.l0);
        let (s1, s2) = (l0 + Self::SOMMET * (p - p0), self.l - Self::PIED * p);
        let sommet = |s: f64| p0 * s + (s - l0).powi(2) / (2.0 * Self::SOMMET);
        if s < l0 {
            p0 * s
        } else if s < s1 {
            sommet(s)
        } else if s < s2 {
            sommet(s1) + p * (s - s1)
        } else {
            self.h - (self.l - s).powi(2) / (2.0 * Self::PIED)
        }
    }
}

/// Tracé d'une rampe : une droite de `l1` mètres depuis la route, un virage de 8,50 m de rayon, puis
/// une droite dans l'axe de la voie basse.
pub struct Trace {
    depart: V2,
    z0: f64,
    /// Direction de départ, et sa rotation depuis l'arrivée (radians).
    e: V2,
    phi: f64,
    l1: f64,
    centre: V2,
    /// Direction d'arrivée ; +1 si la rampe tourne à droite, −1 à gauche.
    u: V2,
    sens: f64,
    trottoir: f64,
    pub profil: Profil,
}

impl Trace {
    const R: f64 = nf::RAYON_EXTERIEUR_MIN.v;

    /// Demi-largeurs à gauche et à droite : ligne droite (`k` = 0) ou virage (`k` = 1), 3,50 m à
    /// l'intérieur et 3,00 m à l'extérieur. Le trottoir est du côté intérieur.
    fn largeurs(sens: f64, k: f64, trottoir: f64) -> (f64, f64) {
        let droite = nf::VOIE_DROITE_DOUBLE_SENS.v / 2.0;
        let dehors = droite + k * (nf::VOIE_COURBE_EXTERIEURE.v - droite);
        let dedans = droite + k * (nf::VOIE_COURBE_INTERIEURE.v - droite) + trottoir;
        if sens > 0.0 {
            (dehors, dedans)
        } else {
            (dedans, dehors)
        }
    }

    fn point(&self, s: f64) -> PointRampe {
        let arc = Self::R * self.phi;
        let k = ((s - self.l1 + 2.0).min(self.l1 + arc + 2.0 - s) / 2.0).clamp(0.0, 1.0);
        let (g, d) = Self::largeurs(self.sens, k, self.trottoir);
        let (p, u) = if s < self.l1 {
            (self.depart + self.e * s, self.e)
        } else {
            let reste = (self.phi - (s - self.l1) / Self::R).max(0.0);
            let u = self.u.rot(reste.cos(), self.sens * reste.sin());
            (self.centre + u.left() * (self.sens * Self::R) + self.u * (s - self.l1 - arc).max(0.0), u)
        };
        PointRampe { p, u, s, z: self.z0 - self.profil.descente(s), g, d }
    }

    fn rampe(&self) -> Rampe {
        let n = (self.profil.l / 0.5).ceil() as usize;
        Rampe { points: (0..=n).map(|i| self.point(self.profil.l * i as f64 / n as f64)).collect(), longueur: self.profil.l, pente: self.profil.p }
    }
}

/// Ce que la rampe rencontre sur toute sa largeur au point `p`, 30 cm compris de chaque côté. Cinq
/// points en travers : aucun bâtiment ne tient entre eux.
fn travers(l: &Lieu, p: V2, u: V2, (g, d): (f64, f64)) -> Passage {
    let mut pire = Passage::Libre;
    for i in 0..5 {
        let k = -d - 0.3 + (g + d + 0.6) * i as f64 / 4.0;
        match l.passage(p + u.left() * k) {
            Passage::Bloque => return Passage::Bloque,
            Passage::Route => pire = Passage::Route,
            Passage::Libre => {}
        }
    }
    pire
}

/// Longueur de la droite de départ : du virage au bord de la chaussée, entre 0,25 et 16 m.
fn jusqu_au_bord(l: &Lieu, q: V2, vers: V2) -> Option<f64> {
    const MAX: f64 = 16.0;
    let w = l.route.largeur / 2.0;
    let mut min = f64::INFINITY;
    // Le bord de la chaussée est à `w` de l'axe : deux droites, et un cercle à chaque sommet.
    for &(a, d, long) in &l.route.segments {
        let r = q - a;
        if r.dot(r) > (MAX + w + long).powi(2) {
            continue;
        }
        let (x, y, dx, dy) = (r.dot(d), r.cross(d), vers.dot(d), vers.cross(d));
        if y.abs() <= w && (0.0..=long).contains(&x) {
            return None;
        }
        let t = (y.signum() * w - y) / dy;
        if t >= 0.0 && (0.0..=long).contains(&(x + dx * t)) {
            min = min.min(t);
        }
        for r in [r, r - d * long] {
            let (m, n) = (-r.dot(vers), r.cross(vers));
            if m > 0.0 && n.abs() < w {
                min = min.min((m - (w * w - n * n).sqrt()).max(0.0));
            }
        }
    }
    (0.25..=MAX).contains(&min).then_some(min)
}

/// Rampe du pignon, jusqu'à la voie basse (`axe` : son éloignement de la route) qu'elle rejoint à
/// l'altitude `z`. La moins chère qui passe, `None` si aucune.
pub fn rampe(l: &Lieu, c: &Cadre, axe: f64, z: f64) -> Option<Trace> {
    const PAS: f64 = 0.5;
    /// La rampe quitte la chaussée dans ses cinq premiers mètres.
    const SORTIE: f64 = 5.0;
    /// Le virage tourne de 70 à 200 degrés, de 5 en 5.
    const TOUR: [usize; 2] = [14, 40];
    let r = Trace::R;
    // L'aval est à gauche de la file : la rampe tourne à droite ; sinon à gauche.
    let sens = c.u.cross(c.v).signum();
    let (droite, virage) = (Trace::largeurs(sens, 0.0, l.trottoir), Trace::largeurs(sens, 1.0, l.trottoir));
    let mut directions = vec![c.u];
    let (sin, cos) = 5f64.to_radians().sin_cos();
    (0..TOUR[1]).for_each(|k| directions.push(directions[k].rot(cos, sens * sin)));
    let mut mieux: Option<(f64, Trace)> = None;
    let mut verifie = 0.0;
    // Droite d'arrivée : courte de préférence, plus longue si la descente le demande.
    for l2 in [0.0, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0] {
        // Dès qu'elle bute, les suivantes buteront aussi.
        while verifie <= l2 + 1e-9 {
            if travers(l, c.pos(-verifie, axe), c.u, droite) != Passage::Libre {
                return mieux.map(|m| m.1);
            }
            verifie += PAS;
        }
        let centre = c.pos(-l2, axe) - c.v * r;
        let arc = |k: usize| centre + directions[k].left() * (sens * r);
        // Le virage bute surtout à son extrémité : elle d'abord.
        if travers(l, arc(TOUR[0]), directions[TOUR[0]], virage) == Passage::Bloque {
            continue;
        }
        // Puis il se remonte depuis l'arrivée, jusqu'à ce qu'il bute.
        let mut sur_route = None;
        for k in 1..=TOUR[1] {
            let (phi, e, q) = (((5 * k) as f64).to_radians(), directions[k], arc(k));
            match travers(l, q, e, virage) {
                Passage::Bloque => break,
                Passage::Route => sur_route = sur_route.or(Some(phi)),
                Passage::Libre => {}
            }
            let trop_sur_route = sur_route.is_some_and(|b| r * (phi - b) > SORTIE);
            if trop_sur_route || mieux.as_ref().is_some_and(|m| r * phi + l2 >= m.0) {
                break;
            }
            if k < TOUR[0] {
                continue;
            }
            let Some(l1) = jusqu_au_bord(l, q, -e) else { continue };
            if sur_route.is_some_and(|b| l1 + r * (phi - b) > SORTIE) {
                continue;
            }
            let depart = q - e * l1;
            let z0 = l.terrain.z(depart);
            let Some(profil) = Profil::new(l1 + r * phi + l2, z0 - z, nf::PENTE_DEBOUCHE_MAX.v, nf::LONGUEUR_DEBOUCHE.v, l.rampe_max) else { continue };
            // La sortie se prend plutôt d'équerre avec la route.
            let biais = l.route.segments[plus_pres(depart, &l.route.axe).2].1.dot(e).abs();
            let cout = profil.l + 4.0 * (100.0 * profil.p - 14.0).max(0.0) + 8.0 * (biais - 0.3).max(0.0);
            let degage = || {
                (1..=(l1 / PAS) as usize).all(|i| {
                    let t = i as f64 * PAS;
                    match travers(l, q - e * t, e, if t < 2.0 { virage } else { droite }) {
                        Passage::Bloque => false,
                        Passage::Route => l1 - t <= SORTIE,
                        Passage::Libre => true,
                    }
                })
            };
            if mieux.as_ref().is_none_or(|m| cout < m.0) && degage() {
                mieux = Some((cout, Trace { depart, z0, e, phi, l1, centre, u: c.u, sens, trottoir: l.trottoir, profil }));
            }
        }
    }
    mieux.map(|m| m.1)
}

// ---------------------------------------------------------------- le parc

#[derive(Clone, Debug)]
pub struct Plateau<'a> {
    pub bandes: &'a [Bande],
    pub largeur: f64,
    pub files: &'a [f64],
    pub poutre: f64,
    /// Profondeur sous le plateau haut (m).
    pub sous: f64,
    pub places: Vec<Place>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Usage {
    Courante,
    Adaptee,
    /// Au fond du niveau bas, laissée libre pour faire demi-tour.
    Retournement,
}

/// Place, dans le repère du parc : `front` donne sur la voie, `fond` est à l'opposé.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub s: f64,
    pub l: f64,
    pub front: f64,
    pub fond: f64,
    pub usage: Usage,
}

#[derive(Clone, Copy, Debug)]
pub struct Poteau {
    pub s: f64,
    pub d: f64,
    pub z0: f64,
    pub z1: f64,
}

/// Raccord entre la route et le parc à l'abscisse `s` : bord de la chaussée existante, bord de la
/// chaussée élargie, rive du parc (point et altitude).
#[derive(Clone, Copy, Debug)]
pub struct Raccord {
    pub s: f64,
    pub largeur: f64,
    pub route: (V2, f64),
    pub elargie: (V2, f64),
    pub rive: (V2, f64),
}

pub struct Parc<'a> {
    pub lieu: &'a Lieu,
    pub gabarit: &'a Gabarit,
    pub cadre: Cadre,
    pub altitude: Altitude,
    pub etage: f64,
    pub plateaux: Vec<Plateau<'a>>,
    /// Entrée des voitures sur le plateau haut, et bande de transfert des places adaptées.
    pub entree: Option<[f64; 2]>,
    pub transfert: [f64; 2],
    pub rampe: Option<Rampe>,
    /// Portiques dédoublés par un joint de dilatation, et longueur du plus grand bloc.
    pub joints: Vec<usize>,
    pub bloc: f64,
    pub poteaux: Vec<Poteau>,
    /// Appuis de la rampe au-dessus du sol.
    pub piles: Vec<(V2, f64, f64)>,
    pub raccords: Vec<Raccord>,
    pub deblai: f64,
    pub remblai: f64,
    pub recul: f64,
}

impl<'a> Parc<'a> {
    /// Plateaux et poteaux seuls : de quoi comparer des implantations.
    pub fn ebauche(lieu: &'a Lieu, gabarit: &'a Gabarit, cadre: Cadre, etage: f64) -> Parc<'a> {
        let plateau = |b: &'a [Bande], k: usize| Plateau {
            bandes: b,
            largeur: largeur(b),
            files: &gabarit.files[k],
            poutre: gabarit.poutres[k],
            sous: k as f64 * etage,
            places: Vec::new(),
        };
        let mut plateaux = vec![plateau(&gabarit.haut, 0)];
        plateaux.extend(gabarit.bas.as_ref().map(|b| plateau(b, 1)));
        let mut parc = Parc {
            lieu,
            gabarit,
            cadre,
            altitude: altitude(lieu, &cadre),
            etage,
            plateaux,
            entree: None,
            transfert: [0.0; 2],
            rampe: None,
            joints: Vec::new(),
            bloc: cadre.l,
            poteaux: Vec::new(),
            piles: Vec::new(),
            raccords: Vec::new(),
            deblai: 0.0,
            remblai: 0.0,
            recul: 0.0,
        };
        parc.porter();
        parc
    }

    /// Le parc complet : places, rampe, terre.
    pub fn new(lieu: &'a Lieu, gabarit: &'a Gabarit, cadre: Cadre, etage: f64, p: &Params, o: &Pente) -> Option<Parc<'a>> {
        let rep = gabarit.repartir(cadre.n(), p)?;
        let mut parc = Parc::ebauche(lieu, gabarit, cadre, etage);
        parc.recul = recul(lieu, &cadre, gabarit.largeur, f64::NEG_INFINITY);
        parc.placer(&rep, p);
        parc.rampe = parc.tracer_rampe();
        parc.terrasser(o);
        Some(parc)
    }

    /// Rampe jusqu'à la voie basse, si le parti en a une et qu'elle passe.
    pub fn tracer_rampe(&self) -> Option<Rampe> {
        let axe = self.gabarit.voie_basse()?;
        rampe(self.lieu, &self.cadre, axe, self.z(1, 0.0, axe)).map(|t| t.rampe())
    }

    /// Terre à creuser sous le plateau le plus bas, sur une maille de `pas` mètres.
    pub fn fouille(&self, pas: f64) -> f64 {
        let mailles = |l: f64| (l / pas).round().max(1.0) as usize;
        let (ns, nd) = (mailles(self.cadre.l), mailles(self.largeur()));
        let (ds, dd) = (self.cadre.l / ns as f64, self.largeur() / nd as f64);
        let mut v = 0.0;
        for i in 0..ns {
            for j in 0..nd {
                let (s, d) = ((i as f64 + 0.5) * ds, (j as f64 + 0.5) * dd);
                v += (self.naturel(s, d) - self.sol(s, d)).max(0.0) * ds * dd;
            }
        }
        v
    }

    /// Altitude du plateau `k`.
    pub fn z(&self, k: usize, s: f64, d: f64) -> f64 {
        self.altitude.z0 + self.altitude.g * s - DEVERS * d - self.plateaux[k].sous
    }

    /// Terrain naturel.
    pub fn naturel(&self, s: f64, d: f64) -> f64 {
        self.lieu.terrain.z(self.cadre.pos(s, d))
    }

    /// Sol fini sous le parc : le terrain naturel, creusé où il gêne les poutres.
    pub fn sol(&self, s: f64, d: f64) -> f64 {
        self.naturel(s, d).min(self.sous_face(s, d) - FOUILLE)
    }

    /// Sous-face des poutres du plateau le plus bas à cet éloignement de la route.
    fn sous_face(&self, s: f64, d: f64) -> f64 {
        let k = self.plateaux.iter().rposition(|n| d <= n.largeur + 1e-9).unwrap_or(0);
        self.z(k, s, d) - self.plateaux[k].poutre
    }

    /// La file se lit-elle dans le sens de la route ? Retournée, sa rampe est à l'autre bout.
    pub fn dans_le_sens(&self) -> bool {
        self.cadre.u.left().dot(self.cadre.v) * self.lieu.route.cote > 0.0
    }
    pub fn largeur(&self) -> f64 {
        self.gabarit.largeur
    }

    fn placer(&mut self, rep: &Repartition, p: &Params) {
        let (n, m) = (self.cadre.n(), self.cadre.m);
        let abscisse = |j: usize| BOUT + j as f64 * m;
        // Groupe d'accès : au milieu de la première rangée, calé sur un portique ; en bout de file
        // quand les places se prennent depuis la route.
        let debut = if rep.passage > 0.0 { (n - rep.prises) / 2 / self.cadre.travee * self.cadre.travee } else { n - rep.prises };
        for (k, plateau) in self.plateaux.iter_mut().enumerate() {
            let rangees: Vec<Bande> = plateau.bandes.iter().copied().filter(|b| !b.voie).collect();
            for (r, b) in rangees.iter().enumerate() {
                let voie_apres = plateau.bandes.iter().any(|v| v.voie && (v.d0 - b.d1).abs() < 1e-9);
                let (front, fond) = if voie_apres { (b.d1, b.d0) } else { (b.d0, b.d1) };
                let place = |s: f64, l: f64, usage: Usage| Place { s, l, front, fond, usage };
                let groupe = if k == 0 && r == 0 { debut..debut + rep.prises } else { 0..0 };
                for j in (0..n).filter(|j| !groupe.contains(j)) {
                    let fin = k == 1 && r + 1 == rangees.len() && j + 1 == n;
                    plateau.places.push(place(abscisse(j), m, if fin { Usage::Retournement } else { Usage::Courante }));
                }
                if !groupe.is_empty() {
                    let mut s = abscisse(debut);
                    if rep.passage > 0.0 {
                        self.entree = Some([s, s + rep.passage]);
                        s += rep.passage;
                    }
                    let transfert = abscisse(debut + rep.prises) - s - rep.pmr as f64 * p.pmr_w;
                    for i in 0..rep.pmr {
                        plateau.places.push(place(s, p.pmr_w, Usage::Adaptee));
                        s += p.pmr_w;
                        if i == 0 {
                            self.transfert = [s, s + transfert];
                            s += transfert;
                        }
                    }
                }
            }
        }
    }

    /// Portiques à chaque trame, joints de dilatation, poteaux jusqu'au sol.
    fn porter(&mut self) {
        let c = self.cadre;
        let blocs = (c.l / BLOC - 1e-6).ceil() as usize;
        self.joints = (1..blocs).map(|i| (i as f64 * c.trames as f64 / blocs as f64).round() as usize).collect();
        let coupes: Vec<f64> = [0.0].into_iter().chain(self.joints.iter().map(|&i| c.portique(i))).chain([c.l]).collect();
        self.bloc = coupes.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        let bas = &self.plateaux[self.plateaux.len() - 1];
        let mut files: Vec<(f64, usize)> = bas.files.iter().map(|&d| (d, self.plateaux.len() - 1)).collect();
        files.extend(self.plateaux[0].files.iter().filter(|&&d| d > bas.largeur).map(|&d| (d, 0)));
        for i in 0..=c.trames {
            let s = c.portique(i);
            let dedouble = self.joints.contains(&i);
            for s in if dedouble { vec![s - 0.25, s + 0.25] } else { vec![s] } {
                for &(d, k) in &files {
                    self.poteaux.push(Poteau { s, d, z0: self.sol(s, d), z1: self.z(k, s, d) - self.plateaux[k].poutre });
                }
            }
        }
    }

    /// Mur sous la route, au droit de l'abscisse `s` : pied et tête.
    pub fn mur(&self, s: f64) -> [f64; 2] {
        [self.sol(s, 0.0).min(self.naturel(s, 0.0)), self.z(0, s, 0.0)]
    }

    /// Terre : creusée sous le plateau le plus bas et dans la rampe, remise sous la route élargie.
    fn terrasser(&mut self, o: &Pente) {
        self.deblai = self.fouille(0.5);
        self.raccords = self.raccorder(o);
        let point = |a: (V2, f64), b: (V2, f64), t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        for w in self.raccords.windows(2) {
            let (f, e) = (w[0], w[1]);
            let long = ((e.route.0 - f.route.0).len() + (e.rive.0 - f.rive.0).len()) / 2.0;
            let large = (e.rive.0 - e.route.0).len();
            for t in [0.1, 0.3, 0.5, 0.7, 0.9] {
                let (q, z) = point(e.route, e.rive, t);
                let v = long * large * 0.2 * (z - self.lieu.terrain.z(q));
                if v > 0.0 {
                    self.remblai += v;
                } else {
                    self.deblai -= v;
                }
            }
        }
        let Some(r) = &self.rampe else { return };
        const TABLIER: f64 = 0.35;
        let sol = |q: &PointRampe, k: f64| self.lieu.terrain.z(q.p + q.u.left() * k);
        for w in r.points.windows(2) {
            let (q, ds) = (w[1], w[1].s - w[0].s);
            let n = ((q.g + q.d) / 0.5).round() as usize;
            let pas = (q.g + q.d) / n as f64;
            for j in 0..n {
                self.deblai += (sol(&q, -q.d + (j as f64 + 0.5) * pas) - q.z + TABLIER).max(0.0) * pas * ds;
            }
        }
        let mut s = 3.0;
        while s < r.longueur - 1.0 {
            let q = r.points[(s / r.longueur * (r.points.len() - 1) as f64).round() as usize];
            for k in [-q.d + 0.8, q.g - 0.5] {
                let (z0, z1) = (sol(&q, k), q.z - TABLIER);
                if z1 - z0 > 0.6 {
                    self.piles.push((q.p + q.u.left() * k, z0, z1));
                }
            }
            s += 4.5;
        }
    }

    /// Bande entre la chaussée existante et le parc, avec un biseau à chaque bout.
    fn raccorder(&self, o: &Pente) -> Vec<Raccord> {
        let (c, route) = (self.cadre, &self.lieu.route);
        let (bord, plus) = (route.largeur / 2.0, (o.largeur_route - route.largeur).max(0.0));
        let rampe = self.rampe.as_ref().map(|r| Region::new(vec![r.contour(0.3)]));
        let (avant, apres) = (7.0, 6.0);
        let n = (c.l + avant + apres).round() as usize;
        (0..=n)
            .map(|i| i as f64 * (c.l + avant + apres) / n as f64 - avant)
            .filter_map(|s| {
                let p = c.pos(s, 0.0);
                let (d, q, _) = plus_pres(p, &route.axe);
                let k = if s < 0.0 { 1.0 + s / avant } else if s > c.l { 1.0 - (s - c.l) / apres } else { 1.0 };
                let (vers, large) = ((p - q).norm(), (d - bord).max(0.0) * k.max(0.0));
                let zr = self.lieu.terrain.z(q);
                let z = zr + (self.z(0, s.clamp(0.0, c.l), 0.0) - zr) * k.max(0.0);
                let a = |x: f64| (q + vers * (bord + x), if large > 1e-6 { zr + (z - zr) * x / large } else { zr });
                let r = Raccord { s, largeur: large, route: a(0.0), elargie: a(plus.min(large)), rive: a(large) };
                let coupe = s < 0.0 && rampe.as_ref().is_some_and(|z| z.contains(r.route.0) || z.contains(r.rive.0));
                (!coupe).then_some(r)
            })
            .collect()
    }

    // ------------------------------------------------------------ mesures

    fn abscisses(&self, pas: f64) -> impl Iterator<Item = f64> {
        let (l, n) = (self.cadre.l, (self.cadre.l / pas).ceil() as usize);
        (0..=n).map(move |i| l * i as f64 / n as f64)
    }

    /// Hauteur à l'égout : du plateau au sol, ou au plateau qui le déborde, à l'aplomb de chaque rive,
    /// relevée tous les `pas` mètres.
    pub fn hauteur(&self, pas: f64) -> f64 {
        let mut max: f64 = 0.0;
        for s in self.abscisses(pas) {
            for (k, n) in self.plateaux.iter().enumerate() {
                let pied = match self.plateaux.get(k + 1) {
                    Some(b) if b.largeur > n.largeur + 0.1 => self.z(k + 1, s, n.largeur),
                    _ => self.sol(s, n.largeur),
                };
                max = max.max(self.z(k, s, n.largeur) - pied);
            }
        }
        max
    }

    /// Hauteur frontale : du sol au pied de la façade la plus basse jusqu'au plus haut des plateaux.
    pub fn hauteur_frontale(&self) -> f64 {
        let bas = self.abscisses(0.5).map(|s| self.sol(s, self.largeur())).fold(f64::INFINITY, f64::min);
        self.z(0, 0.0, 0.0).max(self.z(0, self.cadre.l, 0.0)) - bas
    }

    pub fn hauteur_mur(&self) -> f64 {
        self.abscisses(0.5).map(|s| self.mur(s)).map(|[a, b]| b - a).fold(0.0, f64::max)
    }

    /// Bande comprise entre la chaussée existante et le parc.
    pub fn elargissement(&self) -> Vec<V2> {
        self.raccords.iter().map(|r| r.route.0).chain(self.raccords.iter().rev().map(|r| r.rive.0)).collect()
    }

    /// Ce que le parc, sa rampe et la route élargie occupent chez les voisins.
    pub fn emprises(&self) -> Vec<(String, f64, f64)> {
        let (l, d) = (self.cadre.l, self.largeur());
        let dalle = [(0.0, 0.0), (l, 0.0), (l, d), (0.0, d)].map(|(s, d)| self.cadre.pos(s, d)).to_vec();
        let formes = [dalle, self.elargissement()].into_iter().chain(self.rampe.as_ref().map(|r| r.contour(0.0)));
        self.lieu.emprises(formes.map(|c| Region::new(vec![c])).collect())
    }

    pub fn surface(&self) -> f64 {
        self.plateaux.iter().map(|n| n.largeur * self.cadre.l).sum()
    }

    pub fn places(&self) -> impl Iterator<Item = (usize, &Place)> {
        self.plateaux.iter().enumerate().flat_map(|(k, n)| n.places.iter().map(move |q| (k, q))).filter(|(_, q)| q.usage != Usage::Retournement)
    }

    /// Places du niveau bas sous le plateau haut.
    pub fn couvertes(&self) -> usize {
        self.places().filter(|(k, q)| *k == 1 && (q.front + q.fond) / 2.0 < self.plateaux[0].largeur).count()
    }

    /// Part ouverte de chaque pignon du niveau bas, sur la hauteur libre (PS 3).
    pub fn ouverture_pignons(&self) -> [f64; 2] {
        let k = self.plateaux.len() - 1;
        let large = self.plateaux[k].largeur;
        let h = nf::HAUTEUR_LIBRE.v;
        [0.0, self.cadre.l].map(|s| {
            let n = (large / 0.5).round() as usize;
            let vides = (0..n).map(|j| {
                let d = (j as f64 + 0.5) * large / n as f64;
                let z = self.z(k, s, d);
                ((z + h - z.max(self.naturel(s, d))) / h).clamp(0.0, 1.0)
            });
            vides.sum::<f64>() / n as f64
        })
    }

    /// Parc largement ventilé (PS 3) : pignons ouverts à moitié, à moins de 75 m l'un de l'autre.
    pub fn ventile(&self) -> bool {
        self.ouverture_pignons().iter().all(|&v| v >= ps::PSLV_OUVERTURE_FACADES.v) && self.cadre.l < ps::PSLV_DISTANCE_FACADES.v
    }

    /// Volée du niveau bas, au pignon opposé à la rampe, en marches de 17 × 28 cm : son bord, son
    /// départ, son giron et le nombre de marches.
    pub fn marches(&self) -> Option<(f64, f64, f64, usize)> {
        self.gabarit.bas.as_ref()?;
        Some((self.cadre.l - BOUT_ESCALIER + 0.05, 0.3, 0.28, (self.etage / 0.17).ceil() as usize))
    }

    pub fn escalier(&self) -> Option<Quad> {
        let (s0, d0, giron, n) = self.marches()?;
        let (s1, d1) = (self.cadre.l - 0.05, d0 + giron * n as f64);
        let c = |s: f64, d: f64| self.cadre.pos(s, d);
        Some(Quad([c(s0, d0), c(s1, d0), c(s1, d1), c(s0, d1)]))
    }

    pub fn poly(&self, q: &Place) -> Quad {
        let c = |s: f64, d: f64| self.cadre.pos(s, d);
        Quad([c(q.s, q.fond), c(q.s + q.l, q.fond), c(q.s + q.l, q.front), c(q.s, q.front)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La descente arrive au pied sans ressaut, jamais plus raide que la pente annoncée, et la
    /// longueur se retrouve à partir de cette pente.
    #[test]
    fn le_profil_de_la_rampe_est_continu() {
        let profil = |l: f64, h: f64| Profil::new(l, h, nf::PENTE_DEBOUCHE_MAX.v, nf::LONGUEUR_DEBOUCHE.v, nf::PENTE_RAMPE_MAX.v);
        for (l, h) in [(20.0, 2.65), (24.0, 2.65), (40.0, 4.5), (30.0, 1.0), (60.0, 2.65)] {
            let p = profil(l, h).unwrap();
            assert!((p.descente(l) - h).abs() < 1e-6, "{l} m pour {h} m");
            let pas = l / 600.0;
            for i in 0..600 {
                let pente = (p.descente(pas * (i + 1) as f64) - p.descente(pas * i as f64)) / pas;
                assert!(pente > -1e-9 && pente < p.p + 1e-6, "{pente} pour {}", p.p);
            }
            if p.p > nf::PENTE_DEBOUCHE_MAX.v {
                assert!((Profil::longueur(h, p.p) - l).abs() < 1e-6);
            }
        }
        assert!(profil(18.0, 2.65).is_none(), "trop raide");
        assert!(profil(30.0, -0.2).is_none(), "la route est plus basse que le pied");
    }
}
