//! Silo sur un versant, où l'on arrive par un étage.

use parkimo::geom::{v2, Quad, V2};
use parkimo::model::{Layout, Site, P2};
use serde_json::{json, Value};

/// Altitude du versant : une route plate au nord, puis une pente régulière vers le sud.
fn sol(pente: f64, y: f64) -> f64 {
    200.0 + if y < -3.5 { pente * (y + 3.5) } else if y > 3.5 { pente * (y - 3.5) } else { 0.0 }
}

fn site(pente: f64, ouvrage: Value, plus: Value) -> Site {
    let (nx, ny, o) = (161usize, 101usize, [-80.0, -90.0]);
    let z: Vec<i64> = (0..nx * ny).map(|k| ((sol(pente, o[1] + (k / nx) as f64) - 100.0) * 100.0).round() as i64).collect();
    let mut v = json!({
        "parcel": [[-45.0, -4.5], [45.0, -4.5], [45.0, -64.5], [-45.0, -64.5]], "entries": [{ "edge": 0, "t": 0.5 }], "setbacks": [2.0, 2.0, 2.0, 2.0],
        "relief": { "source": "LiDAR HD", "o": o, "pas": [1.0, 1.0], "nx": nx, "base": 100.0, "z": z },
        "ouvrage": { "actif": true, "niveaux": 3 }
    });
    for (cible, r) in [("ouvrage", ouvrage)].into_iter().flat_map(|(c, r)| r.as_object().unwrap().clone().into_iter().map(move |x| (Some(c), x))).chain(plus.as_object().unwrap().clone().into_iter().map(|x| (None, x))) {
        match cible {
            Some(c) => v[c][&r.0] = r.1,
            None => v[&r.0] = r.1,
        }
    }
    serde_json::from_value(v).unwrap()
}

fn quad(q: &[P2; 4]) -> Quad {
    Quad(q.map(|p| v2(p[0], p[1])))
}

fn au_bord(p: V2, q: &[P2; 4]) -> f64 {
    (0..4)
        .map(|i| {
            let (a, b) = (v2(q[i][0], q[i][1]), v2(q[(i + 1) % 4][0], q[(i + 1) % 4][1]));
            (a + (b - a) * ((p - a).dot(b - a) / (b - a).dot(b - a)).clamp(0.0, 1.0) - p).len()
        })
        .fold(f64::MAX, f64::min)
}

/// Places d'un niveau, celles que le passage lui prend en moins.
fn places(l: &Layout, k: u32) -> usize {
    let e = l.ouvrage.as_ref().unwrap().etages.iter().find(|e| e.de <= k && k <= e.a).unwrap();
    assert_eq!(e.places, l.stalls.len() - e.retirees.len() + e.seules.len(), "{e:?}");
    e.places
}

/// La passerelle va de la voie à l'étage, à 5 % au plus, sans toucher une place ni entrer dans la dalle.
#[test]
fn la_passerelle_rejoint_l_etage() {
    for (pente, niveaux) in [(0.2, 2), (0.3, 3), (0.45, 3), (0.45, 5)] {
        let l = parkimo::solve(&site(pente, json!({ "niveaux": niveaux }), json!({})));
        let (o, nom) = (l.ouvrage.as_ref().unwrap(), format!("{pente} {niveaux}"));
        let a = o.arrivee.as_ref().unwrap_or_else(|| panic!("{nom} : {:?}", l.warnings));
        let (de, vers) = (a.axe[0], a.axe[a.axe.len() - 1]);
        assert!((de[2] - 200.0).abs() < 0.02 && (de[1] + 4.5).abs() < 0.01, "{nom} {de:?}");
        assert!((vers[2] - a.cote - a.niveau as f64 * o.hauteur_etage).abs() < 0.02 && au_bord(v2(vers[0], vers[1]), &o.dalle) < 0.01, "{nom} {vers:?}");
        assert!(a.pente <= 0.05 + 1e-3 && a.niveau >= 1 && a.niveau < niveaux, "{nom} {}", a.pente);
        assert!(a.axe.windows(2).all(|w| (w[1][2] - w[0][2]).abs() <= 0.0505 * (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) + 1e-3), "{nom}");
        let dalle = quad(&o.dalle).shrink(0.05);
        assert!(!a.contour.iter().any(|p| dalle.contains(v2(p[0], p[1]))), "{nom} : tablier dans la dalle");
        let e = o.etages.iter().find(|e| e.de <= a.niveau && a.niveau <= e.a).unwrap();
        let seuil = quad(&a.seuil).shrink(0.05);
        for (i, s) in l.stalls.iter().enumerate() {
            assert!(e.retirees.contains(&i) || !quad(&s.q).overlaps(&seuil), "{nom} : place {i} dans le passage");
        }
        assert_eq!(l.metrics.stalls, (0..niveaux).map(|k| places(&l, k)).sum::<usize>(), "{nom}");
        // Aucune place adaptée ni borne dans celles que le passage supprime.
        assert!(e.retirees.iter().all(|&i| l.stalls[i].k == 0), "{nom}");
    }
}

