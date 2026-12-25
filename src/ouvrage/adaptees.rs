//! Places adaptées et places de recharge d'un parc en ouvrage : les mêmes à chaque niveau, au plus
//! près des ascenseurs (à défaut, des escaliers ou de l'accès).
//!
//! Les poteaux tiennent la trame : une place adaptée ne redistribue pas la rangée comme dans un parc
//! de surface (`finish::place_pmr`), elle prend la place de places entières entre deux files. Deux
//! places de 3,30 m et leur passage commun occupent ainsi trois places de 2,50 m.

use super::plateau::{Implantation, PlaceLoc, Plan};
use crate::geom::{v2, V2};
use crate::layout::{KIND_IRVE, KIND_PMR, KIND_PMR_IRVE, KIND_STD};
use crate::model::Params;

/// Usage de chaque place du plateau : genre (`KIND_…`) et borne installée.
pub type Usages = Vec<(u8, bool)>;

/// Nombre exigé : la part arrondie à l'unité supérieure, une au moins.
pub fn exige(total: usize, part: f64) -> usize {
    if part <= 0.0 || total == 0 {
        0
    } else {
        (total as f64 * part - 1e-9).ceil().max(1.0) as usize
    }
}

/// Bornes installées exigées, parmi les places pré-équipées.
pub fn bornes(total: usize, p: &Params) -> usize {
    let irve = exige(total, p.irve_ratio);
    if irve > 0 && p.irve_equip_ratio > 0.0 {
        ((total as f64 * p.irve_equip_ratio + 1e-9).floor() as usize).clamp(1, irve)
    } else {
        0
    }
}

fn boite(q: &[V2; 4]) -> (V2, V2) {
    let (mut a, mut b) = (q[0], q[0]);
    for p in q {
        a = v2(a.x.min(p.x), a.y.min(p.y));
        b = v2(b.x.max(p.x), b.y.max(p.y));
    }
    (a, b)
}

/// `m` places voisines d'une même rangée, de gauche à droite, sans poteau entre leurs deux bouts.
fn suites(plan: &Plan, genres: &Usages, m: usize, sauf: &[String]) -> Vec<Vec<usize>> {
    let mut rangees: Vec<(i64, i64, f64, usize)> = plan
        .places
        .iter()
        .enumerate()
        .filter(|(i, pl)| genres[*i].0 == KIND_STD && !pl.rive && !sauf.contains(&pl.cle) && (pl.q[1].x - pl.q[0].x).abs() > (pl.q[1].y - pl.q[0].y).abs())
        .map(|(i, pl)| {
            let (a, b) = boite(&pl.q);
            ((a.y * 100.0).round() as i64, (b.y * 100.0).round() as i64, a.x, i)
        })
        .collect();
    rangees.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
    rangees
        .windows(m)
        .filter(|s| {
            let voisines = s.windows(2).all(|d| (d[0].0, d[0].1) == (d[1].0, d[1].1) && (boite(&plan.places[d[0].3].q).1.x - d[1].2).abs() < 0.02);
            let ((a, _), (_, b)) = (boite(&plan.places[s[0].3].q), boite(&plan.places[s[m - 1].3].q));
            voisines && !(plan.recoupements.0 && plan.recoupements.1.iter().any(|&u| u > a.x + 0.10 && u < b.x - 0.10)) && !plan.poteaux.iter().any(|po| po.c.x > a.x + 0.10 && po.c.x < b.x - 0.10 && po.c.y > a.y - 0.40 && po.c.y < b.y + 0.40)
        })
        .map(|s| s.iter().map(|x| x.3).collect())
        .collect()
}

