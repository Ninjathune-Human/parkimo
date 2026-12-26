//! Parc enterré : des plateaux sous une dalle plantée, sans étage au-dessus.
//!
//! Ce que le règlement ERP type PS impose à un parc qui n'est pas largement ventilé prend des places :
//! escaliers derrière un sas (PS 13), recoupements (PS 12), désenfumage mécanique (PS 18), sprinkleurs
//! au-delà de deux niveaux (PS 29). La rampe d'accès est soit dehors, droite, à double sens, au nu de
//! la paroi ; soit dans le parc, les rampes entre niveaux montant jusqu'au sol.
//!
//! Hypothèses Parkimo, à confirmer par les bureaux d'études : paroi périphérique d'épaisseur constante,
//! porteuse (pas de poteau contre elle) ; air à 8 m/s dans les gaines, un conduit par niveau jusqu'au
//! sol ; un local de deux places à R-1 contre chaque gaine ; la dalle de couverture s'épaissit comme la
//! racine de sa charge.

use super::normes::{neufert, nf, ps};
use super::plateau::{Gabarit, Implantation, PlaceLoc, Plan};
use super::systemes::{cm_sup, Plancher};
use super::Ouvrage;
use crate::geom::{v2, Quad, Region, V2};
use crate::region;
use geo::algorithm::buffer::{BufferStyle, LineCap, LineJoin};
use geo::{BooleanOps, Buffer, Coord, LineString, MultiPolygon};
use serde::Deserialize;

/// Rampe d'accès : dehors, contre la paroi, ou dans le parc, au-dessus des rampes entre niveaux.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Acces {
    /// Dehors pour un seul niveau, si le terrain la reçoit ; sinon dans le parc.
    #[default]
    Auto,
    Dehors,
    Dedans,
}

pub const NIVEAUX_MAX: u32 = 4;
/// Vitesse de l'air dans les gaines de désenfumage (m/s).
pub const VITESSE: f64 = 8.0;
/// Murs des gaines, des sas et des recoupements (m).
const MUR: f64 = 0.20;
/// Murs de la rampe d'accès, dehors (m).
pub const MUR_RAMPE: f64 = 0.30;
/// Places d'un local de ventilateurs, à R-1.
const PLACES_LOCAL: usize = 2;
/// Poids de la terre (kN/m³), au-delà des 0,30 m que comprend la charge d'une toiture plantée.
const TERRE: (f64, f64) = (20.0, 0.30);

/// Réglages d'un parc enterré, ramenés à ce qu'il admet.
pub fn regles(o: &Ouvrage, largeur_place: f64) -> Ouvrage {
    let niveaux = o.niveaux.clamp(1, NIVEAUX_MAX);
    Ouvrage {
        niveaux,
        facade: o.paroi.clamp(0.20, 1.50),
        terre: o.terre.clamp(0.0, 2.0),
        pente_acces: o.pente_acces.clamp(0.05, nf::PENTE_RAMPE_MAX.v),
        largement_ventile: false,
        controle: false,
        sprinkleurs: o.sprinkleurs || niveaux as f64 > ps::NIVEAUX_SANS_SPRINKLEURS.v,
        implantation: match o.implantation {
            Implantation::DemiNiveaux | Implantation::Inclines | Implantation::HeliceExt | Implantation::HeliceFacade | Implantation::Laterale => Implantation::Auto,
            i => i,
        },
        // Deux volées et leurs deux voiles dans une place : l'autre est au sas.
        volee: o.volee.min((largeur_place - 2.0 * MUR) / 2.0).max(0.90),
        ..o.clone()
    }
}

/// Dalle de couverture : épaisseur et retombée.
pub struct Couverture {
    pub epaisseur: f64,
    pub retombee: f64,
}

/// La hauteur d'une dalle ou d'une poutre fléchie croît comme la racine de sa charge : poids propre et
/// toiture plantée, au lieu du poids propre et des voitures (charges de Neufert).
pub fn couverture(pl: &Plancher, terre: f64) -> Couverture {
    let propre = 25.0 * pl.epaisseur;
    let plantee = neufert::CHARGE_TOITURE_PLANTEE.v + TERRE.0 * (terre - TERRE.1).max(0.0);
    let k = ((propre + plantee) / (propre + neufert::CHARGE_PLATEAU.v)).sqrt();
    Couverture { epaisseur: cm_sup(pl.epaisseur * k), retombee: cm_sup(pl.retombee * k) }
}

