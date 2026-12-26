//! Plate-forme : le sol nivelé du projet, sur toute la parcelle. Horizontal sous un ouvrage ; en pente
//! douce, et sur un à trois niveaux (`terrasses`), pour un parc de surface. Ses cotes, la terre à
//! déplacer pour l'obtenir, celle à retenir, et l'écart avec la voie devant chaque entrée.

use crate::circulation::dist_to_poly;
use crate::geom::{signed_area, v2, Quad, V2};
use crate::model::{Layout, Site, P2};
use crate::normes::{accessibilite, nf};
use crate::relief::{gradient, Relief};
use crate::terrasses::{niveau, Coupe};
use crate::acces::{denivele, Acces, Profil, Trace};
use serde::{Deserialize, Serialize};

/// Ce qui fixe la cote, quand le relief est connu.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Calage {
    /// Autant de déblai que de remblai.
    #[default]
    Equilibree,
    /// Au niveau de la voie devant la première entrée.
    Entree,
    Imposee,
}

/// Direction de la pente ; elle descend toujours avec le terrain.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Sens {
    #[default]
    Terrain,
    /// Le long des rangées, ou en travers.
    Rangees,
    Travers,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Plateforme {
    pub calage: Calage,
    /// Altitude au repère (m NGF), si elle est imposée ; celle du niveau haut s'il y en a plusieurs.
    pub cote: f64,
    /// Altitudes imposées des niveaux suivants ; absentes : équilibrées, autant que la rampe le permet.
    pub cotes: [Option<f64>; 2],
    /// Pente d'un parc de surface (m/m) ; absente : celle du terrain, 2 % au plus pour que les places
    /// adaptées restent admises partout.
    pub pente: Option<f64>,
    pub sens: Sens,
    /// Niveaux d'un parc de surface, de 1 à 3.
    pub niveaux: u32,
    /// Pente la plus forte des rampes (m/m).
    pub rampe: f64,
    /// Rampe d'accès à la première entrée d'un parc de surface, si la voie est trop haute ou trop basse.
    pub acces: bool,
}

impl Default for Plateforme {
    fn default() -> Self {
        Plateforme { calage: Calage::default(), cote: 0.0, cotes: [None; 2], pente: None, sens: Sens::default(), niveaux: 1, rampe: nf::PENTE_RAMPE_MAX.v, acces: false }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PlateformeOut {
    /// Altitude au repère, puis la plus basse et la plus haute (m NGF).
    pub cote: f64,
    pub bas: f64,
    pub haut: f64,
    /// Pente (m/m), et ce dont on monte par mètre en x et en y.
    pub pente: f64,
    pub montee: P2,
    pub repere: P2,
    /// Terre en place, sans foisonnement ni la fouille d'un parc enterré (m³).
    pub deblai: f64,
    pub remblai: f64,
    /// Terre à retenir en limite de parcelle, au plus haut : au-dessus, puis au-dessous de la plate-forme (m).
    pub amont: f64,
    pub aval: f64,
    pub entrees: Vec<EntreeOut>,
    /// Niveaux d'un parc de surface, du plus haut au plus bas, et ce qui les sépare ; vides s'il n'y en a qu'un.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub niveaux: Vec<NiveauOut>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub liaisons: Vec<LiaisonOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acces: Option<AccesOut>,
}

/// Rampe d'accès : axe, altitudes et directions depuis la voie, demi-largeurs de la chaussée à gauche et à droite,
/// puis de ce qui suit la rampe, murs compris ; murs comme entre deux niveaux.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AccesOut {
    #[serde(flatten)]
    pub acces: Acces,
    pub axe: Vec<[f64; 3]>,
    pub dir: Vec<P2>,
    pub demi: Vec<[f64; 2]>,
    pub sol: Vec<[f64; 2]>,
    pub hauteur: f64,
    pub murs: Vec<Vec<[f64; 4]>>,
    pub pente: f64,
}

impl AccesOut {
    fn bord(&self, i: usize, y: f64) -> P2 {
        [self.axe[i][0] - self.dir[i][1] * y, self.axe[i][1] + self.dir[i][0] * y]
    }

    /// Chaussée, un quadrilatère par tronçon.
    pub fn troncons(&self) -> Vec<[P2; 4]> {
        (1..self.axe.len()).map(|i| [self.bord(i - 1, -self.demi[i - 1][1]), self.bord(i, -self.demi[i][1]), self.bord(i, self.demi[i][0]), self.bord(i - 1, self.demi[i - 1][0])]).collect()
    }