/// Pose les places adaptées puis marque les places de recharge ; rend l'usage de chaque place.
/// `en_plus` : places propres à certains niveaux ; `sauf` : clés des places absentes d'un niveau.
pub fn placer(plan: &mut Plan, p: &Params, niveaux: usize, en_plus: usize, sauf: &[String], acces: V2) -> Usages {
    let mut usages: Usages = vec![(KIND_STD, false); plan.places.len()];
    let portes = |ascenseurs: bool| plan.noyaux.iter().filter(|n| n.ascenseur == ascenseurs && !n.liaison).map(|n| n.porte).collect::<Vec<_>>();
    let cibles = [portes(true), portes(false), vec![acces]].into_iter().find(|c| !c.is_empty()).unwrap_or_default();
    let loin = |q: &[V2; 4]| {
        let c = (q[0] + q[1]) * 0.5;
        cibles.iter().map(|t| (*t - c).len()).fold(f64::INFINITY, f64::min)
    };
    let total = |plan: &Plan| plan.places.len() * niveaux + en_plus;
    let par_niveau = |n: usize| n.div_ceil(niveaux.max(1));

    // Plateaux inclinés : leur pente dépasse les 2 % admis sous une place adaptée.
    let mut posees = 0;
    while plan.implantation != Some(Implantation::Inclines) {
        let manque = par_niveau(exige(total(plan), p.pmr_ratio)).saturating_sub(posees);
        if manque == 0 {
            break;
        }
        // Par deux avec un passage commun, sinon une par une.
        let choix = [2, 1].into_iter().filter(|&k| k <= manque.max(1)).find_map(|k| {
            let m = (k as f64 * p.pmr_w / p.stall_w - 1e-9).ceil().max(1.0) as usize;
            let s = suites(plan, &usages, m, sauf).into_iter().min_by(|a, b| {
                let d = |s: &[usize]| s.iter().map(|&i| loin(&plan.places[i].q)).fold(f64::INFINITY, f64::min);
                d(a).total_cmp(&d(b))
            })?;
            Some((k, s))
        });
        let Some((k, s)) = choix else { break };
        let ((a, _), (_, b)) = (boite(&plan.places[s[0]].q), boite(&plan.places[s[s.len() - 1]].q));
        let (gauche, droite) = (loin(&plan.places[s[0]].q), loin(&plan.places[s[s.len() - 1]].q));
        let modele = plan.places[s[0]].clone();
        let milieu = (boite(&modele.q).0.x + boite(&modele.q).1.x) / 2.0;
        let place = |x: f64, n: usize| PlaceLoc { q: modele.q.map(|c| v2(if c.x < milieu { x } else { x + p.pmr_w }, c.y)), cle: format!("{}-PMR{n}", modele.cle), rive: false };
        let neuves = match k {
            2 => vec![place(a.x, 1), place(b.x - p.pmr_w, 2)],
            _ if gauche <= droite => vec![place(a.x, 1)],
            _ => vec![place(b.x - p.pmr_w, 1)],
        };
        let mut s = s;
        s.sort_unstable();
        for &i in s.iter().rev() {
            plan.places.remove(i);
            usages.remove(i);
        }
        for (n, pl) in neuves.into_iter().enumerate() {
            plan.places.insert(s[0] + n, pl);
            usages.insert(s[0] + n, (KIND_PMR, false));
        }
        posees += k;
    }

    // Recharge : une place adaptée d'abord, puis les places les plus proches.
    let n = total(plan);
    let (irve, equipees) = (par_niveau(exige(n, p.irve_ratio)), par_niveau(bornes(n, p)));
    let mut ordre: Vec<usize> = (0..plan.places.len()).filter(|&i| !sauf.contains(&plan.places[i].cle)).collect();
    ordre.sort_by(|&i, &j| loin(&plan.places[i].q).total_cmp(&loin(&plan.places[j].q)));
    let adaptees = exige(irve, 0.02).min(posees);
    let choisies: Vec<usize> = ordre.iter().copied().filter(|&i| usages[i].0 == KIND_PMR).take(adaptees).chain(ordre.iter().copied().filter(|&i| usages[i].0 == KIND_STD)).take(irve).collect();
    for (rang, i) in choisies.into_iter().enumerate() {
        usages[i] = (if usages[i].0 == KIND_PMR { KIND_PMR_IRVE } else { KIND_IRVE }, rang < equipees);
    }
    usages
}