impl Couverture {
    pub fn hauteur_min(&self) -> f64 {
        (nf::HAUTEUR_LIBRE.v + self.epaisseur).max(nf::HAUTEUR_SOUS_OBSTACLE.v + self.epaisseur + self.retombee)
    }
}

/// Demi-tour à garder libre en surface devant la tête de chaque rampe droite, du côté du plateau : la voie
/// de 4,00 m tourne à 8,50 m de rayon extérieur (NF P 91-100, § 3.3).
pub fn degagements(plan: &Plan) -> Vec<Vec<V2>> {
    let (r, demi) = (nf::RAYON_EXTERIEUR_MIN.v, nf::VOIE_COURBE_SENS_UNIQUE.v / 2.0);
    let milieu = v2(plan.longueur(), plan.largeur()) * 0.5;
    plan.rampes
        .iter()
        .filter(|x| x.forme == super::plateau::Forme::Droite)
        .map(|x| {
            let d = (x.haut - x.bas).norm();
            let cote = d.left() * if d.left().dot(milieu - x.haut) < 0.0 { -1.0 } else { 1.0 };
            let c = x.haut + d * 0.5 + cote * (r - demi);
            (0..=12).map(|i| std::f64::consts::PI * i as f64 / 12.0).map(|a| c + (d * a.sin() - cote * a.cos()) * (r + 0.3)).collect()
        })
        .collect()
}

/// Poteaux contre la paroi : les planchers s'y appuient.
pub fn sans_poteaux_de_rive(plan: &mut Plan) {
    let bouts = |l: &[f64]| [l.first().copied(), l.last().copied()];
    let (u, v) = (bouts(&plan.axes_u), bouts(&plan.axes_v));
    plan.poteaux.retain(|p| !u.iter().flatten().any(|x| (x - p.c.x).abs() < 1e-6) && !v.iter().flatten().any(|x| (x - p.c.y).abs() < 1e-6));
}

fn bornes(q: &[V2; 4]) -> (V2, V2) {
    q.iter().fold((v2(f64::MAX, f64::MAX), v2(f64::MIN, f64::MIN)), |(a, b), p| (v2(a.x.min(p.x), a.y.min(p.y)), v2(b.x.max(p.x), b.y.max(p.y))))
}

fn rect(x: (f64, f64), y: (f64, f64)) -> [V2; 4] {
    [v2(x.0, y.0), v2(x.1, y.0), v2(x.1, y.1), v2(x.0, y.1)]
}

/// Paroi contre laquelle une place est adossée : 0 et 1 le long des allées, 2 et 3 en travers.
fn cote(plan: &Plan, g: &Gabarit, pl: &PlaceLoc) -> Option<usize> {
    let (x, bouts, base) = if pl.rive { (pl.q[0].x, plan.longueur(), 2) } else { (pl.q[0].y, plan.largeur(), 0) };
    [g.facade, bouts - g.facade].iter().position(|b| (x - b).abs() < 0.02).map(|i| base + i)
}

/// Étendue d'une place le long de sa paroi.
fn etendue(c: usize, pl: &PlaceLoc) -> (f64, f64) {
    let (a, b) = bornes(&pl.q);
    if c != 2 && c != 3 { (a.x, b.x) } else { (a.y, b.y) }
}

/// Places adossées à la paroi, par suites sans interruption, dans l'ordre ; `partout` : dans toutes les
/// rangées, celles du milieu sous des numéros au-delà de 3.
fn suites(plan: &Plan, g: &Gabarit, sauf: &[String], partout: bool) -> Vec<(usize, Vec<usize>)> {
    let milieu = |pl: &PlaceLoc| (partout && !pl.rive).then(|| 4 + 2 * (pl.q[0].y * 100.0).round() as usize + usize::from(pl.q[3].y > pl.q[0].y));
    let mut l: Vec<(usize, (f64, f64), usize)> = plan
        .places
        .iter()
        .enumerate()
        .filter(|(_, pl)| !sauf.contains(&pl.cle) && !super::noyaux::encombre(plan, &pl.q))
        .filter_map(|(i, pl)| cote(plan, g, pl).or_else(|| milieu(pl)).map(|c| (c, etendue(c, pl), i)))
        .collect();
    l.sort_by(|a, b| a.0.cmp(&b.0).then(a.1 .0.total_cmp(&b.1 .0)));
    let mut out: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut fin = f64::NAN;
    for (c, (a, b), i) in l {
        match out.last_mut().filter(|s| s.0 == c && (a - fin).abs() < 0.02) {
            Some(s) => s.1.push(i),
            None => out.push((c, vec![i])),
        }
        fin = b;
    }
    out
}

