//! Relief : altitudes, courbes de niveau, pente des places sur le terrain naturel.

use parkimo::conformite::{controler, Constat, Statut};
use parkimo::model::{Layout, Site, StallOut};
use parkimo::relief::{courbes, pentes, Relief};
use serde_json::{json, Value};

/// Terrain défini par une fonction, nœuds tous les mètres sur `[0, l] × [0, h]`, base à 100 m.
fn terrain(l: usize, h: usize, z: impl Fn(f64, f64) -> f64) -> Relief {
    let nx = l + 1;
    let cm = (0..nx * (h + 1)).map(|k| (z((k % nx) as f64, (k / nx) as f64) * 100.0).round() as i32);
    Relief { source: "LiDAR HD".into(), o: [0.0, 0.0], pas: [1.0, 1.0], nx, base: 100.0, z: cm.collect() }
}

/// Place de 2,50 × 5,00 m, premier coin en `p`, axe à `deg` degrés de l'est.
fn place(p: [f64; 2], deg: f64, k: u8) -> StallOut {
    let (s, c) = deg.to_radians().sin_cos();
    let pt = |u: f64, v: f64| [p[0] + u * s + v * c, p[1] - u * c + v * s];
    StallOut { q: [pt(0.0, 0.0), pt(2.5, 0.0), pt(2.5, 5.0), pt(0.0, 5.0)], k, e: false }
}

/// Plan réduit à ses places sur une parcelle de 36 × 36 m, et ses constats.
fn plan(relief: Relief, places: Vec<StallOut>, params: Value) -> (Layout, Vec<Constat>) {
    let mut site: Site = serde_json::from_value(json!({ "parcel": [[2, 2], [38, 2], [38, 38], [2, 38]], "params": params })).unwrap();
    site.relief = Some(relief);
    let mut lay = Layout { stalls: places, ..Default::default() };
    lay.metrics.stalls = lay.stalls.len();
    lay.pentes = pentes(&site, &lay);
    let constats = controler(&site, &lay);
    (lay, constats)
}

fn constat<'a>(cs: &'a [Constat], code: &str) -> &'a Constat {
    cs.iter().find(|c| c.code == code).unwrap_or_else(|| panic!("{code} absent"))
}

#[test]
fn l_altitude_est_interpolee_entre_les_noeuds_et_absente_hors_du_relief() {
    let mut r = terrain(10, 10, |x, y| 0.4 * x + 0.1 * y);
    assert!((r.altitude([2.5, 7.25]).unwrap() - 101.725).abs() < 1e-9);
    assert!((r.altitude([10.0, 10.0]).unwrap() - 105.0).abs() < 1e-9);
    assert_eq!(r.altitude([10.01, 5.0]), None);
    assert_eq!(r.altitude([5.0, -0.01]), None);
    r.z[5 * 11 + 5] = -1; // nœud (5, 5) sans donnée
    assert_eq!(r.altitude([4.5, 4.5]), None);
    assert!(r.altitude([3.5, 4.5]).is_some());
}

#[test]
fn un_plan_incline_donne_des_courbes_droites_et_regulieres() {
    // 10 % vers l'est : une courbe tous les mètres d'altitude, donc tous les dix mètres en plan.
    let o = courbes(&terrain(100, 40, |x, _| 0.1 * x));
    assert_eq!((o.equidistance, o.maitresse), (1.0, 5.0));
    let z: Vec<f64> = o.courbes.iter().map(|c| c.z).filter(|z| (100.5..109.5).contains(z)).collect();
    assert_eq!(z, (101..110).map(f64::from).collect::<Vec<_>>());
    for c in &o.courbes {
        assert!(!c.f);
        assert_eq!(c.p.len(), 2, "une droite garde deux points : {:?}", c.p);
        assert!(c.p.iter().all(|p| (p[0] - (c.z - 100.0) * 10.0).abs() < 0.3), "{} m : {:?}", c.z, c.p);
        assert_eq!(c.m, [100.0, 105.0, 110.0].contains(&c.z));
    }
    assert!((o.espacement - 10.0).abs() < 1.2, "{}", o.espacement);
}

