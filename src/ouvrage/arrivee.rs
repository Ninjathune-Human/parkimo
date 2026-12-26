//! Parc sur une pente où l'on arrive par un étage : la voie est plus haute que le terrain, une passerelle la
//! relie au niveau qui lui fait face. En amont, le terrain est creusé au nu des façades ; en aval, le rez est
//! porté par les poteaux, prolongés jusqu'au sol naturel, qui reste en place autour du parc.
//!
//! Hypothèses Parkimo, à confirmer par les bureaux d'études : passerelle d'une seule volée, à 5 % au plus pour
//! servir aussi aux piétons ; murs sans talus.

use super::enterre::{chemin, passages, Passage, Trajet};
use super::plateau::{self, Emprise, Gabarit, Implantation, Plan};
use super::{fr2, normes::nf, p2, r3, repere_usuel, Ouvrage};
use crate::acces::{denivele, Profil};
use crate::geom::{signed_area, v2, V2};
use crate::model::{Site, P2};
use crate::pente::lieu::Terrain;
use crate::plateforme::{voie, Calage};
use crate::region;
use serde::Serialize;

/// Largeur de la passerelle entre garde-corps : deux voies (NF P 91-100, § 3.3).
const LARGEUR: f64 = nf::VOIE_DROITE_DOUBLE_SENS.v;
/// Pente de la passerelle : au-delà de 5 %, elle ne sert plus aux personnes en fauteuil.
const PENTE: f64 = 0.05;
/// Pas des rectangles libres (m), positions essayées sur la largeur d'une parcelle, implantations étudiées à fond,
/// passages essayés pour chacune.
const PAS: f64 = 0.5;
const CRANS: f64 = 25.0;
const ETUDIEES: usize = 40;
const PASSAGES: usize = 8;

/// Une voie longe la limite tant que le sol y monte de moins d'un mètre entre 1 et 4 m au-dehors, et qu'on la
/// suit à 25 % au plus, à 30 cm près : le cadastre est souvent décalé de quelques mètres.
const VOIE_DEVERS: f64 = 1.0;
const VOIE_PENTE: (f64, f64) = (0.25, 0.30);

/// Poids de ce que coûte une implantation, en mètres cubes de terre : ceux du parc en pente, sauf la hauteur,
/// qui compte ici pour toute une façade de plusieurs niveaux, et deux fois ce qui dépasse de la voie.
mod poids {
    pub const PLACE: f64 = 300.0;
    pub const MUR: f64 = 11.0;
    /// Vide sous le rez, par mètre cube : plancher porté au lieu d'un dallage, poteaux longs à contreventer.
    pub const VIDE: f64 = 0.4;
    pub const PASSERELLE: f64 = 110.0;
    pub const HAUTEUR: f64 = 500.0;
}

/// Arrivée retenue. Altitudes en m NGF.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct ArriveeOut {
    /// Niveau desservi, compté depuis le rez.
    pub niveau: u32,
    pub largeur: f64,
    /// Axe de la passerelle, de la voie à la façade, et contour en plan.
    pub axe: Vec<[f64; 3]>,
    pub contour: Vec<P2>,
    /// Passage dans le parc, de la façade à l'allée.
    pub seuil: [P2; 4],
    pub longueur: f64,
    pub pente: f64,
    pub voie: f64,
    /// Point de la limite par où l'on entre, et son éloignement de l'entrée du projet, le long de la voie (m).
    pub entree: P2,
    pub glisse: f64,
    /// Sol fini du rez, celui du demi-plateau bas en demi-niveaux ; plancher par lequel on entre.
    pub cote: f64,
    pub plancher: f64,
    /// Terre à creuser sous la dalle et sur le passage de la passerelle (m³).
    pub deblai: f64,
    /// Terre retenue en amont, et vide sous le rez en aval, au plus haut (m).
    pub amont: f64,
    pub aval: f64,
    /// Terrain naturel au pied des façades, tous les mètres au plus, dans l'ordre de la dalle, et plancher du rez
    /// au même endroit.
    pub pied: Vec<[f64; 4]>,
    /// Entrée dans le repère du plateau : façade et étendue le long d'elle ; places que le passage supprime.
    #[serde(skip)]
    pub baie: (usize, (f64, f64)),
    #[serde(skip)]
    pub retirees: Vec<String>,
    /// Hauteur de terre au-dessus du rez contre chaque façade, relevée à pas réguliers.
    #[serde(skip)]
    pub terre: [Vec<f64>; 4],
}