/// Terre creusée, terre retenue et vide : ceux du versant sous la dalle.
#[test]
fn la_terre_est_celle_du_versant() {
    let l = parkimo::solve(&site(0.4, json!({}), json!({})));
    let (o, p) = (l.ouvrage.as_ref().unwrap(), l.plateforme.as_ref().unwrap());
    let a = o.arrivee.as_ref().unwrap();
    let c = o.dalle.map(|q| v2(q[0], q[1]));
    let n = 200;
    let z = (0..n * n).map(|k| c[0] + (c[1] - c[0]) * (((k % n) as f64 + 0.5) / n as f64) + (c[3] - c[0]) * (((k / n) as f64 + 0.5) / n as f64)).map(|q| sol(0.4, q.y));
    let creuse = z.map(|z| (z - a.cote).max(0.0)).sum::<f64>() * o.surface / (n * n) as f64;
    assert!((a.deblai - creuse).abs() < 0.03 * creuse + 40.0, "{} {creuse}", a.deblai);
    let (haut, bas) = c.iter().map(|q| sol(0.4, q.y)).fold((f64::MIN, f64::MAX), |(h, b), z| (h.max(z), b.min(z)));
    assert!((a.amont - (haut - a.cote).max(0.0)).abs() < 0.3 && (a.aval - (a.cote - bas).max(0.0)).abs() < 0.3, "{a:?} {haut} {bas}");
    assert!(p.cote == a.cote && p.deblai == a.deblai && p.remblai == 0.0 && p.entrees[0].depassement() <= 0.0, "{p:?}");
    // Bien moins que la plate-forme qui nivelle toute la parcelle.
    let nivelee = parkimo::solve(&site(0.4, json!({ "entree": 0 }), json!({}))).plateforme.unwrap();
    assert!(a.deblai < 0.3 * (nivelee.deblai + nivelee.remblai), "{} {nivelee:?}", a.deblai);
}

/// On entre par le niveau demandé ; au rez si le terrain le permet, si on le demande ou si le relief manque.
#[test]
fn niveau_d_entree() {
    let niveau = |s: &Site| parkimo::solve(s).ouvrage.unwrap().arrivee.map(|a| a.niveau);
    for k in [1, 2, 3] {
        assert_eq!(niveau(&site(0.3, json!({ "niveaux": 4, "entree": k }), json!({}))), Some(k));
    }
    assert_eq!(niveau(&site(0.3, json!({ "entree": 0 }), json!({}))), None);
    assert_eq!(niveau(&site(0.0, json!({}), json!({}))), None);
    assert_eq!(niveau(&site(0.3, json!({ "entree": 2 }), json!({ "relief": null }))), None);
    assert_eq!(niveau(&site(0.3, json!({ "niveaux": 1, "entree": 2 }), json!({}))), None);
    // Sur un terrain plat, l'automatique donne le même parc que le rez demandé.
    let [auto, rez] = [json!({}), json!({ "entree": 0 })].map(|o| serde_json::to_string(&parkimo::solve(&site(0.0, o, json!({})))).unwrap());
    assert_eq!(auto, rez);
    // Le niveau d'une passerelle se montre à part, entre ceux du dessus et du dessous.
    let l = parkimo::solve(&site(0.3, json!({ "niveaux": 6, "entree": 3 }), json!({})));
    let ids: Vec<(&str, u32, u32)> = l.ouvrage.as_ref().unwrap().etages.iter().map(|e| (e.id, e.de, e.a)).collect();
    assert_eq!(ids, [("dernier", 5, 5), ("courant", 4, 4), ("entree", 3, 3), ("dessous", 1, 2), ("rdc", 0, 0)]);
}

