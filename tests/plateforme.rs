//! Plate-forme d'un parc en structure : calage, terre à déplacer et à retenir, écart avec la voie, exports.

use parkimo::conformite::Statut;
use parkimo::model::{Layout, Site};
use parkimo::ouvrage::plateforme::{Calage, PlateformeOut};
use parkimo::ouvrage::{bim, EmpriseIn, Ouvrage};
use parkimo::projet::Projet;
use parkimo::relief::Relief;
use serde_json::json;

/// Parcelle de 100 × 60 m sur un versant à 10 % montant vers le nord : 110 m en y = 0, 116 m en y = 60.
/// Voie en bas, à y < 0 ; dalle de 60 × 33 m à 10 m de l'entrée.
fn plan(calage: Calage, cote: f64, sens: f64) -> (Layout, PlateformeOut) {
    let mut s: Site = serde_json::from_slice(&std::fs::read("scenarios/rect.json").unwrap()).unwrap();
    s.parcel = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 60.0], [0.0, 60.0]];
    s.setbacks = vec![3.0; 4];
    s.entries.truncate(1);
    (s.entries[0].edge, s.entries[0].t) = (0, 0.5);
    if sens < 0.0 {
        s.parcel.reverse(); // sens horaire : la voie reste dehors
        (s.entries[0].edge, s.entries[0].t) = (2, 0.5);
    }
    let nx = 121;
    let z = (0..nx * 81).map(|k| (1000.0 + 10.0 * ((k / nx) as f64 - 10.0)) as i32).collect();
    s.relief = Some(Relief { source: "LiDAR HD".into(), o: [-10.0, -10.0], pas: [1.0, 1.0], nx, base: 100.0, z });
    let emprise = Some(EmpriseIn { cx: 50.0, cy: 26.5, w: 60.0, h: 33.0, rot: 0.0, fixe: [0.0, 0.0] });
    s.ouvrage = Some(Ouvrage { actif: true, niveaux: 2, calage, cote, emprise, ..Default::default() });
    let lay = parkimo::solve(&s);
    let o = lay.ouvrage.clone().unwrap_or_else(|| panic!("{:?}", lay.warnings));
    let p = o.plateforme.clone().unwrap();
    assert_eq!(o.cote, p.cote);
    (lay, p)
}

#[test]
fn equilibree() {
    for sens in [1.0, -1.0] {
        let (_, p) = plan(Calage::Equilibree, 0.0, sens);
        // Prisme de 30 m × 3 m sur 100 m de long, de part et d'autre de 113 m.
        assert!((p.cote - 113.0).abs() < 0.06, "{}", p.cote);
        assert!((p.deblai - 4500.0).abs() < 100.0 && (p.deblai - p.remblai).abs() < 60.0, "{} {}", p.deblai, p.remblai);
        assert!((p.amont - 3.0).abs() < 0.1 && (p.aval - 3.0).abs() < 0.1);
        // Voie : médiane entre 1 et 4 m devant l'entrée, plus bas que le bord.
        assert!((p.entrees[0].voie - 109.8).abs() < 0.11, "{}", p.entrees[0].voie);
        assert!((p.entrees[0].ecart - 3.2).abs() < 0.15);
    }
}

#[test]
fn au_niveau_de_la_voie_ou_imposee() {
    let (lay, p) = plan(Calage::Entree, 0.0, 1.0);
    assert!((p.cote - p.entrees[0].voie).abs() < 0.006 && p.remblai == 0.0 && p.aval == 0.0);
    let raccord = |l: &Layout| l.constats.iter().find(|c| c.code == "nf.acces.raccord").cloned().unwrap();
    assert_eq!(raccord(&lay).statut, Statut::Conforme);

    let (lay, p) = plan(Calage::Imposee, 118.0, 1.0);
    assert!(p.cote == 118.0 && p.deblai == 0.0 && (p.remblai - 30000.0).abs() < 400.0 && (p.aval - 8.0).abs() < 0.01);
    // Jusqu'à l'ouvrage, à 10 m environ : 4 m à 5 %, le reste à 18 %.
    let d = lay.ouvrage.as_ref().unwrap().dalle.iter().map(|q| q[1]).fold(f64::MAX, f64::min);
    assert!((9.0..12.0).contains(&d) && (p.entrees[0].rattrapable - (0.2 + 0.18 * (d - 4.0))).abs() < 0.002, "{d} {}", p.entrees[0].rattrapable);
    let c = raccord(&lay);
    assert!(c.statut == Statut::Info && c.detail.contains("au-dessus"));
    let m = bim::modele(&lay, "g", 2.5, 5.0, 6.0).unwrap();
    assert_eq!(m.cote, 118.0);
}

/// La cote s'inscrit sur la plate-forme, hors de la dalle.
#[test]
fn repere_hors_de_la_dalle() {
    let (lay, p) = plan(Calage::Equilibree, 0.0, 1.0);
    let d = lay.ouvrage.unwrap().dalle;
    let (x, y) = (d.iter().map(|q| q[0]), d.iter().map(|q| q[1]));
    let dedans = |v: f64, l: &mut dyn Iterator<Item = f64>| {
        let l: Vec<f64> = l.collect();
        v > l.iter().copied().fold(f64::MAX, f64::min) && v < l.iter().copied().fold(f64::MIN, f64::max)
    };
    let [a, b] = p.repere;
    assert!((0.0..100.0).contains(&a) && (0.0..60.0).contains(&b));
    assert!(!(dedans(a, &mut x.into_iter()) && dedans(b, &mut y.into_iter())), "{a} {b}");
}

/// Un projet d'avant le calage garde la cote qui y avait été saisie.
#[test]
fn anciens_projets() {
    let calage = |params: serde_json::Value| {
        let p = Projet::lire(json!({ "site": { "parcel": [[0, 0], [60, 0], [60, 40], [0, 40]] }, "params": params })).unwrap();
        p.entree_moteur()["ouvrage"]["calage"].clone()
    };
    assert_eq!(calage(json!({ "silo": true, "silo_cote": 42 })), "imposee");
    assert_eq!(calage(json!({ "silo": true, "silo_cote": 0 })), "equilibree");
    assert_eq!(calage(json!({ "silo": true, "silo_cote": 42, "silo_calage": "entree" })), "entree");
}