/// Point de la limite, direction vers l'intérieur, altitude de la voie, distance à l'entrée du projet.
#[derive(Clone, Copy, Debug)]
struct Entree {
    p: V2,
    n: V2,
    voie: f64,
    glisse: f64,
}

/// Ce que la recherche sait du terrain et de la voie.
pub struct Lieu {
    terrain: Terrain,
    entrees: Vec<Entree>,
    parcelle: Vec<V2>,
    obstacles: Vec<Vec<V2>>,
    calage: Calage,
    cote: f64,
    etage: f64,
    niveaux: u32,
    /// Niveaux par lesquels on peut entrer.
    admis: std::ops::RangeInclusive<u32>,
}

/// Position du rez, terre à creuser, et ce qu'elle coûte.
#[derive(Clone, Copy)]
struct Pose {
    niveau: u32,
    cote: f64,
    deblai: f64,
    cout: f64,
}

/// Hauteur du plancher au-dessus de celui du demi-plateau bas, `v` en travers des allées ; `dz` : un demi-étage, ou
/// 0 sans demi-niveaux. Le milieu compte pour le bas.
fn releve(e: &Emprise, v: f64, dz: f64) -> f64 {
    if v > e.largeur / 2.0 + 1e-6 { dz } else { 0.0 }
}

fn coins(e: &Emprise) -> [V2; 4] {
    [v2(0.0, 0.0), v2(e.longueur, 0.0), v2(e.longueur, e.largeur), v2(0.0, e.largeur)].map(|p| e.monde(p))
}

impl Lieu {
    /// `None` sans relief, sans entrée ou avec un seul niveau.
    pub fn new(site: &Site, o: &Ouvrage, z: &region::Zones) -> Option<Lieu> {
        let relief = site.relief.as_ref().filter(|_| o.niveaux > 1)?;
        let (p, n) = super::entree(site, z)?;
        let haut = o.niveaux - 1;
        Some(Lieu {
            terrain: Terrain::new(relief)?,
            entrees: vec![Entree { p, n, voie: voie(relief, p, -n)?, glisse: 0.0 }],
            parcelle: z.parcel.clone(),
            obstacles: super::obstacles(site),
            calage: site.plateforme.calage,
            cote: site.plateforme.cote,
            etage: o.hauteur_etage,
            niveaux: o.niveaux,
            admis: o.entree.map_or(1..=haut, |k| k.clamp(1, haut)..=k.clamp(1, haut)),
        })
    }

    /// Altitude de la voie devant l'entrée du projet.
    pub fn voie(&self) -> f64 {
        self.entrees[0].voie
    }