/// Une cote imposée est tenue, et l'écart avec la voie est dit s'il est trop grand.
#[test]
fn cote_imposee() {
    let s = |cote: f64| site(0.4, json!({}), json!({ "plateforme": { "calage": "imposee", "cote": cote } }));
    let p = parkimo::solve(&s(194.25)).plateforme.unwrap();
    assert!(p.cote == 194.25 && p.entrees[0].depassement() <= 0.0, "{p:?}");
    let p = parkimo::solve(&site(0.4, json!({ "entree": 2 }), json!({ "plateforme": { "calage": "imposee", "cote": 190.0 } }))).plateforme.unwrap();
    assert!(p.cote == 190.0 && p.entrees[0].depassement() > 3.0, "{p:?}");
}

/// Au bout d'une langue de terre trop étroite pour tourner, l'entrée glisse le long de la voie ; le calcul
/// suivant, entrée déplacée, redonne le même parc.
#[test]
fn l_entree_glisse_le_long_de_la_voie() {
    let langue = json!([[-45.0, -4.5], [45.0, -4.5], [58.0, -4.5], [58.0, -10.5], [45.0, -10.5], [45.0, -64.5], [-45.0, -64.5]]);
    let s = site(0.4, json!({}), json!({ "parcel": langue, "setbacks": [2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0], "entries": [{ "edge": 1, "t": 0.8 }] }));
    let l = parkimo::solve(&s);
    let a = l.ouvrage.as_ref().unwrap().arrivee.clone().unwrap();
    assert!(l.warnings[0].starts_with("Entrée déplacée"), "{:?}", l.warnings);
    assert!((a.entree[1] + 4.5).abs() < 0.01 && a.entree[0] < 54.0, "{:?}", a.entree);
    let encore = parkimo::solve(&a.site(&s));
    let b = encore.ouvrage.as_ref().unwrap().arrivee.clone().unwrap();
    assert_eq!((a.cote, a.axe, &l.ouvrage.as_ref().unwrap().dalle), (b.cote, b.axe, &encore.ouvrage.as_ref().unwrap().dalle));
}

/// La terre contre les façades ferme le rez : le parc n'est plus largement ventilé quand elle monte trop.
#[test]
fn la_terre_ferme_les_facades() {
    let ouvert = |pente: f64, entree: u32| parkimo::solve(&site(pente, json!({ "niveaux": 5, "entree": entree }), json!({}))).ouvrage.unwrap().enveloppe.unwrap().ouvert.unwrap();
    let (libre, enterre) = (ouvert(0.0, 0), ouvert(0.2, 4));
    assert!(enterre < libre - 0.1, "{libre} {enterre}");
}

/// En 3D, le terrain reste en place autour du parc, et chaque poteau du vide descend jusqu'à lui.
#[test]
fn scene_sur_la_pente() {
    let mut s = site(0.4, json!({}), json!({}));
    s.params.scene = true;
    let l = parkimo::solve(&s);
    let (v, o) = (l.scene.as_ref().unwrap(), l.ouvrage.as_ref().unwrap());
    let a = o.arrivee.as_ref().unwrap();
    assert!(v.naturel && v.vides == vec![o.dalle.to_vec()]);
    let mut longs = 0;
    for q in &o.poteaux {
        let c = quad(q).center();
        let z = sol(0.4, c.y) - a.cote;
        if z < -o.dalle_ep {
            longs += 1;
            assert!(v.volumes.iter().any(|x| x.niveau == 0 && x.anneaux[0] == q.to_vec() && x.z0 <= z + 0.1 && (x.z1 + o.dalle_ep).abs() < 1e-6), "{c:?} {z}");
        }
    }
    assert!(longs > 0);
}
