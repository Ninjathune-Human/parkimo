//! Parc en pente : le plan à ses altitudes, niveau bas sur des calques au suffixe `_BAS`, et une
//! coupe par portique, à l'échelle, à droite du plan.

use super::{place, Fill, Writer};
use crate::model::{Layout, P2};
use crate::pente::{esquisse, Nature, PenteOut};

fn vers(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

pub fn plan(w: &mut Writer, lay: &Layout, o: &PenteOut) {
    w.ring("PRJ_VOIRIE", &o.elargissement);
    let [a, b, _, d] = o.niveaux[0].dalle;
    for (k, n) in o.niveaux.iter().enumerate() {
        let bas = k > 0;
        let suffixe = if bas { "_BAS" } else { "" };
        // Le plateau est un plan incliné : altitude d'un point d'après ses coins.
        let [z0, zu, _, zv] = n.altitudes;
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [d[0] - a[0], d[1] - a[1]]);
        let part = |p: P2, e: [f64; 2]| ((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / (e[0] * e[0] + e[1] * e[1]);
        let z = |p: P2| z0 + (zu - z0) * part(p, u) + (zv - z0) * part(p, v) * v[0].hypot(v[1]) / n.largeur;
        let mut poser = |calque: &str, q: &[P2; 4]| {
            let pts = w.map(q);
            w.lwpoly_z(&format!("{calque}{suffixe}"), &pts, true, Some(z(vers(q[0], q[2], 0.5))));
        };
        poser("STR_DALLE", &n.dalle);
        for q in &n.voies {
            poser("PRJ_VOIRIE", q);
        }
        for s in &lay.stalls[n.places[0]..n.places[1]] {
            poser(place(s), &s.q);
        }
    }
    if let Some(q) = &o.transfert {
        w.ring("PRJ_PLACES_PMR", q);
    }

    // Mur sous la route, poteaux carrés dans l'axe du parc, files de portiques numérotées.
    let (l, large) = ((b[0] - a[0]).hypot(b[1] - a[1]), (d[0] - a[0]).hypot(d[1] - a[1]));
    let (u, v) = ([(b[0] - a[0]) / l, (b[1] - a[1]) / l], [(d[0] - a[0]) / large, (d[1] - a[1]) / large]);
    let decale = |p: P2, s: f64, d: f64| [p[0] + u[0] * s + v[0] * d, p[1] + u[1] * s + v[1] * d];
    w.ring("STR_MUR", &[a, b, decale(b, 0.0, -esquisse::MUR), decale(a, 0.0, -esquisse::MUR)]);
    let m = esquisse::POTEAU / 2.0;
    for q in &o.poteaux {
        let carre = [[-m, -m], [m, -m], [m, m], [-m, m]].map(|[s, d]| decale(q.p, s, d));
        w.area("STR_POTEAUX", &vec![carre.to_vec()], Some(&Fill::Solid));
    }
    for (i, c) in o.coupes.iter().enumerate() {
        w.file(c.trait_[1], c.trait_[0], &(i + 1).to_string());
    }

    if let Some(r) = &o.rampe {
        w.ring("PRJ_RAMPES", &r.contour);
        w.axe_flechi("PRJ_RAMPES", &r.axe, &format!("Descente {:.0} %", 100.0 * r.pente));
    }
    if let Some([a, b, c, d]) = o.escalier {
        w.ring("PRJ_NOYAUX", &[a, b, c, d]);
        for i in 1..14 {
            let t = i as f64 / 14.0;
            let marche = w.map(&[vers(a, d, t), vers(b, c, t)]);
            w.lwpoly("PRJ_NOYAUX", &marche, false);
        }
    }
}

/// Coupes rangées par quatre à droite de ce qui est déjà dessiné ; dans une rangée, les altitudes
/// sont à la même hauteur.
pub fn coupes(w: &mut Writer, o: &PenteOut) {
    const PAR_RANGEE: usize = 4;
    const H: f64 = 0.3;
    let borne = |k: usize, f: fn(f64, f64) -> f64| o.coupes.iter().map(|c| c.cadre[k]).reduce(f).unwrap_or(0.0);
    let (d0, z0) = (borne(0, f64::min), borne(1, f64::min));
    let (pas_x, pas_y) = (borne(2, f64::max) - d0 + 8.0, borne(3, f64::max) - z0 + 8.0);
    let (x0, y0) = (w.hi.0 + 20.0, w.hi.1 - pas_y);
    for (i, c) in o.coupes.iter().enumerate() {
        let (x, y) = (x0 + pas_x * (i % PAR_RANGEE) as f64 - d0, y0 - pas_y * (i / PAR_RANGEE) as f64 - z0);
        let en_place = |p: &P2| (x + p[0], y + p[1]);
        for t in &c.dessin {
            let pts: Vec<(f64, f64)> = t.p.iter().map(en_place).collect();
            let calque = match t.c {
                Nature::Terre | Nature::Remblai => "COU_TERRAIN",
                Nature::Naturel => "COU_NATUREL",
                Nature::Voiture => "HAB_VEHICULES",
                Nature::Cote | Nature::Limite => "COU_COTES",
                _ => "COU_OUVRAGE",
            };
            if matches!(t.c, Nature::Dalle | Nature::Beton) {
                w.hatch(calque, std::slice::from_ref(&pts), &Fill::Solid);
            }
            w.lwpoly(calque, &pts, t.f);
        }
        for t in &c.textes {
            let (x, y) = en_place(&t.p);
            w.text_aligne("COU_COTES", x, y, H, &t.t, 1 - t.a, if t.v { 90.0 } else { 0.0 });
        }
        w.text("COU_COTES", x + c.cadre[0], y + z0 - 1.5, 2.0 * H, &format!("Coupe au portique {}, façade de {} m", i + 1, format!("{:.1}", c.facade).replace('.', ",")), false);
    }
}
