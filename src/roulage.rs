//! Ce qu'une voiture atteint en marche avant depuis les entrées. Avec des murs, une voie large au
//! bout d'une rampe ne suffit pas : il faut aussi pouvoir tourner autour du mur. Le trajet inverse
//! sert à sortir : une place atteinte est aussi quittée.

use crate::finish::Grille;
use crate::geom::{v2, Quad, V2};
use crate::giration::vehicle::Vehicle;
use crate::layout::Stall;
use std::f64::consts::TAU;

/// Grille des obstacles (m), des positions (en cases de la première) et des caps.
const PAS: f64 = 0.25;
const SAUT: usize = 2;
const CAPS: usize = 32;
/// Rayon suivi par l'essieu arrière : le plus petit de la voiture de référence, et un peu d'aisance (m).
const AISANCE: f64 = 0.7;
/// Écart entre le milieu de la voiture et le point d'accès d'une place, au plus (m).
const DEVANT: f64 = 2.2;

/// Places devant lesquelles passe une voiture entrée par `entries`. `drive` : anneaux (pair-impair)
/// de la zone circulable ; `obstacles` : ce qui l'encombre. `etroit` : des voies à sens unique, où la
/// voiture tourne en débordant sur les bordures ; seuls leur largeur et leurs raccords comptent alors.
pub fn desservies(stalls: &[Stall], drive: &[Vec<V2>], entries: &[Quad], obstacles: &[Quad], etroit: bool) -> Vec<bool> {
    // La voiture arrive de la voie.
    let axes: Vec<(V2, V2)> = entries.iter().map(|q| ((q.0[0] + q.0[1]) * 0.5, (q.0[3] - q.0[0]).norm())).collect();
    let dehors: Vec<Quad> = entries.iter().zip(&axes).map(|(q, (_, n))| Quad([q.0[0] - *n * 6.0, q.0[1] - *n * 6.0, q.0[1] + *n * 0.5, q.0[0] + *n * 0.5])).collect();
    let Some(mut s) = Grille::new(drive, &dehors, PAS) else { return vec![true; stalls.len()] };
    dehors.iter().chain(entries).for_each(|q| s.remplir(q, 1));
    obstacles.iter().for_each(|q| s.remplir(q, 0));

    // Cases où un disque de la largeur de la voiture passe.
    let v = Vehicle::peugeot_3008();
    let (rayon, r) = (v.width / 2.0 / PAS, (v.width / 2.0 / PAS).ceil() as i64);
    let disque: Vec<(i64, i64)> = (-r..=r).flat_map(|i| (-r..=r).map(move |j| (i, j))).filter(|&(i, j)| (i as f64).hypot(j as f64) <= rayon + 0.5).collect();
    let (nx, ny) = (s.nx as i64, s.ny as i64);
    let vide = |i: i64, j: i64| i < 0 || j < 0 || i >= nx || j >= ny || s.g[(j * nx + i) as usize] == 0;
    let mut passe = vec![true; s.g.len()];
    for j in 0..ny {
        for i in 0..nx {
            if !vide(i, j) {
                continue;
            }
            passe[(j * nx + i) as usize] = false;
            // Seul le bord des obstacles s'épaissit.
            if [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|(a, b)| vide(i + a, j + b)) {
                continue;
            }
            for (a, b) in &disque {
                let (a, b) = (i + a, j + b);
                if a >= 0 && b >= 0 && a < nx && b < ny {
                    passe[(b * nx + a) as usize] = false;
                }
            }
        }
    }
    let points = [0.0, 0.45, 0.9, 1.25].map(|k| k * v.wheelbase);
    let libre = |p: V2, u: V2| points[..if etroit { 1 } else { 4 }].iter().all(|&x| s.rang(p + u * x).is_some_and(|k| passe[k]));

    // De proche en proche : tout droit, ou roues tournées d'un côté ou de l'autre.
    let rayon = if etroit { 1.0 } else { v.min_radius() + AISANCE };
    let angle = TAU / CAPS as f64;
    let caps: Vec<V2> = (0..CAPS).map(|c| v2((angle * c as f64).cos(), (angle * c as f64).sin())).collect();
    let (lx, ly) = (s.nx.div_ceil(SAUT), s.ny.div_ceil(SAUT));
    let mut vus = vec![false; lx * ly * CAPS];
    let mut passages = vec![false; lx * ly];
    let mut pile: Vec<(V2, f64)> = Vec::new();
    let case = |p: V2| s.rang(p).map(|k| (k / s.nx / SAUT) * lx + (k % s.nx) / SAUT);
    let mut poser = |p: V2, a: f64, pile: &mut Vec<(V2, f64)>, passages: &mut Vec<bool>| {
        let c = (a / angle).round().rem_euclid(CAPS as f64) as usize;
        let Some(k) = case(p) else { return };
        if vus[k * CAPS + c] || !libre(p, v2(a.cos(), a.sin())) {
            return;
        }
        vus[k * CAPS + c] = true;
        if let Some(m) = case(p + caps[c] * (v.wheelbase / 2.0)) {
            passages[m] = true;
        }
        pile.push((p, a));
    };
    for (p, n) in &axes {
        for y in [0.0, -1.3] {
            poser(*p - *n * 4.0 + n.left() * y, n.y.atan2(n.x), &mut pile, &mut passages);
        }
    }
    while let Some((p, a)) = pile.pop() {
        for virage in [0.0, 1.0, -1.0] {
            let b = a + virage * angle;
            let m = a + virage * angle / 2.0;
            let corde = if virage == 0.0 { rayon * angle } else { 2.0 * rayon * (angle / 2.0).sin() };
            poser(p + v2(m.cos(), m.sin()) * corde, b, &mut pile, &mut passages);
        }
    }

    let portee = (DEVANT / (PAS * SAUT as f64)).ceil() as i64;
    let centre = |i: i64, j: i64| s.centre(i as usize * SAUT, j as usize * SAUT) + v2(PAS / 2.0, PAS / 2.0);
    stalls
        .iter()
        .map(|t| {
            let p = t.access_point(3.0);
            let Some(k) = s.rang(p) else { return false };
            let (i, j) = ((k % s.nx / SAUT) as i64, (k / s.nx / SAUT) as i64);
            (j - portee..=j + portee).any(|b| (i - portee..=i + portee).any(|a| a >= 0 && b >= 0 && a < lx as i64 && b < ly as i64 && passages[b as usize * lx + a as usize] && (centre(a, b) - p).len() < DEVANT))
        })
        .collect()
}