    /// Les autres points de la limite que longe la même voie, tous les mètres de part et d'autre de l'entrée.
    pub fn le_long(self) -> Lieu {
        let n = self.parcelle.len();
        let cote = |i: usize| (self.parcelle[i], self.parcelle[(i + 1) % n] - self.parcelle[i]);
        let ici = self.entrees[0];
        let sens = |i: usize| { let g = cote(i).1.norm().left(); if g.dot(ici.n) >= 0.0 { 1.0 } else { -1.0 } };
        let Some(k) = (0..n).min_by(|&a, &b| {
            let d = |i: usize| { let (a, u) = cote(i); (a + u * ((ici.p - a).dot(u) / u.dot(u).max(1e-9)).clamp(0.0, 1.0) - ici.p).len() };
            d(a).total_cmp(&d(b))
        }) else { return self };
        let dedans = sens(k);
        let long: Vec<f64> = (0..n).map(|i| cote(i).1.len()).collect();
        let tour: f64 = long.iter().sum();
        let depart = long[..k].iter().sum::<f64>() + (ici.p - self.parcelle[k]).len();
        let mut entrees = vec![ici];
        for pas in [1.0, -1.0] {
            let mut suivie = vec![ici.voie];
            for m in 1..=(tour / 2.0) as usize {
                let mut s = (depart + pas * m as f64).rem_euclid(tour);
                let i = long.iter().position(|l| { let ici = s < *l; if !ici { s -= l; } ici }).unwrap_or(0);
                let (a, d) = cote(i);
                let (p, n) = (a + d.norm() * s, d.norm().left() * dedans);
                let l: Vec<f64> = (1..=4).map(|k| self.terrain.z(p - n * k as f64)).collect();
                let (bas, haut) = l.iter().fold((f64::MAX, f64::MIN), |(a, b), z| (a.min(*z), b.max(*z)));
                let voie = l.iter().sum::<f64>() / 4.0;
                let recul = suivie.len().min(4);
                if haut - bas > VOIE_DEVERS || (voie - suivie[suivie.len() - recul]).abs() > VOIE_PENTE.0 * recul as f64 + VOIE_PENTE.1 {
                    break;
                }
                suivie.push(voie);
                entrees.push(Entree { p, n, voie, glisse: m as f64 });
            }
        }
        Lieu { entrees, ..self }
    }

    /// Repère du plateau. `amont` : son côté des v les plus grands va à l'amont ; `inverse` l'envoie à l'aval.
    pub fn orienter(&self, e: Emprise, amont: bool, inverse: bool) -> Emprise {
        if !amont {
            return repere_usuel(e, inverse);
        }
        let z = |k: f64| self.terrain.z(e.monde(v2(e.longueur / 2.0, k * e.largeur)));
        if (z(0.75) >= z(0.25)) != inverse { e } else { Emprise { o: e.monde(v2(e.longueur, e.largeur)), u: -e.u, v: -e.v, ..e } }
    }

    /// Terrain sous la dalle, ramené au demi-plateau bas, au centre de mailles de `pas` mètres au plus, et l'aire
    /// d'une maille.
    fn sous(&self, e: &Emprise, dz: f64, pas: f64) -> (Vec<f64>, f64) {
        let (nx, ny) = ((e.longueur / pas).ceil(), (e.largeur / pas).ceil());
        let (a, b) = (e.longueur / nx, e.largeur / ny);
        let z = (0..ny as usize).flat_map(|j| (0..nx as usize).map(move |i| v2((i as f64 + 0.5) * a, (j as f64 + 0.5) * b))).map(|p| self.terrain.z(e.monde(p)) - releve(e, p.y, dz)).collect();
        (z, a * b)
    }

    /// Terrain au pied des façades, ramené au demi-plateau bas.
    fn pied(&self, e: &Emprise, dz: f64, pas: f64) -> Vec<[f64; 3]> {
        let c = coins(e);
        (0..4)
            .flat_map(|i| {
                let (a, d) = (c[i], c[(i + 1) % 4] - c[i]);
                let n = (d.len() / pas).ceil().max(1.0) as usize;
                (0..n).map(move |k| a + d * (k as f64 / n as f64))
            })
            .map(|p| [p.x, p.y, self.terrain.z(p) - releve(e, (p - e.o).dot(e.v), dz)])
            .collect()
    }