/// Emprise d'une suite de places voisines, dans l'ordre d'une place : fond, puis côté allée.
fn reunies(plan: &Plan, s: &[usize]) -> [V2; 4] {
    let (a, b) = (&plan.places[s[0]].q, &plan.places[s[s.len() - 1]].q);
    [a[0], b[1], b[2], a[3]]
}

// ---------------------------------------------------------------- rampe d'accès dehors

/// Rampe droite dehors, à double sens : elle finit au nu de la paroi, face à une allée. Repère du plateau.
#[derive(Clone, Debug)]
pub struct Passage {
    /// Places de R-1 que le passage supprime.
    pub retirees: Vec<String>,
    /// Ouverture dans la paroi.
    pub baie: [V2; 4],
    /// Rampe, du pied (`q[0]`, `q[1]`) à la tête.
    pub rampe: [V2; 4],
    /// Palier de 4,00 m à 5 % au plus avant la voirie (NF P 91-100, § 3.4).
    pub palier: [V2; 4],
    pub pied: V2,
    pub tete: V2,
    pub dehors: V2,
}

impl Passage {
    /// Emprise de la tranchée, murs compris.
    pub fn tranchee(&self) -> [V2; 4] {
        let t = (self.rampe[1] - self.rampe[0]).norm() * MUR_RAMPE;
        [self.rampe[0] - t, self.rampe[1] + t, self.palier[2] + t, self.palier[3] - t]
    }
}

/// Toutes les positions de la rampe d'accès : une largeur `large` dans une suite de places, ou au bout
/// d'une allée qui touche la paroi.
pub fn passages(plan: &Plan, g: &Gabarit, large: f64, longueur: f64) -> Vec<Passage> {
    let (l, w) = (plan.longueur(), plan.largeur());
    let besoin = large + 2.0 * MUR_RAMPE;
    let pose = |c: usize, t: f64, retirees: Vec<String>| {
        let pt = |t: f64, e: f64| match c {
            0 => v2(t, -e),
            1 => v2(t, w + e),
            2 => v2(-e, t),
            _ => v2(l + e, t),
        };
        let h = large / 2.0;
        let bande = |a: f64, b: f64| [pt(t - h, a), pt(t + h, a), pt(t + h, b), pt(t - h, b)];
        let fin = longueur + nf::LONGUEUR_DEBOUCHE.v;
        Passage {
            retirees,
            baie: bande(-g.facade, 0.0),
            rampe: bande(0.0, longueur),
            palier: bande(longueur, fin),
            pied: pt(t, 0.0),
            tete: pt(t, longueur),
            dehors: pt(0.0, 1.0) - pt(0.0, 0.0),
        }
    };
    // Une rampe ne débouche ni sur un poteau, ni sur une rampe entre niveaux.
    let libre = |q: [V2; 4]| {
        let (a, b) = bornes(&q);
        let m = v2(g.pu, g.pv) * 0.5;
        !plan.poteaux.iter().any(|p| p.c.x + m.x > a.x && p.c.x - m.x < b.x && p.c.y + m.y > a.y && p.c.y - m.y < b.y)
            && !plan.rampes.iter().filter(|r| r.occupe()).any(|r| Quad(r.q).shrink(0.01).overlaps(&Quad(q)))
    };
    let mut out = Vec::new();
    let mut garnis = [false; 4];
    for (c, s) in suites(plan, g, &[], false) {
        garnis[c] = true;
        for a in 0..s.len() {
            let debut = etendue(c, &plan.places[s[a]]).0;
            let Some(b) = (a..s.len()).find(|&b| etendue(c, &plan.places[s[b]]).1 - debut >= besoin - 1e-6) else { break };
            let t = (debut + etendue(c, &plan.places[s[b]]).1) / 2.0;
            let (lo, hi) = bornes(&reunies(plan, &s[a..=b]));
            let h = large / 2.0;
            let couloir = if c < 2 { rect((t - h, t + h), (lo.y, hi.y)) } else { rect((lo.x, hi.x), (t - h, t + h)) };
            if libre(couloir) {
                out.push(pose(c, t, s[a..=b].iter().map(|&i| plan.places[i].cle.clone()).collect()));
            }
        }
    }
    // Paroi sans places : l'allée la touche.
    for (q, _) in plan.allees.iter().filter(|(_, c)| !c.starts_with("AL/P")) {
        let (a, b) = bornes(q);
        let pres = g.facade + g.pu + 0.05;
        for (c, touche, (t0, t1)) in [(0, a.y < pres, (a.x, b.x)), (1, b.y > w - pres, (a.x, b.x)), (2, a.x < pres, (a.y, b.y)), (3, b.x > l - pres, (a.y, b.y))] {
            let n = ((t1 - t0 - besoin) / 5.0).floor();
            if garnis[c] || !touche || n < 0.0 {
                continue;
            }
            out.extend((0..=n as usize).map(|i| t0 + besoin / 2.0 + 5.0 * i as f64).map(|t| pose(c, t, Vec::new())));
        }
    }
    out
}

