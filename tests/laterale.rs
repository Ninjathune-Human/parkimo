//! Rampe latérale : un seul module et une rampe droite à double sens le long de sa façade.

use parkimo::geom::{v2, Quad, V2};
use parkimo::model::{Layout, Site, P2};
use parkimo::ouvrage::OuvrageOut;
use serde_json::{json, Value};

fn site(v: Value, ouvrage: Value) -> Site {
    let mut v = v;
    v["ouvrage"] = json!({ "actif": true, "niveaux": 3 });
    for (k, x) in ouvrage.as_object().unwrap() {
        v["ouvrage"][k] = x.clone();
    }
    let mut s: Site = serde_json::from_value(v).unwrap();
    s.params.scene = true;
    s
}

/// Terrain plat de `l` × `h` m, sans recul.
fn a_plat(l: f64, h: f64, ouvrage: Value) -> Site {
    site(json!({ "parcel": [[0.0, 0.0], [l, 0.0], [l, h], [0.0, h]], "entries": [{ "edge": 0, "t": 0.5 }], "setbacks": [0.0, 0.0, 0.0, 0.0] }), ouvrage)
}

/// Versant à 50 % sous une route plate, au nord ; parcelle de 60 × 44 m.
fn sol(y: f64) -> f64 {
    200.0 + 0.5 * (y + 3.0).min(0.0)
}

fn versant(ouvrage: Value) -> Site {
    let (nx, ny, o) = (121usize, 91usize, [-60.0, -80.0]);
    let z: Vec<i64> = (0..nx * ny).map(|k| ((sol(o[1] + (k / nx) as f64) - 100.0) * 100.0).round() as i64).collect();
    let v = json!({
        "parcel": [[-30.0, -4.0], [30.0, -4.0], [30.0, -48.0], [-30.0, -48.0]], "entries": [{ "edge": 0, "t": 0.09 }], "setbacks": [2.0, 2.0, 2.0, 2.0],
        "relief": { "source": "LiDAR HD", "o": o, "pas": [1.0, 1.0], "nx": nx, "base": 100.0, "z": z }
    });
    site(v, ouvrage)
}

fn quad(q: &[P2; 4]) -> Quad {
    Quad(q.map(|p| v2(p[0], p[1])))
}

/// Repère du plateau : origine, sens des allées, travers.
fn repere(o: &OuvrageOut) -> impl Fn(P2) -> V2 {
    let d = o.dalle.map(|p| v2(p[0], p[1]));
    let (u, v) = ((d[1] - d[0]).norm(), (d[3] - d[0]).norm());
    move |p| { let x = v2(p[0], p[1]) - d[0]; v2(x.dot(u), x.dot(v)) }
}

fn ouvrage(l: &Layout) -> &OuvrageOut {
    l.ouvrage.as_ref().unwrap()
}

/// Sur 41 × 27 m, aucune autre rampe ne tient : la recherche automatique prend celle-là.
#[test]
fn le_plus_etroit_des_parcs_a_rampe() {
    let l = parkimo::solve(&a_plat(41.0, 27.0, json!({})));
    let o = ouvrage(&l);
    assert_eq!((o.implantation.as_str(), o.rampes.len(), o.modules), ("laterale", 1, 1), "{:?}", l.warnings);
    let r = &o.rampes[0];
    assert!(r.double_sens && r.montee && r.forme == "droite" && r.pente <= 0.18 + 1e-9);
    let p = repere(o);
    let (a, b) = (p(r.q[0]), p(r.q[2]));
    // Deux voies de 3,00 m, ce que demande la largeur réglée (3,25 m : 5,50 + 2 × 0,25) ; voie de montée à 1,50 m du bord côté module, à 13,00 m de la trajectoire dans l'allée, elle-
    // même à 2,00 m du bord de l'allée : 5,00 + 2,00 + 13,00 − 1,50 après la façade.
    let facade = o.places_cles.iter().zip(&l.stalls).filter(|(c, _)| c.starts_with("M1A")).map(|(_, s)| s.q.iter().map(|&q| p(q).y).fold(f64::MAX, f64::min)).fold(f64::MAX, f64::min);
    assert!((b.y - a.y - 6.0).abs() < 1e-3 && (a.y - facade - 18.5).abs() < 1e-3, "{a:?} {b:?} {facade}");
    // Quatre girations, dans la dalle et sans obstacle ; aucune place ne disparaît d'un niveau à l'autre.
    assert_eq!(o.girations.iter().map(|g| g.cle.as_str()).collect::<Vec<_>>(), ["GI/1/ME", "GI/1/MS", "GI/1/DS", "GI/1/DE"]);
    for g in &o.girations {
        assert!(g.conflits.is_empty(), "{} {:?}", g.cle, g.conflits);
        assert!(g.contour.iter().map(|&q| p(q)).all(|q| q.x > 0.0 && q.y > 0.0 && q.x < o.longueur && q.y < o.largeur));
        assert!(!l.stalls.iter().any(|s| g.contour.iter().any(|&q| quad(&s.q).shrink(0.03).contains(v2(q[0], q[1])))), "{}", g.cle);
    }
    assert!(o.places_niveau == o.places_rdc && o.places_niveau == o.places_dernier && l.metrics.stalls == 3 * o.places_niveau);
    // On circule à droite : on monte par la voie côté module, on descend par l'autre.
    let au_pied = |cle: &str, fin: bool| { let g = o.girations.iter().find(|g| g.cle == cle).unwrap(); p(g.axe[if fin { g.axe.len() - 1 } else { 0 }]) };
    assert!(au_pied("GI/1/ME", true).y < (a.y + b.y) / 2.0 && au_pied("GI/1/DS", false).y > (a.y + b.y) / 2.0);
    // En face de la rampe, sur l'axe, le parcours de la montée arrive au pied et celui de la descente en part.
    assert!((au_pied("GI/1/ME", true).x - a.x).abs() < 0.01 && (au_pied("GI/1/DS", false).x - a.x).abs() < 0.01);
}