#[test]
fn une_butte_donne_des_courbes_fermees() {
    // Cône de 12 m de haut, pente 40 % : la courbe à h mètres du sommet a un rayon de h / 0,4.
    let o = courbes(&terrain(80, 80, |x, y| (12.0 - 0.4 * (x - 40.0).hypot(y - 40.0)).max(0.0)));
    let c = o.courbes.iter().find(|c| c.z == 106.0).unwrap();
    assert!(c.f);
    let rayons: Vec<f64> = c.p.iter().map(|p| (p[0] - 40.0).hypot(p[1] - 40.0)).collect();
    assert!(rayons.iter().all(|r| (r - 15.0).abs() < 0.3), "{rayons:?}");
    let tour: f64 = (0..c.p.len()).map(|i| (c.p[i], c.p[(i + 1) % c.p.len()])).map(|(a, b)| (b[0] - a[0]).hypot(b[1] - a[1])).sum();
    assert!((tour - 30.0 * std::f64::consts::PI).abs() < 1.5, "{tour}");
}

#[test]
fn les_courbes_d_un_col_ne_se_croisent_pas() {
    let o = courbes(&terrain(60, 60, |x, y| 10.0 + ((x - 30.0).powi(2) - (y - 30.0).powi(2)) / 90.0));
    assert_eq!(o.courbes.iter().filter(|c| c.z == 110.0).count(), 2, "au niveau du col : deux courbes, pas une croix");
    // Chaque courbe ouverte va d'un bord du terrain à l'autre, sans s'arrêter au milieu.
    let bord = |p: [f64; 2]| p.iter().any(|v| !(1e-9..60.0 - 1e-9).contains(v));
    for c in &o.courbes {
        assert!(c.f || bord(c.p[0]) && bord(c.p[c.p.len() - 1]), "{} m de {:?} à {:?}", c.z, c.p[0], c.p[c.p.len() - 1]);
    }
}

#[test]
fn l_equidistance_suit_le_denivele() {
    let pas = |d: f64| courbes(&terrain(100, 10, |x, _| d * x / 100.0)).equidistance;
    assert_eq!([2.0, 6.0, 90.0, 300.0, 900.0].map(pas), [0.25, 0.5, 1.0, 2.0, 5.0]);
}

#[test]
fn un_relief_sans_donnee_ne_dit_rien() {
    let mut vide = terrain(40, 40, |_, _| 0.0);
    vide.z.fill(-1);
    assert!(courbes(&vide).courbes.is_empty());
    let (lay, cs) = plan(vide, vec![place([10.0, 10.0], 90.0, 0)], json!({}));
    assert!(lay.pentes.is_none() && !cs.iter().any(|c| c.code.contains("pente")));
}

#[test]
fn la_pente_d_une_place_depend_de_son_axe() {
    // Terrain à 6 % vers le nord : place dans la pente, en travers, à 45°.
    let places = vec![place([10.0, 10.0], 90.0, 0), place([20.0, 10.0], 0.0, 0), place([30.0, 10.0], 45.0, 0)];
    let (lay, cs) = plan(terrain(40, 40, |_, y| 0.06 * y), places, json!({}));
    let p = lay.pentes.unwrap();
    assert_eq!((p.moyenne, p.min, p.max), (6.0, 100.12, 102.22));
    assert_eq!(p.places, [Some([6.0, 6.0]), Some([0.0, 6.0]), Some([4.2, 6.0])]);
    // Seule la première dépasse 5 % dans son axe ; aucune ne dépasse 7,5 %.
    assert_eq!(p.hors, [0]);
    let axe = constat(&cs, "nf.pente.axe");
    assert_eq!((axe.statut, axe.mesure, axe.exige, axe.unite.as_str()), (Statut::Ecart, Some(6.0), Some(5.0), "%"));
    assert_eq!(axe.detail, "1 place trop en pente sur 3, d'après le terrain naturel");
    assert_eq!(constat(&cs, "nf.pente.place").statut, Statut::Conforme);
    // Sans place adaptée, rien à dire de la limite à 2 %.
    assert!(!cs.iter().any(|c| c.code == "acc.pmr.pente"));
}

#[test]
fn les_places_adaptees_ont_leur_propre_limite() {
    let places = || vec![place([10.0, 10.0], 90.0, 0), place([20.0, 10.0], 90.0, 1), place([25.0, 10.0], 90.0, 3)];
    let (lay, cs) = plan(terrain(40, 40, |x, _| 0.03 * x), places(), json!({}));
    let c = constat(&cs, "acc.pmr.pente");
    assert_eq!((c.statut, c.mesure, c.exige), (Statut::Ecart, Some(3.0), Some(2.0)));
    assert_eq!(c.detail, "2 places trop en pente sur 2, d'après le terrain naturel");
    assert_eq!(lay.pentes.unwrap().hors, [1, 2]);
    // Un terrain à 1,5 % convient à toutes.
    let (lay, cs) = plan(terrain(40, 40, |x, _| 0.015 * x), places(), json!({}));
    assert!(lay.pentes.unwrap().hors.is_empty());
    assert!(cs.iter().filter(|c| c.code.contains("pente")).all(|c| c.statut == Statut::Conforme));
}