// ---------------------------------------------------------------- compartiments et désenfumage

/// Ce que la sécurité incendie ajoute au plateau.
#[derive(Clone, Debug, Default)]
pub struct Equipement {
    pub compartiments: usize,
    /// Murs de recoupement et portes coupe-feu dans les allées.
    pub murs: Vec<[V2; 4]>,
    pub portes: Vec<[V2; 4]>,
    /// Gaines, à tous les niveaux : emprise, extraction ou amenée d'air.
    pub gaines: Vec<([V2; 4], bool)>,
    /// Locaux de ventilateurs, à R-1, et les places qu'ils y prennent.
    pub locaux: Vec<([V2; 4], bool)>,
    pub retirees: Vec<String>,
    /// Extraction du compartiment le plus chargé (m³/h).
    pub debit: f64,
    /// Recoupements, gaines ou locaux qui n'ont pas trouvé de place.
    pub manque: Vec<&'static str>,
}

/// Places voisines d'une gaine de section `aire` (m²), murs compris.
pub fn places_gaine(aire: f64, g: &Gabarit) -> usize {
    (((aire / (g.d - 2.0 * MUR)) + 2.0 * MUR) / g.w - 1e-9).ceil().max(1.0) as usize
}

/// Recoupe le plateau et loge les gaines de désenfumage ; `sauf` : places déjà promises à R-1.
pub fn equiper(plan: &mut Plan, g: &Gabarit, o: &Ouvrage, sauf: &[String]) -> Equipement {
    let (l, w) = (plan.longueur(), plan.largeur());
    let surface = l * w;
    let seuil = if o.sprinkleurs {
        ps::COMPARTIMENT_SPRINKLE.v
    } else if surface <= ps::COMPARTIMENT_NIVEAU.v {
        ps::COMPARTIMENT_NIVEAU.v
    } else {
        ps::COMPARTIMENT.v
    };
    let mut e = Equipement { compartiments: (surface / seuil - 1e-9).ceil().max(1.0) as usize, ..Default::default() };

    // Murs sur une file, hors des rampes et des cages : entre deux places, ou entre deux rangées dos à
    // dos ; d'abord dans le sens qui coupe la plus grande dimension.
    let murs_possibles = |plan: &Plan, travers: bool| -> Option<Vec<f64>> {
        let xy = |p: V2| if travers { p.x } else { p.y };
        let coupe = |u: f64, q: &[V2; 4]| { let (a, b) = bornes(q); xy(a) < u - MUR / 2.0 - 0.01 && xy(b) > u + MUR / 2.0 + 0.01 };
        let franche = |u: f64| {
            !plan.places.iter().any(|p| coupe(u, &p.q)) && !plan.noyaux.iter().any(|n| coupe(u, &n.q)) && !plan.rampes.iter().filter(|r| r.occupe()).any(|r| coupe(u, &r.q))
        };
        let (files, etendue, marge) = if travers { (&plan.axes_u, l, plan.long.debut + 1.0) } else { (&plan.axes_v, w, g.d + g.allee) };
        let files: Vec<f64> = files.iter().copied().filter(|&u| u > marge && u < etendue - marge && franche(u)).collect();
        let mut choisis: Vec<f64> = Vec::new();
        for j in 1..e.compartiments {
            let vise = etendue * j as f64 / e.compartiments as f64;
            choisis.push(files.iter().copied().filter(|u| !choisis.contains(u)).min_by(|a, b| (a - vise).abs().total_cmp(&(b - vise).abs()))?);
        }
        choisis.sort_by(f64::total_cmp);
        Some(choisis)
    };
    if e.compartiments > 1 {
        let sens = if l >= w { [true, false] } else { [false, true] };
        match sens.into_iter().find_map(|s| murs_possibles(plan, s).map(|m| (s, m))) {
            Some(x) => plan.recoupements = x,
            None => e.manque.push("un recoupement"),
        }
    }
    let (travers, files) = plan.recoupements.clone();
    let mur = |u: f64, a: f64, b: f64| { let x = (u - MUR / 2.0, u + MUR / 2.0); if travers { rect(x, (a, b)) } else { rect((a, b), x) } };
    for &u in &files {
        let (mut fait, fin) = (g.facade, if travers { w } else { l } - g.facade);
        let mut baies: Vec<(f64, f64)> = plan
            .allees
            .iter()
            .map(|(q, _)| bornes(q))
            .map(|(a, b)| if travers { ((a.x, b.x), (a.y, b.y)) } else { ((a.y, b.y), (a.x, b.x)) })
            .filter(|(x, _)| x.0 < u - 0.01 && x.1 > u + 0.01)
            .map(|(_, y)| y)
            .collect();
        baies.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (a, b) in baies {
            if a > fait + 0.05 {
                e.murs.push(mur(u, fait, a));
            }
            e.portes.push(mur(u, a, b));
            fait = b;
        }
        if fin > fait + 0.05 {
            e.murs.push(mur(u, fait, fin));
        }
    }

    // Extraction et amenée d'air de chaque compartiment, aussi loin que possible l'une de l'autre :
    // l'air balaie le niveau. Chaque niveau a son conduit : la gaine de R-1 les contient tous.
    let limites: Vec<f64> = [0.0].into_iter().chain(files).chain([if travers { l } else { w }]).collect();
    let par_place = ps::DESENFUMAGE[usize::from(o.sprinkleurs)].v;
    let mut prises: Vec<String> = Vec::new();
    for lim in limites.windows(2) {
        let dedans = |q: &[V2; 4]| { let m = (q[0] + q[2]) * 0.5; let x = if travers { m.x } else { m.y }; x > lim[0] && x < lim[1] };
        let debit = par_place * plan.places.iter().filter(|p| dedans(&p.q)).count() as f64;
        e.debit = e.debit.max(debit);
        let section = |part: f64| o.niveaux as f64 * part * debit / 3600.0 / VITESSE;
        let tailles = [places_gaine(section(1.0), g), places_gaine(section(ps::AMENEE.v), g)];
        let rangs = |partout: bool| -> Vec<Vec<usize>> {
            let l = suites(plan, g, sauf, partout).into_iter();
            l.flat_map(|(_, s)| s.split(|&i| !dedans(&plan.places[i].q)).map(<[usize]>::to_vec).collect::<Vec<_>>()).collect()
        };
        // Une gaine et son local, d'un côté ou de l'autre.
        type Pose = (Vec<usize>, Vec<usize>);
        let poses = |rangs: &[Vec<usize>], m: usize, local: usize| -> Vec<Pose> {
            rangs
                .iter()
                .flat_map(|r| r.windows(m + local))
                .flat_map(|f| [(f[..m].to_vec(), f[m..].to_vec()), (f[local..].to_vec(), f[..local].to_vec())])
                .collect()
        };
        let centrees = |l: Vec<Pose>| -> Vec<(V2, Pose)> { l.into_iter().map(|p| { let q = reunies(plan, &p.0); ((q[0] + q[2]) * 0.5, p) }).collect() };
        let paire = |partout: bool, local: usize| -> Option<(Pose, Pose)> {
            let rangs = rangs(partout);
            let (a, b) = (centrees(poses(&rangs, tailles[0], local)), centrees(poses(&rangs, tailles[1], local)));
            let disjointes = |x: &Pose, y: &Pose| !x.0.iter().chain(&x.1).any(|i| y.0.contains(i) || y.1.contains(i));
            let mut mieux: Option<(f64, &Pose, &Pose)> = None;
            for (cx, x) in &a {
                for (cy, y) in &b {
                    let d = (*cx - *cy).len();
                    if mieux.is_none_or(|m| d > m.0 + 1e-9) && disjointes(x, y) {
                        mieux = Some((d, x, y));
                    }
                }
            }
            mieux.map(|(_, x, y)| (x.clone(), y.clone()))
        };
        // Contre la paroi de préférence, sinon dans toute rangée ; faute de mieux, sans local.
        let Some((x, y)) = paire(false, PLACES_LOCAL).or_else(|| paire(true, PLACES_LOCAL)).or_else(|| {
            e.manque.push("un local de ventilateurs");
            paire(true, 0)
        }) else {
            e.manque.push("une gaine de désenfumage");
            continue;
        };
        for (p, extraction) in [(x, true), (y, false)] {
            e.gaines.push((reunies(plan, &p.0), extraction));
            prises.extend(p.0.iter().map(|&i| plan.places[i].cle.clone()));
            if !p.1.is_empty() {
                e.locaux.push((reunies(plan, &p.1), extraction));
                e.retirees.extend(p.1.iter().map(|&i| plan.places[i].cle.clone()));
            }
        }
    }
    plan.places.retain(|p| !prises.contains(&p.cle));
    e
}

