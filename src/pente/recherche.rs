//! Recherche de la position : pour un parti, la file la plus courte qui tient le programme, sinon la
//! plus longue que porte le terrain, au plus près de la route.

use super::lieu::{abscisses, plus_pres, point_a, Lieu};
use super::parc::{rampe, recul, Cadre, Gabarit, Parc, Profil};
use super::{FileIn, Pente};
use crate::geom::{v2, V2};
use crate::model::Params;

/// Plus longue file étudiée (m).
const FILE_MAX: f64 = 120.0;
/// Hauteur d'étage au plus : au-delà, la rampe ne tient plus dans un seul virage.
const ETAGE_MAX: f64 = 4.5;
/// Angles essayés entre la file et la route (degrés), avant réglage fin ; un sur deux en calcul rapide.
const ANGLES: std::ops::RangeInclusive<i32> = -15..=15;
/// Autour d'une position donnée : glissement (m) et rotation (degrés) essayés, portiques en moins.
const GLISSER: i32 = 40;
const TOURNER: i32 = 30;
const RACCOURCIR: usize = 8;
/// De part et d'autre de la file, longueur de route qui la tient à distance (m).
const LONGE: f64 = 20.0;
/// Débord admis d'un essai avant réglage fin (m).
const JEU: f64 = 0.8;

/// Poids de ce que coûte une implantation, en mètres cubes de terre : ordres de grandeur, pour
/// classer des positions entre elles seulement.
mod poids {
    /// Mur sous la route, par mètre carré.
    pub const MUR: f64 = 11.0;
    /// Poteau et son appui, par mètre de haut.
    pub const POTEAU: f64 = 9.0;
    /// Rampe, par mètre, et par point de pente au-delà de 14 %.
    pub const RAMPE: f64 = 110.0;
    pub const RAIDEUR: f64 = 100.0;
    /// Route à élargir, par mètre carré.
    pub const ROUTE: f64 = 4.0;
    /// Écart entre le plateau haut et la route au-delà de 10 cm, par mètre.
    pub const ECART: f64 = 4000.0;
    /// Façade, par mètre de haut : elle se voit, et porte plus loin du sol.
    pub const HAUTEUR: f64 = 100.0;
    /// Hauteur au-delà de celle du plan d'urbanisme, par mètre.
    pub const EXCES: f64 = 2000.0;
    /// Recul manquant, par mètre : à corriger avant tout le reste.
    pub const RECUL: f64 = 1e5;
    /// Sans programme imposé, ce que vaut une place de plus.
    pub const PLACE: f64 = 300.0;
}

#[derive(Clone, Copy)]
struct Essai {
    /// Milieu de la file, en abscisse sur l'axe de la route, et angle avec elle (degrés).
    milieu: f64,
    angle: f64,
    /// Rampe au bout amont de l'axe plutôt qu'au bout aval.
    retourne: bool,
    cadre: Cadre,
    /// Altitude de la voie basse au pignon de la rampe.
    pied: f64,
    recul: f64,
    /// Coût, sans puis avec la rampe la moins chère que permette la route.
    cout: f64,
    mini: f64,
}

/// Coût d'une rampe de longueur `l` et de pente `p`.
fn cout_rampe(l: f64, p: f64) -> f64 {
    poids::RAMPE * l + poids::RAIDEUR * (100.0 * p - 14.0).max(0.0)
}

struct Recherche<'a> {
    lieu: &'a Lieu,
    gabarit: &'a Gabarit,
    p: &'a Params,
    o: &'a Pente,
    etage: f64,
    cumul: Vec<f64>,
    contour: Vec<V2>,
}