    /// Niveau d'entrée et cote du rez les moins coûteux : terre, murs, poteaux et hauteur du parc. La
    /// passerelle, longue de `l` mètres, rattrape ce que sa pente permet. `dz` : hauteur du demi-plateau haut, puis
    /// de celui par lequel on entre.
    fn poser(&self, (z, aire): &(Vec<f64>, f64), pied: &[[f64; 3]], tour: f64, voie: f64, l: f64, dz: [f64; 2]) -> Pose {
        let bas = pied.iter().map(|q| q[2]).fold(f64::MAX, f64::min);
        let essai = |niveau: u32, cote: f64| {
            let cote = (cote * 100.0).round() / 100.0;
            let deblai = aire * z.iter().map(|z| (z - cote).max(0.0)).sum::<f64>();
            let mur = tour * pied.iter().map(|q| (q[2] - cote).max(0.0)).sum::<f64>() / pied.len() as f64;
            let vide = aire * z.iter().map(|z| (cote - z).max(0.0)).sum::<f64>();
            let toit = cote + (self.niveaux - 1) as f64 * self.etage + dz[0];
            let hauteur = toit - bas.min(cote) + (toit - voie).max(0.0);
            Pose { niveau, cote, deblai, cout: deblai + poids::MUR * mur + poids::VIDE * vide + poids::HAUTEUR * hauteur }
        };
        let plein = |k: u32| voie - k as f64 * self.etage - dz[1];
        if self.calage == Calage::Imposee {
            let k = self.admis.clone().min_by(|&a, &b| (plein(a) - self.cote).abs().total_cmp(&(plein(b) - self.cote).abs())).unwrap();
            return essai(k, self.cote);
        }
        let [monte, descend] = [false, true].map(|d| if self.calage == Calage::Entree { 0.0 } else { (denivele(l, PENTE, d) - 0.01).max(0.0) });
        self.admis
            .clone()
            .flat_map(|k| [0.0, -descend, -descend / 2.0, monte / 2.0, monte].map(|d| essai(k, plein(k) + d)))
            .min_by(|a, b| a.cout.total_cmp(&b.cout))
            .unwrap()
    }