// ---------------------------------------------------------------- voie de surface

/// Trajet d'une rampe à l'entrée du terrain, tenu sur `demi` de part et d'autre de son axe.
pub struct Trajet {
    /// Amorce depuis la rampe, jusqu'au point `tete`, dégagé, et sa direction.
    pub amorce: Vec<V2>,
    pub tete: (V2, V2),
    /// Point de la limite, et direction vers l'intérieur.
    pub arrivee: (V2, V2),
    pub demi: f64,
    /// Rayon de l'axe dans les courbes.
    pub rayon: f64,
}

fn anneau(p: &[V2]) -> MultiPolygon<f64> {
    MultiPolygon::new(vec![region::to_poly(p)])
}

/// Trajets d'une pose à une autre en deux arcs et une droite, du plus court au plus long.
fn arc_droite_arc((p0, d0): (V2, V2), (p1, d1): (V2, V2), r: f64) -> Vec<Vec<V2>> {
    use std::f64::consts::TAU;
    let cap = |d: V2| d.y.atan2(d.x);
    let dir = |a: f64| v2(a.cos(), a.sin());
    // Arc depuis `p`, du cap `a` au cap `b` ; `s` : +1 à gauche, -1 à droite.
    let arc = |p: V2, a: f64, b: f64, s: f64| -> Vec<V2> {
        let c = p + dir(a).left() * (s * r);
        let mut x = (s * (b - a)).rem_euclid(TAU);
        if x > TAU - 1e-6 {
            x = 0.0;
        }
        let n = (x * r / 0.5).ceil() as usize;
        (1..=n).map(|i| c - dir(a + s * x * i as f64 / n as f64).left() * (s * r)).collect()
    };
    let mut out: Vec<(f64, Vec<V2>)> = Vec::new();
    for (s0, s1) in [(1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
        let (c0, c1) = (p0 + d0.left() * (s0 * r), p1 + d1.left() * (s1 * r));
        let v = c1 - c0;
        // Droite tangente aux deux cercles : extérieure s'ils tournent du même côté, sinon croisée.
        let sinus = if s0 == s1 { 0.0 } else { 2.0 * r / v.len().max(1e-9) };
        if v.len() < 1e-6 || sinus > 1.0 {
            continue;
        }
        let u = cap(v) + s0 * sinus.asin();
        let mut l = vec![p0];
        l.extend(arc(p0, cap(d0), u, s0));
        let quitte = l[l.len() - 1];
        let entre = c1 - dir(u).left() * (s1 * r);
        let n = ((entre - quitte).len() / 0.5).ceil().max(1.0) as usize;
        l.extend((1..=n).map(|i| quitte + (entre - quitte) * (i as f64 / n as f64)));
        l.extend(arc(entre, u, cap(d1), s1));
        out.push((l.windows(2).map(|w| (w[1] - w[0]).len()).sum(), l));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|x| x.1).collect()
}

/// Trajet d'une rampe à l'entrée : son axe, et si les virages tiennent le rayon demandé.
pub struct Chemin {
    pub axe: Vec<V2>,
    pub roulable: bool,
}

/// Chemin dans le terrain et hors des obstacles, au rayon demandé : le plus court en deux courbes et une
/// droite, au besoin par un relais ; à défaut et si `brise`, le plus court en ligne brisée.
pub fn chemin(terrain: &[V2], obstacles: &[Vec<V2>], t: &Trajet, brise: bool) -> Option<Chemin> {
    // Une rampe qui débouche à l'entrée la rejoint tout droit.
    if (t.tete.0 - t.arrivee.0).len() < 6.0 {
        return Some(Chemin { axe: t.amorce.iter().copied().chain([t.tete.0, t.arrivee.0]).collect(), roulable: true });
    }
    let ((p0, d0), (bord, n)) = (t.tete, t.arrivee);
    let e = bord + n * 3.0;
    let gonfle = |d: f64, angles: LineJoin<f64>| -> Vec<Vec<V2>> {
        let style = BufferStyle::new(d).line_join(angles);
        obstacles.iter().flat_map(|o| region::rings_of(&anneau(o).buffer_with_style(style.clone()), 0.0)).collect()
    };
    let zones = |l: Vec<Vec<V2>>| -> Vec<Region> { l.into_iter().map(|r| Region::new(vec![r])).collect() };
    let dedans = region::rings_of(&region::erode(&anneau(terrain), t.demi - 0.5), 1.0);
    let (large, serre) = (zones(gonfle(t.demi + 0.15, LineJoin::Round(0.6))), zones(obstacles.to_vec()));
    let (interieur, parcelle) = (Region::new(dedans.clone()), Region::new(vec![terrain.to_vec()]));
    // Près des deux bouts, seuls comptent les obstacles eux-mêmes.
    let libre = |p: V2| {
        if (p - p0).len() < 4.0 || (p - e).len() < 4.0 {
            parcelle.contains(p) && !serre.iter().any(|z| z.contains(p))
        } else {
            interieur.contains(p) && !large.iter().any(|z| z.contains(p))
        }
    };
    let passe = |l: &[V2]| l.iter().step_by(2).all(|&p| libre(p));
    let long = |l: &[V2]| l.windows(2).map(|w| (w[1] - w[0]).len()).sum::<f64>();
    let depart = (p0 + d0 * 0.5, d0);
    let mut mieux: Option<(f64, Vec<V2>)> = None;
    // D'un seul jet, avec une ligne droite plus ou moins longue avant le premier virage et après le second
    // pour contourner ce qui est près des bouts.
    for avant in [0.0, 3.0, 6.0, 10.0, 15.0] {
        let p = depart.0 + d0 * avant;
        if !(0..=(avant * 2.0) as usize).all(|i| libre(depart.0 + d0 * (i as f64 * 0.5))) {
            break;
        }
        for apres in [0.0, 3.0, 7.0] {
            for rayon in [t.rayon, 1.5 * t.rayon] {
                for l in arc_droite_arc((p, d0), (e + n * apres, -n), rayon) {
                    let x = avant + apres + long(&l);
                    if mieux.as_ref().is_none_or(|m| x < m.0 - 1e-6) && passe(&l) {
                        mieux = Some((x, l));
                    }
                }
            }
        }
    }
    // Sinon par un relais, au coin d'un obstacle.
    let coins: Vec<V2> = gonfle(t.demi + 0.25, LineJoin::Miter(0.5)).into_iter().chain(dedans.clone()).flatten().filter(|&p| libre(p)).collect();
    if mieux.is_none() {
        let mut relais: Vec<(f64, V2)> = coins.iter().map(|&c| ((c - depart.0).len() + (e - c).len(), c)).filter(|x| (x.1 - depart.0).len() > 1.0 && (x.1 - e).len() > 1.0).collect();
        relais.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (borne, c) in relais {
            if mieux.as_ref().is_some_and(|m| borne >= m.0) {
                break;
            }
            let (vient, va) = ((c - depart.0).norm(), (e - c).norm());
            for cap in [va, (vient + va).norm(), vient] {
                let mene = |a: (V2, V2), b: (V2, V2)| arc_droite_arc(a, b, t.rayon).into_iter().find(|l| passe(l));
                let Some(l1) = mene(depart, (c, cap)) else { continue };
                let Some(l2) = mene((c, cap), (e, -n)) else { continue };
                let (x, l): (f64, Vec<V2>) = (long(&l1) + long(&l2), l1.into_iter().chain(l2.into_iter().skip(1)).collect());
                // Pas de boucle : moins de 240° de virages en tout.
                let tourne: f64 = l.windows(3).map(|w| { let (a, b) = (w[1] - w[0], w[2] - w[1]); a.cross(b).atan2(a.dot(b)).abs() }).sum();
                if tourne < 240f64.to_radians() && mieux.as_ref().is_none_or(|m| x < m.0) {
                    mieux = Some((x, l));
                }
            }
        }
    }
    if let Some((_, l)) = mieux {
        return Some(Chemin { axe: t.amorce.iter().copied().chain([p0]).chain(l).chain([bord]).collect(), roulable: true });
    }
    if !brise {
        return None;
    }
    let s = p0 + d0 * 3.0;
    let droit = |a: V2, b: V2| { let n = ((b - a).len() / 0.5).ceil().max(1.0) as usize; (1..n).all(|i| libre(a + (b - a) * (i as f64 / n as f64))) };
    let mut pts = vec![s, e];
    pts.extend(coins);
    let n = pts.len();
    let (mut d, mut de, mut vu) = (vec![f64::INFINITY; n], vec![usize::MAX; n], vec![false; n]);
    d[0] = 0.0;
    while let Some(i) = (0..n).filter(|&i| !vu[i] && d[i].is_finite()).min_by(|&a, &b| d[a].total_cmp(&d[b])) {
        if i == 1 {
            let mut c = vec![1];
            while de[c[c.len() - 1]] != usize::MAX {
                c.push(de[c[c.len() - 1]]);
            }
            return Some(Chemin { axe: t.amorce.iter().copied().chain([p0]).chain(c.iter().rev().map(|&k| pts[k])).chain([bord]).collect(), roulable: false });
        }
        vu[i] = true;
        for j in 0..n {
            let x = d[i] + (pts[j] - pts[i]).len();
            if !vu[j] && x < d[j] - 1e-9 && droit(pts[i], pts[j]) {
                (d[j], de[j]) = (x, i);
            }
        }
    }
    None
}

/// Ce qui manque à la voie de surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Defaut {
    Aucun,
    /// Des virages plus serrés que le rayon demandé.
    Serree,
    /// Une rampe au moins ne rejoint pas l'entrée.
    Coupee,
}

/// Voie de surface : la réunion des trajets, angles rentrants arrondis.
pub fn voie(terrain: &[V2], obstacles: &[Vec<V2>], trajets: &[Trajet]) -> (MultiPolygon<f64>, Defaut) {
    let mut aire = MultiPolygon::new(vec![]);
    let mut defaut = Defaut::Aucun;
    for t in trajets {
        let Some(c) = chemin(terrain, obstacles, t, true) else {
            defaut = Defaut::Coupee;
            continue;
        };
        if !c.roulable {
            defaut = defaut.max(Defaut::Serree);
        }
        let ligne = LineString::new(c.axe.iter().map(|p| Coord { x: p.x, y: p.y }).collect());
        aire = aire.union(&ligne.buffer_with_style(BufferStyle::new(t.demi).line_cap(LineCap::Butt).line_join(LineJoin::Round(0.25))));
    }
    if aire.0.is_empty() {
        return (aire, defaut);
    }
    let mut aire = region::erode(&region::grow(&aire, 3.0), 3.0).intersection(&anneau(terrain));
    for o in obstacles {
        aire = aire.difference(&anneau(o));
    }
    (aire, defaut)
}