impl Recherche<'_> {
    /// Pose une file de `trames` portiques contre la route élargie ; `None` si elle sort du terrain.
    fn poser(&self, trames: usize, milieu: f64, angle: f64, retourne: bool) -> Option<Essai> {
        let (l, axe) = (self.lieu, &self.lieu.route.axe);
        l.essais.set(l.essais.get() + 1);
        let travee = self.o.travee();
        let long = (trames * travee) as f64 * self.p.stall_w + self.gabarit.bouts();
        let a = |s: f64| point_a(axe, &self.cumul, s);
        let c = a(milieu);
        let corde = (a(milieu + long / 2.0) - a(milieu - long / 2.0)).norm();
        let (sin, cos) = angle.to_radians().sin_cos();
        let mut u = corde.rot(cos, sin);
        let v = u.left() * l.route.cote;
        // Éloignement de l'axe : la file reste à `ecart` de chacun de ses points, un par mètre, sur la portion
        // qu'elle longe. Plus loin, la route peut revenir de l'autre côté de la parcelle.
        let portion = |m: f64| (m.max(0.0) as usize).min(l.route.releve.len());
        let mut w = f64::NEG_INFINITY;
        for &(q, _) in &l.route.releve[portion(milieu - long / 2.0 - LONGE)..portion(milieu + long / 2.0 + LONGE + 1.0)] {
            let (x, y) = ((q - c).dot(u), (q - c).dot(v));
            let e = (x.abs() - long / 2.0).max(0.0);
            if e < l.ecart {
                w = w.max(y + (l.ecart * l.ecart - e * e).sqrt());
            }
        }
        if !w.is_finite() {
            return None;
        }
        if retourne {
            u = -u;
        }
        let cadre = Cadre { a: c - u * (long / 2.0) + v * w, u, v, trames, travee, m: self.p.stall_w, l: long };
        let rec = recul(l, &cadre, self.gabarit.largeur, self.o.recul - JEU);
        let manque = (self.o.recul - rec).max(0.0);
        if manque > JEU {
            return None;
        }
        // Ailleurs, elle ne passe pas sous le parc.
        let couvre = |q: V2| {
            let (s, d) = cadre.local(q);
            let hors = |x: f64, max: f64| (-x).max(x - max).max(0.0);
            hors(s, long).hypot(hors(d, self.gabarit.largeur)) < l.ecart - 0.05
        };
        if l.route.releve.iter().any(|&(q, _)| couvre(q)) {
            return None;
        }
        let parc = Parc::ebauche(l, self.gabarit, cadre, self.etage);
        let portiques: Vec<f64> = (0..=trames).map(|i| cadre.portique(i)).collect();
        let moyenne = |f: &dyn Fn(f64) -> f64| portiques.iter().map(|&s| f(s)).sum::<f64>() / portiques.len() as f64;
        let mur = long * moyenne(&|s| parc.mur(s)[1] - parc.mur(s)[0]);
        let route = long * moyenne(&|s| (plus_pres(cadre.pos(s, 0.0), axe).0 - l.route.largeur / 2.0).max(0.0));
        let poteaux: f64 = parc.poteaux.iter().map(|q| q.z1 - q.z0).sum();
        let hauteur = parc.hauteur(2.0);
        let exces = if self.o.hauteur > 0.0 { (hauteur - self.o.hauteur).max(0.0) } else { 0.0 };
        let cout = parc.fouille(2.0)
            + poids::MUR * mur
            + poids::POTEAU * poteaux
            + poids::ROUTE * route
            + poids::ECART * (parc.altitude.ecart - 0.10).max(0.0)
            + poids::HAUTEUR * hauteur
            + poids::EXCES * exces
            + poids::RECUL * manque;
        let (pied, rampe) = self.gabarit.voie_basse().map_or((0.0, 0.0), |d| {
            let z = parc.z(1, 0.0, d);
            (z, self.rampe_min(cadre.pos(0.0, d), z))
        });
        let mini = cout + rampe;
        mini.is_finite().then_some(Essai { milieu, angle, retourne, cadre, pied, recul: rec, cout, mini })
    }

    /// Ce que coûte au moins une rampe qui arrive en `q` à l'altitude `z` : la descente la plus courte
    /// depuis le bord de la route, jamais plus courte que la distance à vol d'oiseau.
    fn rampe_min(&self, q: V2, z: f64) -> f64 {
        self.lieu.route.bord.iter().filter(|b| b.1 > z).fold(f64::INFINITY, |min, &(b, zb)| {
            let d = (b - q).len();
            if poids::RAMPE * d >= min {
                return min;
            }
            [0.14, 0.16, 0.18].iter().map(|&p: &f64| p.min(self.lieu.rampe_max)).map(|p| cout_rampe(Profil::longueur(zb - z, p).max(d), p)).fold(min, f64::min)
        })
    }

    /// Le même essai avec sa rampe ; `None` si elle ne passe pas.
    fn avec_rampe(&self, e: Essai) -> Option<Essai> {
        let Some(voie) = self.gabarit.voie_basse() else { return Some(e) };
        let r = rampe(self.lieu, &e.cadre, voie, e.pied)?.profil;
        Some(Essai { cout: e.cout + cout_rampe(r.l, r.p), ..e })
    }

    /// La file au plus près de la position donnée par le concepteur : ce qui tient, rampe comprise, et
    /// dont les bouts s'écartent le moins de ceux qu'il a posés.
    fn placer_pres(&self, f: FileIn) -> Option<Cadre> {
        let axe = &self.lieu.route.axe;
        let [a, b] = f.p.map(|q| v2(q[0], q[1]));
        let abscisse = |q: V2| {
            let (_, r, i) = plus_pres(q, axe);
            self.cumul[i] + (r - axe[i]).len()
        };
        let (a, b) = if abscisse(b) < abscisse(a) { (b, a) } else { (a, b) };
        let fixe = f.fixe.map(|k| if (a - v2(f.p[0][0], f.p[0][1])).len() < 1e-9 { k } else { 1 - k });
        let voulu = (b - a).len();
        let pas = self.o.travee() as f64 * self.p.stall_w;
        let k0 = (((voulu.min(FILE_MAX) - self.gabarit.bouts()) / pas).round() as usize).max(1);
        // L'abscisse d'où cette file a été posée : son milieu en est à la perpendiculaire de la file. Une position rendue
        // par le moteur est ainsi son propre premier essai.
        let (u, centre) = ((b - a).norm(), (a + b) * 0.5);
        let milieu = (0..30).fold(abscisse(centre), |m, _| m + (centre - point_a(axe, &self.cumul, m)).dot(u));
        // Écart de chaque bout, le long de la file seulement : elle touche toujours la route.
        let mut essais: Vec<(f64, usize, f64, f64)> = Vec::new();
        for k in k0.saturating_sub(RACCOURCIR).max(1)..=k0 {
            let l = k as f64 * pas + self.gabarit.bouts();
            let corde = |m: f64| (point_a(axe, &self.cumul, m + l / 2.0) - point_a(axe, &self.cumul, m - l / 2.0)).norm();
            for dm in -4 * GLISSER..=4 * GLISSER {
                let m = milieu + 0.25 * dm as f64;
                let (c, t) = (point_a(axe, &self.cumul, m), corde(m));
                let tourne = (t.x * u.y - t.y * u.x).atan2(t.dot(u)).to_degrees();
                for da in -TOURNER..=TOURNER {
                    let angle = tourne + da as f64;
                    if angle.abs() > TOURNER as f64 {
                        continue;
                    }
                    let (sin, cos) = angle.to_radians().sin_cos();
                    let v = t.rot(cos, sin);
                    let ecart = |bout: V2, s: f64| ((c + v * s - bout).dot(v)).abs();
                    let (ea, eb) = (ecart(a, -l / 2.0), ecart(b, l / 2.0));
                    // Un degré vaut son effet au bout de la file.
                    let e = match fixe {
                        Some(0) => 3.0 * ea + eb,
                        Some(_) => ea + 3.0 * eb,
                        None => ea + eb + 2.0 * (voulu - l).abs(),
                    } + (da as f64).to_radians().abs() * l;
                    essais.push((e, k, m, angle));
                }
            }
        }
        essais.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut rampes = 0;
        for (_, k, m, angle) in essais {
            let poses = [false, true].into_iter().filter(|&r| !r || self.gabarit.bas.is_some());
            let tient: Vec<Essai> = poses.filter_map(|r| self.poser(k, m, angle, r)).filter(|e| e.recul > self.o.recul - 0.005).collect();
            if tient.is_empty() {
                continue;
            }
            rampes += 1;
            if let Some(e) = tient.into_iter().filter_map(|e| self.avec_rampe(e)).min_by(|x, y| x.cout.total_cmp(&y.cout)) {
                return Some(e.cadre);
            }
            if rampes > 60 {
                break;
            }
        }
        None
    }

    fn placer(&self) -> Option<Cadre> {
        if let Some(f) = self.o.file {
            return self.placer_pres(f);
        }
        let travee = self.o.travee();
        let places = |k: usize| self.gabarit.repartir(k * travee, self.p).map_or(0, |r| r.places);
        // Devant la route : l'étendue de la parcelle projetée sur l'axe.
        let projete = |q: V2| {
            let (_, r, i) = plus_pres(q, &self.lieu.route.axe);
            self.cumul[i] + (r - self.lieu.route.axe[i]).len()
        };
        let (s0, s1) = self.contour.iter().map(|&q| projete(q)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), s| (a.min(s), b.max(s)));
        let max = (((s1 - s0 + 10.0).min(FILE_MAX) - self.gabarit.bouts()) / (travee as f64 * self.p.stall_w)).floor() as usize;
        let k0 = (1..max).find(|&k| self.o.places > 0 && places(k) >= self.o.places).unwrap_or(max);
        let pas = ((s1 - s0) / 100.0).max(1.0);
        let stations = ((s1 - s0) / pas).ceil() as usize;
        // Un programme : la première file qui tient. Sinon, la plus longue tant qu'une place de plus
        // ne coûte pas trop : deux files de suite moins bonnes, et la recherche s'arrête.
        let mut choix: Option<(f64, Cadre)> = None;
        let mut moins_bonnes = 0;
        for trames in (1..=k0).rev().filter(|&k| places(k) > 0) {
            let Some(e) = self.meilleure_file(trames, s0, stations, pas) else { continue };
            if self.o.places > 0 {
                return Some(e.cadre);
            }
            let valeur = poids::PLACE * places(trames) as f64 - e.cout;
            if choix.is_none_or(|c| valeur > c.0) {
                (choix, moins_bonnes) = (Some((valeur, e.cadre)), 0);
            } else {
                moins_bonnes += 1;
                if moins_bonnes == 2 {
                    break;
                }
            }
        }
        choix.map(|c| c.1)
    }

    /// La moins coûteuse des implantations d'une file de `trames` portiques, rampe comprise.
    fn meilleure_file(&self, trames: usize, s0: f64, stations: usize, pas: f64) -> Option<Essai> {
        let mut essais: Vec<Essai> = (0..=stations)
            .flat_map(|i| ANGLES.map(move |a| (i, a)))
            .filter(|(i, a)| !self.p.quick || (*i as i32 + a) % 2 == 0)
            .map(|(i, a)| (s0 + i as f64 * pas, a as f64))
            .filter_map(|(s, a)| self.poser(trames, s, a, false))
            .collect();
        if essais.is_empty() {
            return None;
        }
        if self.gabarit.bas.is_some() {
            // La même file, rampe à l'autre bout.
            let autres: Vec<Essai> = essais.iter().filter_map(|e| self.poser(trames, e.milieu, e.angle, true)).collect();
            essais.extend(autres);
        }
        essais.sort_by(|a, b| a.mini.total_cmp(&b.mini));
        // Un essai qui déborde un peu peut se régler ou non : quatre départs éloignés au plus.
        for _ in 0..4 {
            let depart = self.moins_couteux(&essais)?;
            let e = self.regler(trames, depart);
            if e.recul > self.o.recul - 0.005 {
                return Some(e);
            }
            essais.retain(|e| e.retourne != depart.retourne || (e.milieu - depart.milieu).abs() > 3.0 || (e.angle - depart.angle).abs() > 3.0);
        }
        None
    }

    /// Le moins coûteux des essais, rampe comprise. Triés par coût minimal : on s'arrête au premier qui
    /// ne peut plus faire mieux.
    fn moins_couteux(&self, essais: &[Essai]) -> Option<Essai> {
        let mut mieux: Option<Essai> = None;
        for &e in essais {
            if mieux.is_some_and(|m| e.mini >= m.cout) {
                break;
            }
            mieux = self.avec_rampe(e).filter(|r| mieux.is_none_or(|m| r.cout < m.cout)).or(mieux);
        }
        mieux
    }

    /// Glisse et tourne la file par pas de plus en plus fins, tant que le coût baisse.
    fn regler(&self, trames: usize, mut e: Essai) -> Essai {
        for pas in [1.0, 0.5, 0.25, 0.12, 0.06, 0.03, 0.015] {
            loop {
                let avant = e.cout;
                for (dm, da) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
                    let x = self.poser(trames, e.milieu + dm * pas, e.angle + da * pas, e.retourne);
                    e = x.filter(|x| x.mini < e.cout).and_then(|x| self.avec_rampe(x)).filter(|x| x.cout < e.cout).unwrap_or(e);
                }
                if e.cout >= avant {
                    break;
                }
            }
        }
        e
    }
}