    /// Meilleure emprise et ses rampes : ce que valent les places, moins ce que coûtent la pose et la passerelle.
    /// En automatique, les rampes qui gardent le plus de places ne sont pas toujours celles qui se posent le mieux :
    /// les demi-niveaux et la rampe latérale, faits pour la pente, se comparent aux autres une fois posés.
    pub fn chercher(&self, g: &Gabarit, o: &Ouvrage, rings: &[Vec<V2>], angles: &[f64], impose: bool) -> Option<(Emprise, Implantation)> {
        let formes: Vec<Gabarit> = match g.implantation {
            Implantation::Auto => vec![Implantation::Auto, Implantation::DemiNiveaux, Implantation::Laterale],
            i => vec![i],
        }
        .into_iter()
        .map(|implantation| Gabarit { implantation, ..*g })
        .collect();
        let mut essais: Vec<(f64, Emprise, usize)> = Vec::new();
        let mut memo = vec![std::collections::HashMap::new(); formes.len()];
        let mut vus = std::collections::HashSet::new();
        let aire: f64 = rings.iter().map(|r| signed_area(r)).sum();
        let cran = (aire.abs().sqrt() / CRANS).clamp(1.5, 4.0);
        // Un plateau que ses places ne suffisent pas à rapprocher du meilleur ne se place nulle part.
        let mut meilleur = f64::NEG_INFINITY;
        let valeur = |places: usize, p: &Pose, l: f64| poids::PLACE * places as f64 - p.cout - poids::PASSERELLE * l;
        let tour = |e: &Emprise| 2.0 * (e.largeur + e.longueur);
        for &deg in angles {
            plateau::rectangles(rings, deg, PAS, |centre, wx, hy| {
                for (larg, l, en_x) in [(hy, wx, true), (wx, hy, false)].into_iter().take(if impose { 1 } else { 2 }) {
                    // Le plus grand plateau du rectangle, puis plus étroit d'un module ou plus court d'une ou deux travées.
                    let tailles = [(0.0, 0.0), (0.0, 1.0), (0.0, 2.0), (1.0, 0.0), (1.0, 1.0)];
                    for (f, (dl, dt)) in (0..formes.len()).flat_map(|f| tailles.map(|t| (f, t))) {
                        let Some((ok, n, t, lg, i)) = plateau::evalue(&formes[f], larg - dl * g.module(), l - dt * g.travee as f64 * g.w, &mut memo[f]) else { continue };
                        let demi = i == Some(Implantation::DemiNiveaux);
                        let gain = poids::PLACE * (n * self.niveaux as usize) as f64;
                        if !ok || gain < 0.8 * meilleur {
                            continue;
                        }
                        let taille = [t.largeur, lg.longueur].map(|x| (x * 10.0).round() as i64);
                        let crans = |jeu: f64| { let k = (jeu / cran).ceil().clamp(0.0, 8.0) as i32; (0..=k).map(move |i| if k == 0 { 0.0 } else { jeu * (i as f64 / k as f64 - 0.5) }) };
                        for (a, b) in crans(l - lg.longueur).flat_map(|a| crans(larg - t.largeur).map(move |b| (a, b))) {
                            let c = centre + if en_x { v2(a, b) } else { v2(b, a) };
                            // Des rectangles voisins proposent la même place : elle ne se mesure qu'une fois.
                            if !vus.insert((i, (deg * 10.0).round() as i64, en_x, taille, (c.x / cran).round() as i64, (c.y / cran).round() as i64)) {
                                continue;
                            }
                            // On suppose l'arrivée par le demi-plateau haut, tourné vers la voie.
                            let e = self.orienter(plateau::emprise_tournee(c, deg, en_x, t.largeur, lg.longueur), Plan::a_l_amont(i), o.inverse);
                            let dz = if demi { self.etage / 2.0 } else { 0.0 };
                            let (d, x) = self.entrees.iter().map(|x| (e.distance(x.p), x)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
                            let v = valeur(n * self.niveaux as usize, &self.poser(&self.sous(&e, dz, 7.0), &self.pied(&e, dz, 12.0), tour(&e), x.voie, d, [dz; 2]), d);
                            meilleur = meilleur.max(v);
                            essais.push((v, e, f));
                        }
                    }
                }
            });
        }
        essais.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Des positions presque identiques ne s'étudient qu'une fois.
        let mut choix: Vec<(f64, Emprise, usize)> = Vec::new();
        for (v, e, f) in essais {
            if choix.len() == ETUDIEES {
                break;
            }
            let m = |e: &Emprise| e.monde(v2(e.longueur / 2.0, e.largeur / 2.0));
            if !choix.iter().any(|(_, c, k)| *k == f && (m(c) - m(&e)).len() < 1.0 && c.u.cross(e.u).abs() < 0.03 && (c.longueur - e.longueur).abs() < 0.1) {
                choix.push((v, e, f));
            }
        }
        let mut mieux: Option<(f64, Emprise, usize)> = None;
        for (borne, e, f) in choix {
            if mieux.is_some_and(|m| borne < m.0) {
                break;
            }
            let Some(plan) = plateau::construire(&formes[f], e.largeur, e.longueur) else { continue };
            let Some((a, p)) = self.etudier(&e, &plan, g) else { continue };
            let v = valeur(plan.places.len() * self.niveaux as usize - a.retirees.len(), &p, a.longueur);
            if mieux.is_none_or(|m| v > m.0) {
                mieux = Some((v, e, f));
            }
        }
        mieux.map(|m| (m.1, formes[m.2].implantation))
    }

    /// Passerelle entre la voie et une façade, au bout d'une allée ou à travers une rangée de places : la
    /// plus courte, une place perdue comptant pour la longueur qu'elle vaut. `None` si aucune ne passe.
    pub fn arrivee(&self, e: &Emprise, plan: &Plan, g: &Gabarit) -> Option<ArriveeOut> {
        self.etudier(e, plan, g).map(|x| x.0)
    }

    fn etudier(&self, e: &Emprise, plan: &Plan, g: &Gabarit) -> Option<(ArriveeOut, Pose)> {
        let mut obstacles = self.obstacles.clone();
        obstacles.push(coins(e).to_vec());
        let dir = |d: V2| e.u * d.x + e.v * d.y;
        let place = poids::PLACE / poids::PASSERELLE;
        // Façades tournées vers une entrée, les plus proches d'abord.
        let mut l: Vec<(f64, &Entree, Passage)> = Vec::new();
        for x in passages(plan, g, LARGEUR, 0.0) {
            let (q, dehors) = (e.monde(x.pied), dir(x.dehors));
            let proche = self.entrees.iter().filter_map(|en| {
                let d = en.p - q;
                // Trop près pour tourner : seulement si l'on entre droit devant soi.
                let passe = d.dot(dehors) > -1e-6 && en.n.dot(dehors) < -0.5 && (d.len() > 6.0 || d.cross(dehors).abs() < 1.0);
                passe.then(|| (d.len(), en))
            });
            if let Some((d, en)) = proche.min_by(|a, b| a.0.total_cmp(&b.0)) {
                l.push((d + place * x.retirees.len() as f64, en, x));
            }
        }
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut mieux: Option<(f64, Vec<V2>, &Entree, Passage)> = None;
        for (borne, en, x) in l.into_iter().take(PASSAGES) {
            if mieux.as_ref().is_some_and(|m| borne >= m.0) {
                break;
            }
            let (q, dehors) = (e.monde(x.pied), dir(x.dehors));
            // Tout près, elle part droit de la limite, à moins d'un mètre de l'entrée ; sinon elle tourne au besoin.
            let axe = if (en.p - q).len() <= 6.0 {
                vec![q, q + dehors * ((en.p - q).dot(en.n) / dehors.dot(en.n))]
            } else {
                let trajet = Trajet { amorce: Vec::new(), tete: (q, dehors), arrivee: (en.p, en.n), demi: LARGEUR / 2.0, rayon: nf::RAYON_EXTERIEUR_MIN.v };
                let Some(c) = chemin(&self.parcelle, &obstacles, &trajet, false) else { continue };
                c.axe
            };
            let v = axe.windows(2).map(|w| (w[1] - w[0]).len()).sum::<f64>() + place * x.retirees.len() as f64;
            if mieux.as_ref().is_none_or(|m| v < m.0) {
                mieux = Some((v, axe, en, x));
            }
        }
        let (_, mut axe, en, x) = mieux?;
        axe.reverse();
        axe.dedup_by(|a, b| (*a - *b).len() < 1e-6);
        let l = axe.windows(2).map(|w| (w[1] - w[0]).len()).sum::<f64>().max(0.01);
        let dz = if plan.demi_niveaux() { self.etage / 2.0 } else { 0.0 };
        let monte = releve(e, x.pied.y, dz);
        let pied = self.pied(e, dz, 1.0);
        let p = self.poser(&self.sous(e, dz, 1.0), &pied, 2.0 * (e.largeur + e.longueur), en.voie, l, [dz, monte]);
        let plancher = p.cote + p.niveau as f64 * self.etage + monte;
        let h = plancher - en.voie;
        let profil = Profil::new(l, h.abs(), h < 0.0);
        let mut s = 0.0;
        let axe: Vec<[f64; 3]> = (0..axe.len())
            .map(|i| {
                s += if i > 0 { (axe[i] - axe[i - 1]).len() } else { 0.0 };
                [axe[i].x, axe[i].y, en.voie + h.signum() * profil.a(s.min(l))]
            })
            .collect();
        // Là où le terrain dépasse le tablier, il faut creuser.
        let dessus = |q: &[f64; 3]| (self.terrain.z(v2(q[0], q[1])) - q[2]).max(0.0);
        let tranchee: f64 = axe.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) * LARGEUR * (dessus(&w[0]) + dessus(&w[1])) / 2.0).sum();
        let extreme = |s: f64| pied.iter().map(|q| s * (q[2] - p.cote)).fold(0.0, f64::max);
        let (cote, etendue) = facade(&x, plan);
        // Le pied fait le tour de la dalle : v = 0, u = longueur, v = largeur, u = 0.
        let mut terre: [Vec<f64>; 4] = Default::default();
        let mut reste = pied.iter().map(|q| (q[2] - p.cote).max(0.0));
        for (i, l) in [(0, e.longueur), (3, e.largeur), (1, e.longueur), (2, e.largeur)] {
            terre[i] = reste.by_ref().take(l.ceil().max(1.0) as usize).collect();
        }
        let sortie = ArriveeOut {
            niveau: p.niveau,
            largeur: LARGEUR,
            contour: ruban(&axe, LARGEUR / 2.0),
            seuil: {
                let (t, fond) = (x.dehors.left() * (LARGEUR / 2.0), x.dehors * -(g.facade + if x.retirees.is_empty() { 0.0 } else { g.d }));
                [x.pied - t, x.pied + t, x.pied + t + fond, x.pied - t + fond].map(|q| p2(e.monde(q)))
            },
            longueur: r3(l),
            pente: (axe.windows(2).map(|w| (w[1][2] - w[0][2]).abs() / (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).fold(0.0, f64::max) * 1e4).round() / 1e4,
            voie: r3(en.voie),
            entree: p2(en.p),
            glisse: en.glisse,
            cote: p.cote,
            plancher: r3(plancher),
            deblai: (p.deblai + tranchee).round(),
            amont: r3(extreme(1.0)),
            aval: r3(extreme(-1.0)),
            pied: pied
                .iter()
                .map(|q| {
                    let s = releve(e, (v2(q[0], q[1]) - e.o).dot(e.v), dz);
                    [q[0], q[1], q[2] + s, p.cote + s].map(r3)
                })
                .collect(),
            axe: axe.iter().map(|q| q.map(r3)).collect(),
            baie: (cote, etendue),
            retirees: x.retirees,
            terre,
        };
        Some((sortie, p))
    }
}

