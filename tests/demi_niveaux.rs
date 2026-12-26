//! Demi-niveaux : deux demi-plateaux à un demi-étage l'un de l'autre, à plat et sur un versant.

use parkimo::geom::{v2, Quad};
use parkimo::model::{Layout, Site, P2};
use serde_json::{json, Value};

const DEMI: f64 = 1.45;

/// Terrain de 62 × 44 m, voie du côté des x négatifs ; `t` place l'entrée le long d'elle.
fn a_plat(t: f64, ouvrage: Value) -> Site {
    let mut v = json!({
        "parcel": [[0.0, 0.0], [62.0, 0.0], [62.0, 44.0], [0.0, 44.0]], "entries": [{ "edge": 3, "t": t }], "setbacks": [3.0, 3.0, 3.0, 3.0],
        "ouvrage": { "actif": true, "niveaux": 3, "implantation": "demi" }
    });
    for (k, x) in ouvrage.as_object().unwrap() {
        v["ouvrage"][k] = x.clone();
    }
    let mut s: Site = serde_json::from_value(v).unwrap();
    s.params.scene = true;
    s
}

/// Altitude d'un versant qui descend vers le sud depuis une route plate, et parcelle de 62 × 44 m dessous.
fn sol(y: f64) -> f64 {
    200.0 + 0.4 * (y + 3.5).min(0.0)
}

fn versant(ouvrage: Value) -> Site {
    let (nx, ny, o) = (121usize, 91usize, [-60.0, -80.0]);
    let z: Vec<i64> = (0..nx * ny).map(|k| ((sol(o[1] + (k / nx) as f64) - 100.0) * 100.0).round() as i64).collect();
    let mut s = serde_json::to_value(json!({
        "parcel": [[-31.0, -4.5], [31.0, -4.5], [31.0, -48.5], [-31.0, -48.5]], "entries": [{ "edge": 0, "t": 0.5 }], "setbacks": [2.0, 2.0, 2.0, 2.0],
        "relief": { "source": "LiDAR HD", "o": o, "pas": [1.0, 1.0], "nx": nx, "base": 100.0, "z": z },
        "ouvrage": { "actif": true, "niveaux": 3, "implantation": "demi" }
    }))
    .unwrap();
    for (k, x) in ouvrage.as_object().unwrap() {
        s["ouvrage"][k] = x.clone();
    }
    let mut s: Site = serde_json::from_value(s).unwrap();
    s.params.scene = true;
    s
}

fn quad(q: &[P2; 4]) -> Quad {
    Quad(q.map(|p| v2(p[0], p[1])))
}

fn hauteurs(l: &Layout) -> Vec<f64> {
    l.ouvrage.as_ref().unwrap().moities.iter().map(|m| m.z).collect()
}

/// De bas en haut, chaque demi-rampe part du plancher où la précédente arrive, d'un demi-plateau à l'autre.
#[test]
fn les_demi_rampes_s_enchainent() {
    for s in [a_plat(0.25, json!({})), a_plat(0.75, json!({})), versant(json!({}))] {
        let l = parkimo::solve(&s);
        let (o, v) = (l.ouvrage.as_ref().unwrap(), l.scene.as_ref().unwrap());
        assert_eq!(v.rampes.len(), 5, "trois niveaux : cinq demi-étages");
        let mut z = o.moities[0].z;
        for (i, r) in v.rampes.iter().enumerate() {
            let (de, a) = (r.axe[0], r.axe[r.axe.len() - 1]);
            assert!((de[2] - z).abs() < 1e-6 && (a[2] - z - DEMI).abs() < 1e-6, "{i} : {} {} {z}", de[2], a[2]);
            let (m, n) = (&o.moities[i % 2], &o.moities[1 - i % 2]);
            assert!(quad(&m.q).contains(v2(de[0], de[1])) && quad(&n.q).contains(v2(a[0], a[1])), "{i}");
            // La chaussée suit le contour de la rampe : 5,00 et 11,50 m du centre, axe à 6,75 m.
            assert!(r.demi.iter().all(|d| (d[0] + d[1] - 6.5).abs() < 0.01), "{:?}", r.demi);
            z += DEMI;
        }
        // Les places sont au plancher de leur demi-plateau.
        for p in &v.places {
            let c = quad(&p.q).center();
            let m = o.moities.iter().find(|m| quad(&m.q).contains(c)).unwrap();
            assert!((p.z[0] - m.z - p.niveau as f64 * o.hauteur_etage).abs() < 0.03, "{c:?} {:?}", p.z);
        }
        // La file du joint porte le dernier demi-plateau.
        let toit = o.moities[1].z + 2.0 * o.hauteur_etage - o.dalle_ep;
        assert!(v.volumes.iter().any(|x| x.cle.starts_with("P/") && (x.z1 - toit).abs() < 1e-6 && x.niveau == 2));
    }
}

