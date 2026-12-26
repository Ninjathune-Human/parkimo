//! Bilans comparés des types de parc sur une même parcelle.

use parkimo::comparatif::{bilan, Bilan};
use parkimo::model::Site;
use serde_json::{json, Value};

/// Parcelle de 90 × 60 m au sud d'une route est-ouest, sur un versant qui descend vers le sud.
fn site(pente: f64, plus: Value) -> Site {
    let (nx, ny, o) = (141usize, 101usize, [-70.0, -90.0]);
    let sol = |y: f64| 200.0 + if y < -3.5 { pente * (y + 3.5) } else if y > 3.5 { pente * (y - 3.5) } else { 0.0 };
    let z: Vec<i64> = (0..nx * ny).map(|k| ((sol(o[1] + (k / nx) as f64) - 100.0) * 100.0).round() as i64).collect();
    let mut v = json!({
        "parcel": [[-45.0, -4.5], [45.0, -4.5], [45.0, -64.5], [-45.0, -64.5]], "entries": [{ "edge": 0, "t": 0.5 }], "setbacks": [2.0, 2.0, 2.0, 2.0],
        "relief": { "source": "LiDAR HD", "o": o, "pas": [1.0, 1.0], "nx": nx, "base": 100.0, "z": z },
        "plateforme": { "acces": true }
    });
    for (k, r) in plus.as_object().unwrap() {
        v[k] = r.clone();
    }
    serde_json::from_value(v).unwrap()
}

fn silo(niveaux: u32, enterre: bool) -> Value {
    json!({ "ouvrage": { "actif": true, "niveaux": niveaux, "enterre": enterre } })
}

/// Chaque chiffre est celui du plan, et les murs sont tous comptés.
#[test]
fn chiffres_du_plan() {
    for n in [1, 2] {
        let s = site(0.12, json!({ "plateforme": { "acces": true, "niveaux": n } }));
        let (b, lay) = (bilan(&s), parkimo::solve(&s));
        let p = lay.plateforme.unwrap();
        assert_eq!(b.places, lay.metrics.stalls);
        assert_eq!(b.terre, Some(p.deblai + p.remblai));
        let murs: Vec<f64> = p.liaisons.iter().map(|l| l.hauteur).chain(p.acces.iter().map(|a| a.hauteur)).chain([p.amont, p.aval]).collect();
        assert!(b.tient && b.hauteur.is_none() && b.voie.is_none() && murs.iter().all(|m| *m <= b.mur.unwrap()) && murs.contains(&b.mur.unwrap()), "{b:?} {murs:?}");
    }
}

/// Sur un versant raide, la structure où l'on entre par le rez n'atteint pas la route ; celle où l'on arrive par un étage
/// et le parc en pente, si, avec bien moins de terre.
#[test]
fn versant_raide() {
    let surface = bilan(&site(0.4, json!({ "plateforme": {} })));
    let par_le_rez = json!({ "ouvrage": { "actif": true, "niveaux": 3, "entree": 0 } });
    let [hors_sol, par_un_etage] = [par_le_rez, silo(3, false)].map(|o| bilan(&site(0.4, o)));
    let route = json!({ "pente": { "actif": true, "routes": [{ "axe": [[-70.0, 0.0], [70.0, 0.0]], "largeur": 5.0 }] } });
    let pente = bilan(&site(0.4, route));
    // Sans rampe d'accès, l'écart est dit, du bon côté : la voie est plus haute.
    assert!(surface.voie.unwrap() > 5.0 && hors_sol.voie.unwrap() > 5.0, "{surface:?} {hors_sol:?}");
    assert!(pente.tient && pente.voie.is_none() && !pente.parti.is_empty() && pente.terre.unwrap() < 0.3 * hors_sol.terre.unwrap(), "{pente:?} {hors_sol:?}");
    assert!(par_un_etage.tient && par_un_etage.voie.is_none() && par_un_etage.terre.unwrap() < 0.3 * hors_sol.terre.unwrap() && par_un_etage.hauteur.unwrap() > hors_sol.hauteur.unwrap(), "{par_un_etage:?}");
    assert!((hors_sol.hauteur.unwrap() - 2.0 * 2.9).abs() < 0.2 && pente.hauteur.unwrap() > 2.0);
}

/// Un parc enterré ajoute sa fouille et sa paroi ; un parc qui n'entre pas est dit tel.
#[test]
fn enterre_et_ce_qui_ne_tient_pas() {
    let [sol, sous]: [Bilan; 2] = [bilan(&site(0.0, silo(2, false))), bilan(&site(0.0, silo(2, true)))];
    assert!(sol.tient && sol.terre.unwrap() < 100.0 && sol.mur.unwrap() < 0.5, "{sol:?}");
    let lay = parkimo::solve(&site(0.0, silo(2, true)));
    let o = lay.ouvrage.unwrap();
    let e = o.enterre.unwrap();
    assert!(sous.tient && sous.hauteur.is_none() && sous.mur == Some(e.profondeur_totale), "{sous:?}");
    assert!(sous.terre.unwrap() > o.longueur * o.largeur * e.profondeur_totale && sous.terre.unwrap() < 1.15 * o.longueur * o.largeur * e.profondeur_totale + 100.0, "{sous:?}");
    // Trois niveaux de surface sur un terrain plat n'en font qu'un ; sur une petite parcelle, ils ne tiennent pas.
    let trois = json!({ "acces": true, "niveaux": 3 });
    let b = bilan(&site(0.0, json!({ "plateforme": trois })));
    assert!(b.plat && !b.tient, "{b:?}");
    let b = bilan(&site(0.4, json!({ "plateforme": trois, "parcel": [[-15.0, -4.5], [15.0, -4.5], [15.0, -40.0], [-15.0, -40.0]] })));
    assert!(!b.plat && !b.tient, "{b:?}");
    // Sans relief, ni terre ni mur.
    let plat = bilan(&site(0.0, json!({ "relief": null })));
    assert!(plat.tient && plat.terre.is_none() && plat.mur.is_none() && plat.places > 100, "{plat:?}");
}