impl ArriveeOut {
    /// Le site, sa première entrée ramenée à celle de la passerelle.
    pub fn site(&self, site: &Site) -> Site {
        let (p, n) = (v2(self.entree[0], self.entree[1]), site.parcel.len());
        let sur = |i: usize| {
            let (a, b) = (v2(site.parcel[i][0], site.parcel[i][1]), v2(site.parcel[(i + 1) % n][0], site.parcel[(i + 1) % n][1]));
            let t = ((p - a).dot(b - a) / (b - a).dot(b - a).max(1e-9)).clamp(0.0, 1.0);
            ((a + (b - a) * t - p).len(), i, t)
        };
        let mut s = site.clone();
        if let Some((_, edge, t)) = (0..n).map(sur).min_by(|a, b| a.0.total_cmp(&b.0)) {
            if let Some(e) = s.entries.iter_mut().find(|e| e.edge < n) {
                (e.edge, e.t) = (edge, t.clamp(0.02, 0.98));
            }
        }
        s
    }

    /// Suites de points du pied des façades où la terre dépasse le rez.
    pub fn murs(&self) -> Vec<Vec<[f64; 4]>> {
        let n = self.pied.len();
        let retenu = |i: usize| self.pied[i % n][2] > self.pied[i % n][3] + 0.05;
        let Some(d) = (0..n).find(|&i| !retenu(i)) else { return vec![self.pied.iter().chain(self.pied.first()).copied().collect()] };
        let mut l: Vec<Vec<[f64; 4]>> = vec![Vec::new()];
        for i in d..=d + n {
            if retenu(i) {
                l.last_mut().unwrap().push(self.pied[i % n]);
            } else if l.last().is_some_and(|x| !x.is_empty()) {
                l.push(Vec::new());
            }
        }
        l.retain(|m| m.len() > 1);
        l
    }
}