/// Meilleure implantation d'un parti. Si le plan d'urbanisme limite la hauteur, le niveau bas descend
/// de ce qu'il faut, tant que la rampe suit.
pub fn meilleur<'a>(l: &'a Lieu, g: &'a Gabarit, p: &Params, o: &Pente) -> Option<Parc<'a>> {
    let cumul = abscisses(&l.route.axe);
    let r = &l.parcelle.rings[0];
    let contour = [&r[..], &r[..1]].concat();
    let etude = |etage: f64| {
        let cadre = Recherche { lieu: l, gabarit: g, p, o, etage, cumul: cumul.clone(), contour: contour.clone() }.placer()?;
        Parc::new(l, g, cadre, etage, p, o)
    };
    let parc = etude(g.etage)?;
    let trop = |x: &Parc| x.hauteur(0.5) - o.hauteur;
    // Sans effet si le plateau haut va aussi loin que le bas : c'est lui qui fait la façade.
    let en_retrait = parc.plateaux.len() > 1 && parc.plateaux[0].largeur < parc.plateaux[1].largeur - 0.1;
    if o.hauteur > 0.0 && en_retrait && trop(&parc) > 0.0 {
        let mut etage = g.etage;
        let mut exces = trop(&parc);
        for _ in 0..4 {
            etage = ((etage + exces) / 0.05 - 1e-6).ceil() * 0.05;
            if etage > ETAGE_MAX {
                break;
            }
            // Le programme tenu à la hauteur d'étage la plus basse doit le rester.
            let tenu = parc.places().count().min(o.places);
            let Some(x) = etude(etage).filter(|x| x.places().count() >= tenu) else { break };
            exces = trop(&x);
            if exces <= 0.0 {
                return Some(x);
            }
        }
    }
    Some(parc)
}