/// En 3D, une rampe entre deux niveaux, et un garde-corps au bord de sa trémie.
#[test]
fn la_rampe_en_3d() {
    let l = parkimo::solve(&a_plat(41.0, 27.0, json!({})));
    let (o, v) = (ouvrage(&l), l.scene.as_ref().unwrap());
    let h = o.hauteur_etage;
    assert_eq!(v.rampes.iter().map(|r| (r.niveau, r.axe[0][2], r.axe[r.axe.len() - 1][2], r.largeur)).collect::<Vec<_>>(), [(0, 0.0, h, 6.0), (1, h, 2.0 * h, 6.0)]);
    let r = quad(&o.rampes[0].q);
    let pres = |k: u32| v.volumes.iter().filter(|x| x.niveau == k && (x.z1 - x.z0 - 1.1).abs() < 0.01 && x.anneaux[0].iter().all(|c| r.shrink(-0.15).contains(v2(c[0], c[1])))).count();
    assert!(pres(0) == 0 && pres(1) >= 1 && pres(2) >= 1, "{} {} {}", pres(0), pres(1), pres(2));
}

/// Sur un versant, la rampe est du côté de la route et la passerelle arrive au bout d'une allée transversale, sans
/// supprimer de place. Plus étroit que des demi-niveaux, le parc demande moins de mur et de vide.
#[test]
fn sur_un_versant() {
    let l = parkimo::solve(&versant(json!({ "implantation": "laterale" })));
    let o = ouvrage(&l);
    let a = o.arrivee.as_ref().unwrap();
    let milieu = |r: &[P2]| r.iter().map(|q| q[1]).sum::<f64>() / r.len() as f64;
    assert!(milieu(&o.rampes[0].q) > milieu(&o.dalle) && a.retirees.is_empty(), "{:?}", a.retirees);
    let p = repere(o);
    let fin = p([a.axe[a.axe.len() - 1][0], a.axe[a.axe.len() - 1][1]]);
    let mut x = o.allees.iter().zip(&o.allees_cles).filter(|(_, c)| c.starts_with("AL/X")).map(|(q, _)| (p(q[0]).x, p(q[2]).x));
    assert!(x.any(|(u0, u1)| fin.x - 2.75 > u0 - 0.01 && fin.x + 2.75 < u1 + 0.01), "{fin:?}");
    let autre = parkimo::solve(&versant(json!({ "implantation": "demi" })));
    let b = ouvrage(&autre).arrivee.as_ref().unwrap();
    assert!(a.amont + a.aval < b.amont + b.aval - 2.0 && o.surface < ouvrage(&autre).surface, "{} {} / {} {}", a.amont, a.aval, b.amont, b.aval);
    // Inversée, la rampe passe à l'aval.
    let c = parkimo::solve(&versant(json!({ "implantation": "laterale", "inverse": true })));
    assert!(milieu(&ouvrage(&c).rampes[0].q) < milieu(&ouvrage(&c).dalle));
}

/// En automatique, les rampes se comparent une fois posées : jamais moins de places que les demi-niveaux ou la rampe
/// latérale demandés, à pose comparable.
#[test]
fn le_choix_automatique_compare_les_parcs_poses() {
    let l = parkimo::solve(&versant(json!({})));
    let [demi, laterale] = ["demi", "laterale"].map(|i| parkimo::solve(&versant(json!({ "implantation": i }))));
    assert!(l.metrics.stalls >= demi.metrics.stalls.min(laterale.metrics.stalls));
    assert!([&demi, &laterale].iter().any(|x| ouvrage(x).dalle == ouvrage(&l).dalle), "{} : {} places, demi {}, latérale {}", ouvrage(&l).implantation, l.metrics.stalls, demi.metrics.stalls, laterale.metrics.stalls);
}
