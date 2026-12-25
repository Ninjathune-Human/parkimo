//! Plate-forme : calage, pente d'un parc de surface, terre à déplacer et à retenir, écart avec la voie, exports.

use parkimo::conformite::Statut;
use parkimo::model::{Layout, Site};
use parkimo::ouvrage::{bim, EmpriseIn, Ouvrage};
use parkimo::plateforme::{Calage, Plateforme, PlateformeOut, Sens};
use parkimo::projet::Projet;
use parkimo::relief::Relief;
use serde_json::json;

/// Parcelle de 100 × 60 m sur un versant à 10 % montant vers le nord : 110 m en y = 0, 116 m en y = 60 ; voie en bas.
fn versant(plateforme: Plateforme) -> Site {
    let mut s: Site = serde_json::from_slice(&std::fs::read("scenarios/rect.json").unwrap()).unwrap();
    s.parcel = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 60.0], [0.0, 60.0]];
    s.setbacks = vec![3.0; 4];
    s.entries.truncate(1);
    (s.entries[0].edge, s.entries[0].t) = (0, 0.5);
    let nx = 121;
    let z = (0..nx * 81).map(|k| (1000.0 + 10.0 * ((k / nx) as f64 - 10.0)) as i32).collect();
    s.relief = Some(Relief { source: "LiDAR HD".into(), o: [-10.0, -10.0], pas: [1.0, 1.0], nx, base: 100.0, z });
    s.plateforme = plateforme;
    s
}

/// Dalle de 60 × 33 m à 10 m de l'entrée ; `sens` négatif : parcelle décrite dans l'autre sens.
fn plan(calage: Calage, cote: f64, sens: f64) -> (Layout, PlateformeOut) {
    let mut s = versant(Plateforme { calage, cote, ..Default::default() });
    if sens < 0.0 {
        s.parcel.reverse(); // sens horaire : la voie reste dehors
        (s.entries[0].edge, s.entries[0].t) = (2, 0.5);
    }
    let emprise = Some(EmpriseIn { cx: 50.0, cy: 26.5, w: 60.0, h: 33.0, rot: 0.0, fixe: [0.0, 0.0] });
    s.ouvrage = Some(Ouvrage { actif: true, niveaux: 2, emprise, ..Default::default() });
    let lay = parkimo::solve(&s);
    let p = lay.plateforme.clone().unwrap();
    assert_eq!((lay.ouvrage.as_ref().unwrap().cote, p.pente), (p.cote, 0.0));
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

/// Parc de surface : le sol est plan, sa pente descend avec le terrain et la terre s'équilibre quand même.
#[test]
fn pente_d_un_parc_de_surface() {
    let surface = |g: Plateforme| {
        let lay = parkimo::solve(&versant(g));
        let p = lay.plateforme.clone().unwrap();
        (lay, p)
    };
    // Terrain à 10 % : 2 % d'office, vers le haut du versant.
    let (lay, p) = surface(Plateforme::default());
    assert!((p.pente - 0.02).abs() < 1e-6 && p.montee[0].abs() < 1e-6 && (p.montee[1] - 0.02).abs() < 1e-6, "{p:?}");
    assert!((p.haut - p.bas - 1.2).abs() < 0.01 && (p.cote - 113.0).abs() < 0.12);
    assert!((p.deblai - p.remblai).abs() < 0.03 * p.deblai);
    // Le versant garde 8 % sur le sol fini : 2,40 m de part et d'autre du milieu, et des prismes de 3 600 m³.
    assert!((p.amont - 2.4).abs() < 0.1 && (p.aval - 2.4).abs() < 0.1 && (p.deblai - 3600.0).abs() < 100.0, "{p:?}");
    assert!(!lay.constats.iter().any(|c| c.code.contains("pente") && c.statut == Statut::Ecart));

    // Plate : sans pente, et l'écoulement des eaux est à justifier.
    let (lay, p) = surface(Plateforme { pente: Some(0.0), ..Default::default() });
    assert!(p.pente == 0.0 && p.bas == p.haut);
    assert_eq!(lay.constats.iter().find(|c| c.code == "nf.pente.ecoulement").unwrap().statut, Statut::Info);

    // 6 % : trop dans l'axe des places dès que la pente y passe ; en travers des rangées, l'autre direction.
    let (lay, p) = surface(Plateforme { pente: Some(0.06), sens: Sens::Rangees, ..Default::default() });
    let (_, q) = surface(Plateforme { pente: Some(0.06), sens: Sens::Travers, ..Default::default() });
    assert!((p.montee[0] * q.montee[0] + p.montee[1] * q.montee[1]).abs() < 1e-9 && p.montee[1] >= -1e-9 && q.montee[1] >= -1e-9);
    assert!(!lay.pentes.as_ref().unwrap().hors.is_empty());

    // Entrée et cote imposée : la cote vaut au milieu, la voie est rejointe à l'entrée.
    let (_, p) = surface(Plateforme { calage: Calage::Entree, ..Default::default() });
    assert!(p.entrees[0].ecart.abs() < 0.006 && p.cote > p.entrees[0].voie + 0.5);
    let (_, p) = surface(Plateforme { calage: Calage::Imposee, cote: 111.5, ..Default::default() });
    assert!(p.cote == 111.5 && (p.repere[0] - 50.0).abs() < 1.5 && (p.repere[1] - 30.0).abs() < 1.5);
}

/// Un projet d'avant garde la cote qui y avait été saisie, sous son nouveau nom.
#[test]
fn anciens_projets() {
    let entree = |params: serde_json::Value| Projet::lire(json!({ "site": { "parcel": [[0, 0], [60, 0], [60, 40], [0, 40]] }, "params": params })).unwrap().entree_moteur()["plateforme"].clone();
    let calage = |params| entree(params)["calage"].clone();
    assert_eq!(entree(json!({ "silo": true, "silo_cote": 42 })), json!({ "calage": "imposee", "cote": 42.0, "cotes": [null, null], "niveaux": 1, "rampe": 0.18, "acces": true, "pente": null, "sens": "terrain" }));
    assert_eq!(calage(json!({ "silo": true, "silo_cote": 0 })), "equilibree");
    assert_eq!(calage(json!({ "silo": true, "silo_cote": 42, "silo_calage": "entree" })), "entree");
    assert_eq!(entree(json!({ "pf_pente": 1.5 }))["pente"], 0.015);
    let e = entree(json!({ "pf_niveaux": 2, "pf_cote2": 38.5, "pf_rampe": 15 }));
    assert_eq!((&e["niveaux"], &e["cotes"], &e["rampe"]), (&json!(2), &json!([38.5, null]), &json!(0.15)));
}