#[test]
fn une_place_hors_du_relief_n_est_pas_jugee() {
    let (lay, _) = plan(terrain(40, 40, |_, y| 0.1 * y), vec![place([39.0, 10.0], 90.0, 0), place([10.0, 10.0], 90.0, 0)], json!({}));
    let p = lay.pentes.unwrap();
    assert_eq!(p.places, [None, Some([10.0, 10.0])]);
    assert_eq!(p.hors, [1]);
}

#[test]
fn un_relief_trop_lache_ne_juge_pas_les_places() {
    let mut lache = terrain(40, 40, |_, y| 0.1 * y);
    (lache.nx, lache.pas) = (11, [4.0, 4.0]);
    lache.z = (0..121).map(|k| 40 * (k / 11)).collect();
    let (lay, cs) = plan(lache, vec![place([10.0, 10.0], 90.0, 0)], json!({}));
    let p = lay.pentes.unwrap();
    assert_eq!(p.moyenne, 10.0);
    assert!(p.places.is_empty() && p.hors.is_empty() && !cs.iter().any(|c| c.code.contains("pente")));
}

#[test]
fn un_parc_privatif_connait_ses_pentes_sans_les_limites_du_public() {
    let (lay, cs) = plan(terrain(40, 40, |_, y| 0.1 * y), vec![place([10.0, 10.0], 90.0, 0)], json!({ "programme": "privatif" }));
    let p = lay.pentes.unwrap();
    assert_eq!((p.moyenne, p.places[0]), (10.0, Some([10.0, 10.0])));
    assert!(p.hors.is_empty() && !cs.iter().any(|c| c.code.contains("pente")));
}

/// Un scénario du dépôt, posé sur un terrain qui monte vers le nord.
fn scenario(nom: &str, pente: f64, regle: impl FnOnce(&mut Value)) -> Layout {
    let mut v: Value = serde_json::from_slice(&std::fs::read(format!("scenarios/{nom}.json")).unwrap()).unwrap();
    v["params"] = json!({ "turns": false });
    let (nx, ny) = (400, 400);
    let z: Vec<i64> = (0..nx * ny).map(|k| ((k / nx) as f64 * pente * 100.0).round() as i64).collect();
    v["relief"] = json!({ "o": [-100, -100], "pas": [1, 1], "nx": nx, "base": 50, "z": z });
    regle(&mut v);
    parkimo::solve(&serde_json::from_value(v).unwrap())
}

#[test]
fn le_relief_n_agit_pas_sur_le_plan() {
    let plat = scenario("rect", 0.0, |v| v["relief"] = Value::Null);
    let pentu = scenario("rect", 0.09, |_| {});
    assert!(plat.pentes.is_none());
    let quads = |l: &Layout| l.stalls.iter().map(|s| s.q).collect::<Vec<_>>();
    assert_eq!(quads(&plat), quads(&pentu));
    let p = pentu.pentes.as_ref().unwrap();
    assert_eq!((p.moyenne, p.places.len(), p.hors.len()), (9.0, pentu.stalls.len(), pentu.stalls.len()));
    assert_eq!(constat(&pentu.constats, "nf.pente.place").mesure, Some(9.0));
    // Pendant un glisser, le calcul rapide s'en passe.
    assert!(scenario("rect", 0.09, |v| v["params"]["quick"] = json!(true)).pentes.is_none());
}

#[test]
fn sous_un_ouvrage_seul_le_denivele_du_terrain_est_signale() {
    let lay = scenario("rect", 0.1, |v| v["ouvrage"] = json!({ "actif": true }));
    let o = lay.ouvrage.as_ref().unwrap();
    let y = o.dalle.map(|p| p[1]);
    let hauteur = y.iter().fold(f64::MIN, |a, &b| a.max(b)) - y.iter().fold(f64::MAX, |a, &b| a.min(b));
    let c = constat(&lay.constats, "ouvrage.terrain");
    assert_eq!((c.statut, c.unite.as_str()), (Statut::Info, "m"));
    assert!((c.mesure.unwrap() - 0.1 * hauteur).abs() < 0.2, "{:?} pour une dalle de {hauteur} m", c.mesure);
    assert!(lay.pentes.as_ref().unwrap().places.is_empty());
    assert!(!lay.constats.iter().any(|c| c.code.contains("pente")));
}