/// Façade d'un passage (0 et 1 le long des allées, 2 et 3 en travers), et son étendue le long d'elle.
fn facade(x: &Passage, plan: &Plan) -> (usize, (f64, f64)) {
    let (en_u, h) = (x.dehors.y != 0.0, LARGEUR / 2.0);
    let t = if en_u { x.pied.x } else { x.pied.y };
    let i = if en_u { usize::from(x.pied.y > plan.largeur() / 2.0) } else { 2 + usize::from(x.pied.x > plan.longueur() / 2.0) };
    (i, (t - h, t + h))
}

/// Contour d'un ruban de demi-largeur `d` autour d'un axe.
fn ruban(axe: &[[f64; 3]], d: f64) -> Vec<P2> {
    let p: Vec<V2> = axe.iter().map(|q| v2(q[0], q[1])).collect();
    let n = |i: usize| (p[(i + 1).min(p.len() - 1)] - p[i.saturating_sub(1)]).norm().left();
    (0..p.len()).map(|i| p2(p[i] + n(i) * d)).chain((0..p.len()).rev().map(|i| p2(p[i] - n(i) * d))).collect()
}

/// Pourquoi le parc n'a pas d'accès par un étage.
pub fn refus(l: &Lieu) -> String {
    format!("Aucune passerelle ne relie la voie, à {} m, à un étage du parc", fr2(l.voie()))
}