/// Au rez, le demi-plateau par lequel on entre est au niveau de la voie ; l'autre est au-dessus ou au-dessous.
#[test]
fn on_entre_de_plain_pied() {
    let [a, b] = [0.25, 0.75].map(|t| parkimo::solve(&a_plat(t, json!({}))));
    let bas = |l: &Layout| hauteurs(l) == [0.0, DEMI];
    assert!(bas(&a) != bas(&b) && [&a, &b].iter().any(|l| hauteurs(l) == [-DEMI, 0.0]), "{:?} {:?}", hauteurs(&a), hauteurs(&b));
    // Échanger les demi-plateaux change celui par lequel on entre, pas les places.
    let c = parkimo::solve(&a_plat(0.25, json!({ "inverse": true })));
    assert!(bas(&c) != bas(&a) && c.metrics.stalls == a.metrics.stalls);
    // Sous le sol, le demi-plateau bas a des façades en partie fermées, et son mur est signalé.
    let (libre, enterre) = if bas(&a) { (&a, &b) } else { (&b, &a) };
    let ouvert = |l: &Layout| l.ouvrage.as_ref().unwrap().enveloppe.as_ref().unwrap().ouvert.unwrap();
    assert!(ouvert(enterre) < ouvert(libre) - 0.05, "{} {}", ouvert(enterre), ouvert(libre));
    let mur = |l: &Layout| l.constats.iter().find(|c| c.code == "projet.demi_plateau_bas").and_then(|c| c.mesure);
    assert_eq!((mur(enterre), mur(libre)), (Some(DEMI), None));
    // Une seconde entrée sur l'autre demi-plateau est signalée.
    let mut s = a_plat(0.25, json!({}));
    s.entries.push(s.entries[0].clone());
    s.entries[1].t = 0.75;
    assert!(parkimo::solve(&s).warnings.iter().any(|w| w.starts_with("Demi-niveaux : au rez, une autre entrée")));
}

/// Sur un versant, le demi-plateau haut est à l'amont ; la passerelle arrive à son plancher, et la terre se compte
/// sous chaque demi-plateau.
#[test]
fn les_demi_plateaux_suivent_la_pente() {
    let l = parkimo::solve(&versant(json!({})));
    let o = l.ouvrage.as_ref().unwrap();
    let a = o.arrivee.as_ref().unwrap();
    let centre = |k: usize| quad(&o.moities[k].q).center();
    assert!(hauteurs(&l) == [0.0, DEMI] && sol(centre(1).y) >= sol(centre(0).y), "{:?}", o.moities);
    let fin = a.axe[a.axe.len() - 1];
    assert!((fin[2] - a.plancher).abs() < 0.01 && (a.plancher - a.cote - a.niveau as f64 * o.hauteur_etage - o.decalage([fin[0], fin[1]])).abs() < 0.01, "{a:?}");
    // Le pied de chaque façade connaît le plancher de son demi-plateau.
    assert!(a.pied.iter().any(|q| q[3] == a.cote) && a.pied.iter().any(|q| (q[3] - a.cote - DEMI).abs() < 1e-6));
    let creuse: f64 = o
        .moities
        .iter()
        .map(|m| {
            let (c, n) = (m.q.map(|p| v2(p[0], p[1])), 120);
            let z = (0..n * n).map(|k| c[0] + (c[1] - c[0]) * (((k % n) as f64 + 0.5) / n as f64) + (c[3] - c[0]) * (((k / n) as f64 + 0.5) / n as f64));
            z.map(|p| (sol(p.y) - a.cote - m.z).max(0.0)).sum::<f64>() * o.surface / 2.0 / (n * n) as f64
        })
        .sum();
    assert!((a.deblai - creuse).abs() < 0.03 * creuse + 40.0, "{} {creuse}", a.deblai);
    let haut = a.pied.iter().map(|q| q[2] - q[3]).fold(0.0, f64::max);
    let vide = a.pied.iter().map(|q| q[3] - q[2]).fold(0.0, f64::max);
    assert!((a.amont - haut).abs() < 0.01 && (a.aval - vide).abs() < 0.01, "{} {haut} {} {vide}", a.amont, a.aval);
    // Dans l'autre sens, le parc tourne le dos à la pente : plus de vide en aval ou plus de terre en amont.
    let inverse = parkimo::solve(&versant(json!({ "inverse": true })));
    let b = inverse.ouvrage.as_ref().unwrap().arrivee.as_ref().unwrap();
    assert!(a.aval + a.amont < b.aval + b.amont - 0.5, "{} {} {} {}", a.aval, a.amont, b.aval, b.amont);
}

/// Les autres implantations n'ont pas de demi-plateaux.
#[test]
fn seulement_en_demi_niveaux() {
    for i in ["rangee", "pignon", "helice", "inclines"] {
        let l = parkimo::solve(&a_plat(0.25, json!({ "implantation": i })));
        let o = l.ouvrage.as_ref().unwrap();
        assert!(o.moities.is_empty() && o.decalage(o.dalle[2]) == 0.0, "{i}");
    }
}

/// Dans la maquette IFC, une dalle par demi-plateau, et chaque pièce à la hauteur du sien.
#[test]
fn la_maquette_suit_les_demi_plateaux() {
    let l = parkimo::solve(&a_plat(0.25, json!({})));
    let o = l.ouvrage.as_ref().unwrap();
    let m = parkimo::ouvrage::bim::modele(&l, "essai", 2.5, 5.0, 6.0).unwrap();
    let dalles: Vec<(&str, f64)> = m.elements.iter().filter(|e| e.classe == "IfcSlab").map(|e| (e.cle.as_str(), ((e.z0 + e.h) * 1000.0).round() / 1000.0)).collect();
    let [a, b] = [o.moities[0].z, o.moities[1].z];
    assert_eq!(dalles, [("DALLE/1", a), ("DALLE/2", b), ("TOITURE/1", a + 2.9), ("TOITURE/2", b + 2.9)]);
    let places: Vec<f64> = m.elements.iter().filter(|e| e.cle.starts_with("PL/")).map(|e| e.z0).collect();
    assert!(places.iter().filter(|z| **z == a).count() > 10 && places.iter().filter(|z| **z == b).count() > 10 && places.iter().all(|z| *z == a || *z == b));
}