    /// Contour de la chaussée : bord gauche depuis la voie, puis bord droit au retour.
    pub fn contour(&self) -> Vec<P2> {
        let bord = |i: usize, y: f64| self.bord(i, y);
        (0..self.axe.len()).map(|i| bord(i, self.demi[i][0])).chain((0..self.axe.len()).rev().map(|i| bord(i, -self.demi[i][1]))).collect()
    }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct EntreeOut {
    /// Altitude de la voie (m NGF), et hauteur de la plate-forme au-dessus d'elle (m).
    pub voie: f64,
    pub ecart: f64,
    /// Écart que l'accès peut rattraper avant la dalle ou les places : 5 % sur 4 m, puis 18 %.
    pub rattrapable: f64,
}

impl EntreeOut {
    pub fn depassement(&self) -> f64 {
        self.ecart.abs() - self.rattrapable
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct NiveauOut {
    pub cote: f64,
    pub repere: P2,
    pub places: usize,
}

/// Mur entre deux niveaux, et sa rampe.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LiaisonOut {
    #[serde(flatten)]
    pub coupe: Coupe,
    /// Écart des axes de murs à celui de la rampe.
    pub ecart: f64,
    /// Terre retenue entre les deux niveaux, au plus haut du mur (m).
    pub hauteur: f64,
    /// Murs : position, altitude du sol au-dessus puis au-dessous.
    pub murs: Vec<Vec<[f64; 4]>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rampe: Option<RampeOut>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct RampeOut {
    /// De la tête (deux premiers coins) au pied.
    pub q: [P2; 4],
    /// Axe et altitudes, de la tête au pied.
    pub axe: Vec<[f64; 3]>,
    pub longueur: f64,
    pub pente: f64,
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn pt(p: &P2) -> V2 {
    v2(p[0], p[1])
}

fn xy(p: V2) -> P2 {
    [p.x, p.y]
}

/// Distance d'un point au bord d'un contour fermé.
fn au_bord(p: V2, c: &[V2]) -> f64 {
    dist_to_poly(p, c).min(dist_to_poly(p, &[c[c.len() - 1], c[0]]))
}

/// Altitude de la voie devant une entrée : médiane entre 1 et 4 m hors de la parcelle.
pub(crate) fn voie(r: &Relief, p: V2, dehors: V2) -> Option<f64> {
    let mut z: Vec<f64> = (1..=4).filter_map(|k| r.altitude(xy(p + dehors * k as f64))).collect();
    z.sort_by(f64::total_cmp);
    z.get(z.len() / 2).copied().or_else(|| r.altitude(xy(p)))
}

/// Ce dont la plate-forme monte par mètre, en x et en y.
fn montee(g: &Plateforme, terrain: V2, angle: f64) -> V2 {
    let (s, c) = angle.to_radians().sin_cos();
    let axe = match g.sens {
        Sens::Terrain if terrain.len() > 1e-6 => terrain.norm(),
        Sens::Terrain | Sens::Rangees => v2(c, s),
        Sens::Travers => v2(-s, c),
    };
    let pente = g.pente.unwrap_or_else(|| terrain.len().min(accessibilite::PMR_DEVERS_MAX.v));
    axe * if axe.dot(terrain) < 0.0 { -pente } else { pente }
}

fn moyenne(l: impl Iterator<Item = f64>) -> Option<f64> {
    let (s, n) = l.fold((0.0, 0), |(s, n), x| (s + x, n + 1));
    (n > 0).then(|| s / n as f64)
}

/// Terrain naturel de la parcelle, et ce que la plate-forme lui doit.
pub(crate) struct Terrain<'a> {
    relief: &'a Relief,
    parcelle: Vec<V2>,
    noeuds: Vec<(V2, f64)>,
    /// Pente du plan moyen, vers l'amont.
    pub pente: V2,
    pub montee: V2,
    /// Point d'entrée et altitude de la voie devant lui.
    pub acces: Vec<(V2, f64)>,
}

impl<'a> Terrain<'a> {
    /// `angle` : direction des rangées, en degrés.
    pub fn nouveau(site: &Site, relief: &'a Relief, angle: f64) -> Option<Self> {
        let parcelle: Vec<V2> = site.parcel.iter().map(pt).collect();
        let bruts = relief.dans(&site.parcel);
        let pente = gradient(&bruts).map_or(v2(0.0, 0.0), |g| pt(&g));
        let (n, sens) = (parcelle.len(), signed_area(&parcelle).signum());
        let acces = site.entries.iter().filter(|e| e.edge < n).filter_map(|e| {
            let (a, b) = (parcelle[e.edge], parcelle[(e.edge + 1) % n]);
            let p = a + (b - a) * e.t;
            Some((p, voie(relief, p, (b - a).norm().left() * -sens)?))
        });
        let acces = acces.collect();
        let noeuds: Vec<(V2, f64)> = bruts.iter().map(|(p, z)| (pt(p), *z)).collect();
        (!noeuds.is_empty()).then(|| Terrain { relief, parcelle, noeuds, pente, montee: montee(&site.plateforme, pente, angle), acces })
    }

    /// Point coté d'un niveau : le nœud le plus proche de son milieu.
    fn repere(&self, coupes: &[Coupe], k: usize) -> V2 {
        let dedans = || self.noeuds.iter().map(|x| x.0).filter(|p| niveau(coupes, *p) == k && !coupes.iter().any(|c| c.abscisse(*p).is_some()));
        let Some(cx) = moyenne(dedans().map(|p| p.x)).zip(moyenne(dedans().map(|p| p.y))) else { return self.noeuds[0].0 };
        let centre = v2(cx.0, cx.1);
        dedans().min_by(|a, b| (*a - centre).len().total_cmp(&(*b - centre).len())).unwrap_or(centre)
    }

    /// Altitude de chaque niveau à l'origine du plan. `borne` : l'écart entre deux niveaux tient dans leur rampe.
    pub fn bases(&self, g: &Plateforme, coupes: &[Coupe], acces: Option<&Trace>, borne: bool) -> Vec<f64> {
        let n = coupes.len() + 1;
        let equilibre = |k: usize| moyenne(self.noeuds.iter().filter(|x| niveau(coupes, x.0) == k).map(|x| x.1 - self.montee.dot(x.0)));
        let tout = moyenne(self.noeuds.iter().map(|x| x.1 - self.montee.dot(x.0))).unwrap_or(0.0);
        let mut b: Vec<f64> = (0..n).map(|k| equilibre(k).unwrap_or(tout)).collect();
        // Poids de chaque niveau : sa surface, ou sans limite si sa cote est donnée.
        let mut poids: Vec<f64> = (0..n).map(|k| 1.0 + self.noeuds.iter().filter(|x| niveau(coupes, x.0) == k).count() as f64).collect();
        match g.calage {
            Calage::Equilibree => {}
            Calage::Entree => {
                if let Some((p, z)) = self.acces.first() {
                    let k = niveau(coupes, *p);
                    (b[k], poids[k]) = (z - self.montee.dot(*p), 1e12);
                }
            }
            Calage::Imposee => {
                for (k, cote) in [Some(g.cote), g.cotes[0], g.cotes[1]].into_iter().take(n).enumerate() {
                    if let Some(c) = cote {
                        (b[k], poids[k]) = (c - self.montee.dot(self.repere(coupes, k)), 1e12);
                    }
                }
            }
        }
        // Deux niveaux trop écartés pour leur rampe se rapprochent, le plus petit davantage : la terre
        // reste équilibrée sur l'ensemble.
        for _ in 0..if borne && (n > 1 || acces.is_some()) { 40 } else { 0 } {
            for (k, c) in coupes.iter().enumerate().filter(|(_, c)| c.a_rampe()) {
                let h = self.chute(&b, c, k);
                let trop = h - h.signum() * h.abs().min((c.denivele(g.rampe) - 0.01).max(0.0));
                if poids[k].min(poids[k + 1]) < 1e12 {
                    let s = poids[k] + poids[k + 1];
                    b[k] -= trop * poids[k + 1] / s;
                    b[k + 1] += trop * poids[k] / s;
                }
            }
            // La voie, elle, ne bouge pas.
            if let Some((t, k)) = acces.map(|t| (t, niveau(coupes, t.bout()))).filter(|x| poids[x.1] < 1e12) {
                let h = self.montant(&b, t, k);
                b[k] -= h - h.signum() * h.abs().min((denivele(t.portee(), g.rampe, h < 0.0) - 0.01).max(0.0));
            }
        }
        b
    }

    /// Hauteur du niveau `k` au-dessus de la voie, au bout de la rampe d'accès.
    pub fn montant(&self, bases: &[f64], t: &Trace, k: usize) -> f64 {
        bases[k] + self.montee.dot(t.bout()) - self.acces.first().map_or(0.0, |a| a.1)
    }

    /// Descente de la rampe `c`, du niveau `k` au suivant ; à défaut de rampe, hauteur du mur.
    pub fn chute(&self, bases: &[f64], c: &Coupe, k: usize) -> f64 {
        let [tete, pied] = c.bouts();
        bases[k] - bases[k + 1] + self.montee.dot(tete - pied)
    }
}

/// On arrive par un étage : le rez se pose sur la pente, le reste de la parcelle garde son sol naturel.
fn sous_un_ouvrage(o: &crate::ouvrage::OuvrageOut, a: &crate::ouvrage::arrivee::ArriveeOut) -> PlateformeOut {
    let ecart = a.plancher - a.voie;
    PlateformeOut {
        cote: a.cote,
        bas: a.cote,
        haut: a.cote,
        pente: 0.0,
        montee: [0.0, 0.0],
        repere: [0, 1].map(|i| r3(o.dalle.iter().map(|p| p[i]).sum::<f64>() / 4.0)),
        deblai: a.deblai,
        remblai: 0.0,
        amont: a.amont,
        aval: 0.0,
        entrees: vec![EntreeOut { voie: a.voie, ecart: r3(ecart), rattrapable: r3(crate::acces::denivele(a.longueur, nf::PENTE_DEBOUCHE_MAX.v, ecart < 0.0) + 0.02) }],
        niveaux: Vec::new(),
        liaisons: Vec::new(),
        acces: None,
    }
}

/// Plate-forme d'un parc de surface ou d'un ouvrage, si le relief est connu.
pub fn calculer(site: &Site, lay: &Layout) -> Option<PlateformeOut> {
    let r = site.relief.as_ref().filter(|_| lay.pente.is_none())?;
    if let Some(a) = lay.ouvrage.as_ref().and_then(|o| o.arrivee.as_ref().map(|a| (o, a))) {
        return Some(sous_un_ouvrage(a.0, a.1));
    }
    let g = &site.plateforme;
    let mut t = Terrain::nouveau(site, r, lay.angle)?;
    let (n, surface, nb) = (t.parcelle.len(), signed_area(&t.parcelle), t.noeuds.len() as f64);

    // Un ouvrage est posé à plat ; sa cote s'inscrit à l'écart de la dalle, de la limite et des bâtiments.
    // Celle d'un parc de surface vaut en son milieu.
    let dalle = lay.ouvrage.as_ref().map(|o| Quad(o.dalle.map(|p| pt(&p))));
    let coupes: &[Coupe] = if dalle.is_some() { &[] } else { &site.coupes };
    let reperes: Vec<V2> = match &dalle {
        Some(d) => {
            t.montee = v2(0.0, 0.0);
            let batiments: Vec<Vec<V2>> = site.buildings.iter().map(|b| b.poly.iter().map(pt).collect()).collect();
            let degagement = |p: V2| batiments.iter().map(|b| &b[..]).chain([&t.parcelle[..], &d.0[..]]).map(|c| au_bord(p, c)).fold(f64::MAX, f64::min);
            let libre = t.noeuds.iter().map(|x| x.0).filter(|p| !d.contains(*p)).max_by(|a, b| degagement(*a).total_cmp(&degagement(*b)));
            vec![libre.unwrap_or(d.center())]
        }
        None => (0..=coupes.len()).map(|k| t.repere(coupes, k)).collect(),
    };
    let trace = site.acces.filter(|_| dalle.is_none()).and_then(|a| Trace::new(site, a));
    let cotes: Vec<f64> = t.bases(g, coupes, trace.as_ref(), true).iter().zip(&reperes).map(|(b, p)| ((b + t.montee.dot(*p)) * 100.0).round() / 100.0).collect();
    let bases: Vec<f64> = cotes.iter().zip(&reperes).map(|(c, p)| c - t.montee.dot(*p)).collect();
    let plan = |k: usize, p: V2| bases[k] + t.montee.dot(p);
    // Une rampe garde en travers la pente des niveaux : elle les rejoint sans marche. `y` : écart à son axe.
    let sur_rampe = |k: usize, s: f64, y: f64| {
        let h = t.chute(&bases, &coupes[k], k);
        plan(k, coupes[k].bouts()[0]) - h.signum() * coupes[k].descente(s, h.abs()) + t.montee.dot(pt(&coupes[k].amont)) * y
    };
    // Rampe d'accès : de la voie au niveau, en prenant peu à peu sa pente en travers.
    let montant = trace.as_ref().map(|r| { let h = t.montant(&bases, r, niveau(coupes, r.bout())); (h, Profil::new(r.portee(), h.abs(), h < 0.0)) });
    let sur_acces = |r: &Trace, s: f64, p: V2| {
        let (h, profil) = montant.unwrap();
        let (i, k) = ((s / r.pas).floor().min(r.axe.len() as f64 - 2.0) as usize, (s / r.pas).fract());
        let k = if s >= r.acces.l { 1.0 } else { k };
        let (axe, parcouru) = (r.axe[i] + (r.axe[i + 1] - r.axe[i]) * k, r.interieur[i] + (r.interieur[i + 1] - r.interieur[i]) * k);
        t.acces[0].1 + h.signum() * profil.a(parcouru) + t.montee.dot(p - axe) * s / r.acces.l
    };
    // Un demi-plateau sous le rez se creuse ; au-dessus, il est porté.
    let enfonce = |p: V2| lay.ouvrage.as_ref().filter(|_| dalle.as_ref().is_some_and(|d| d.contains(p))).map_or(0.0, |o| o.decalage(xy(p)).min(0.0));
    let sol_niveaux = |p: V2| enfonce(p) + match coupes.iter().enumerate().find_map(|(k, c)| Some((k, c.abscisse(p)?))) {
        Some((k, s)) => sur_rampe(k, s, coupes[k].local(p).1),
        None => plan(niveau(coupes, p), p),
    };
    let sol = |p: V2| match trace.as_ref().and_then(|r| Some((r, r.abscisse(p)?))) {
        Some((r, s)) => sur_acces(r, s, p),
        None => sol_niveaux(p),
    };

    let places: Vec<Quad> = lay.stalls.iter().map(|s| Quad(s.q.map(|p| pt(&p)))).collect();
    let entrees = t.acces.iter().map(|&(p, voie)| {
        let jusqua = |q: &Quad| if q.contains(p) { 0.0 } else { au_bord(p, &q.0) };
        let l = match &dalle {
            Some(d) => jusqua(d),
            None => places.iter().map(jusqua).fold(f64::MAX, f64::min),
        };
        let palier = nf::LONGUEUR_DEBOUCHE.v;
        let rattrapable = nf::PENTE_DEBOUCHE_MAX.v * l.min(palier) + nf::PENTE_RAMPE_MAX.v * (l - palier).clamp(0.0, 1000.0);
        EntreeOut { voie: r3(voie), ecart: r3(sol(p) - voie), rattrapable: r3(rattrapable) }
    });

    // Terre au-dessus du sol fini, puis au-dessous.
    let ecarts: Vec<f64> = t.noeuds.iter().map(|x| x.1 - sol(x.0)).collect();
    let volume = |signe: f64| (surface.abs() * ecarts.iter().map(|e| (signe * e).max(0.0)).sum::<f64>() / nb).round();
    let limite: Vec<f64> = (0..n)
        .flat_map(|i| {
            let (a, d) = (t.parcelle[i], t.parcelle[(i + 1) % n] - t.parcelle[i]);
            let k = d.len().ceil().max(1.0) as usize;
            (0..k).map(move |j| a + d * (j as f64 / k as f64))
        })
        .filter_map(|p| Some(t.relief.altitude(xy(p))? - sol(p)))
        .collect();

    // Murs entre niveaux : le long d'une rampe, elle remplace l'un des deux sols.
    let liaisons: Vec<LiaisonOut> = coupes
        .iter()
        .enumerate()
        .map(|(k, c)| {
            let axe = c.rampe().map(|_| {
                let pas = c.l.ceil() as usize;
                (0..=pas).map(|i| c.l * i as f64 / pas as f64).collect::<Vec<f64>>()
            });
            let mur = |[a, b]: [V2; 2]| -> Vec<[f64; 4]> {
                let (long, haut) = ((b - a).len(), c.local(a).1 > 0.0);
                let debut = c.local(a).0 + c.l / 2.0; // abscisse du mur, comptée depuis la tête de la rampe
                let mut s: Vec<f64> = axe.iter().flatten().map(|x| x - debut).filter(|x| *x > 0.0 && *x < long).chain([0.0, long]).collect();
                s.sort_by(f64::total_cmp);
                s.into_iter()
                    .map(|x| {
                        let p = a + (b - a) * (x / long);
                        let sur = x + debut;
                        let rampe = (axe.is_some() && (0.0..=c.l).contains(&sur)).then(|| sur_rampe(k, sur, c.local(p).1));
                        let (z1, z0) = if haut { (plan(k, p), rampe.unwrap_or(plan(k + 1, p))) } else { (rampe.unwrap_or(plan(k, p)), plan(k + 1, p)) };
                        [r3(p.x), r3(p.y), r3(z1), r3(z0)]
                    })
                    .collect()
            };
            let h = t.chute(&bases, c, k).abs();
            let murs: Vec<Vec<[f64; 4]>> = c.murs(&t.parcelle).into_iter().map(mur).collect();
            LiaisonOut {
                coupe: *c,
                ecart: c.ecart(),
                hauteur: r3(murs.iter().flatten().map(|m| m[2] - m[3]).fold(0.0, f64::max)),
                murs,
                rampe: axe.as_ref().zip(c.rampe()).map(|(axe, q)| {
                    let [a, b] = c.bouts();
                    let [q0, q1, q2, q3] = q.0.map(|p| xy(p).map(r3));
                    RampeOut {
                        q: [q0, q3, q2, q1],
                        axe: axe.iter().map(|&s| { let p = a + (b - a) * (s / c.l); [r3(p.x), r3(p.y), r3(sur_rampe(k, s, 0.0))] }).collect(),
                        longueur: r3(c.l),
                        pente: (c.pente(h) * 1e4).round() / 1e4,
                    }
                }),
            }
        })
        .collect();
    let niveaux: Vec<NiveauOut> = if coupes.is_empty() {
        Vec::new()
    } else {
        (0..=coupes.len()).map(|k| NiveauOut { cote: cotes[k], repere: xy(reperes[k]).map(r3), places: places.iter().filter(|q| niveau(coupes, q.center()) == k).count() }).collect()
    };
    let acces = trace.as_ref().zip(montant).map(|(r, (_, profil))| {
        let murs: Vec<Vec<[f64; 4]>> = r
            .murs()
            .iter()
            .map(|m| m.iter().map(|&(p, s)| { let (a, b) = (sur_acces(r, s, p), sol_niveaux(p)); [r3(p.x), r3(p.y), r3(a.max(b)), r3(a.min(b))] }).collect())
            .collect();
        AccesOut {
            acces: r.acces,
            axe: r.axe.iter().enumerate().map(|(i, p)| [r3(p.x), r3(p.y), r3(sur_acces(r, r.pas * i as f64, *p))]).collect(),
            dir: r.dir.iter().map(|d| [d.x, d.y].map(|x| (x * 1e5).round() / 1e5)).collect(),
            demi: r.demi.iter().map(|d| d.map(r3)).collect(),
            sol: r.sol.iter().map(|d| d.map(r3)).collect(),
            hauteur: r3(murs.iter().flatten().map(|m| m[2] - m[3]).fold(0.0, f64::max)),
            murs,
            pente: (profil.pente * 1e4).round() / 1e4,
        }
    });
    let altitudes = || t.parcelle.iter().map(|p| plan(niveau(coupes, *p), *p)).chain(liaisons.iter().flat_map(|l| l.murs.iter().flatten().flat_map(|m| [m[2], m[3]])));

    Some(PlateformeOut {
        cote: cotes[0],
        bas: r3(altitudes().fold(f64::MAX, f64::min)),
        haut: r3(altitudes().fold(f64::MIN, f64::max)),
        pente: (t.montee.len() * 1e4).round() / 1e4,
        montee: xy(t.montee),
        repere: xy(reperes[0]).map(r3),
        deblai: volume(1.0),
        remblai: volume(-1.0),
        amont: r3(limite.iter().copied().fold(0.0, f64::max)),
        aval: r3(limite.iter().map(|e| -e).fold(0.0, f64::max)),
        entrees: entrees.collect(),
        niveaux,
        liaisons,
        acces,
    })
}
