//! Parc en plateaux sur un terrain en pente : implantation, rampe, terre et contrôles sur un
//! versant régulier dont la route occupe une plate-forme.

use parkimo::conformite::Statut;
use parkimo::model::{Layout, Site, P2};
use parkimo::pente::{Nature, Parti, PenteOut};
use serde_json::{json, Value};

/// Route est-ouest dans l'axe y = 0, plate-forme de 7 m ; la parcelle est au sud, en contrebas.
/// `pente` : pente du versant ; `miroir` : retourne le site d'ouest en est.
fn site(pente: f64, reglages: Value, miroir: bool) -> Value {
    let sx = |x: f64| if miroir { -x } else { x };
    let (nx, ny, o) = (141usize, 71usize, [-70.0, -50.0]);
    let sol = |x: f64, y: f64| 200.0 + 0.012 * sx(x) + if y < -3.5 { pente * (y + 3.5) } else if y > 3.5 { pente * (y - 3.5) } else { 0.0 };
    let z: Vec<i64> = (0..ny).flat_map(|j| (0..nx).map(move |i| (i, j))).map(|(i, j)| ((sol(o[0] + i as f64, o[1] + j as f64) - 100.0) * 100.0).round() as i64).collect();
    let parcelle = [[-32.0, -4.5], [32.0, -4.5], [34.0, -30.0], [-34.0, -30.0]].map(|[x, y]| [sx(x), y]);
    let mut v = json!({
        "parcel": parcelle, "entries": [{ "edge": 0, "t": 0.5 }],
        "relief": { "source": "LiDAR HD", "o": o, "pas": [1.0, 1.0], "nx": nx, "base": 100.0, "z": z },
        "pente": { "actif": true, "routes": [{ "axe": [[-70.0, 0.0], [0.0, 0.0]], "largeur": 5.0 }, { "axe": [[70.0, 0.0], [0.0, 0.0]], "largeur": 5.0 }] }
    });
    for (k, r) in reglages.as_object().unwrap() {
        v["pente"][k] = r.clone();
    }
    v
}

fn etude(v: Value) -> Layout {
    let s: Site = serde_json::from_value(v).unwrap();
    parkimo::solve(&s)
}

fn pente(l: &Layout) -> &PenteOut {
    l.pente.as_ref().unwrap_or_else(|| panic!("pas de parc : {:?}", l.warnings))
}

fn longueur(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Séparation de deux rectangles par leurs axes : vrai s'ils se recouvrent de plus d'un centimètre.
fn recouvre(a: &[P2; 4], b: &[P2; 4]) -> bool {
    [a, b].iter().all(|q| {
        [0, 1].iter().all(|&i| {
            let l = longueur(q[i], q[i + 1]);
            let n = [(q[i + 1][0] - q[i][0]) / l, (q[i + 1][1] - q[i][1]) / l];
            let etendue = |r: &[P2; 4]| r.iter().map(|p| p[0] * n[0] + p[1] * n[1]).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
            let ((a0, a1), (b0, b1)) = (etendue(a), etendue(b));
            a0 < b1 - 0.01 && b0 < a1 - 0.01
        })
    })
}

#[test]
fn les_partis_sont_etudies_cote_a_cote() {
    let l = etude(site(0.45, json!({}), false));
    let o = pente(&l);
    assert_eq!(o.partis.len(), 4);
    let places: Vec<usize> = o.partis.iter().map(|p| p.places).collect();
    assert_eq!(l.metrics.stalls, *places.iter().max().unwrap(), "sans programme, le plus grand parc : {places:?}");
    assert_eq!(l.metrics.stalls, l.stalls.len());
    // Deux plateaux de 47,75 m : la rampe et son virage prennent le reste des 64 m de façade.
    assert!(l.metrics.stalls >= 60 && pente(&l).longueur >= 42.0, "{places:?}");
}

#[test]
fn les_places_ne_se_chevauchent_pas_et_tiennent_sur_leur_plateau() {
    for parti in ["deux", "balcon", "file", "un"] {
        let l = etude(site(0.45, json!({ "parti": parti }), false));
        let o = pente(&l);
        assert_eq!(serde_json::to_value(o.parti).unwrap(), json!(parti));
        for n in &o.niveaux {
            let q = &l.stalls[n.places[0]..n.places[1]];
            for i in 0..q.len() {
                assert!(recouvre(&q[i].q, &n.dalle), "{parti} {} : place hors du plateau", n.nom);
                assert!(!n.voies.iter().any(|v| recouvre(&q[i].q, v)), "{parti} {} : place sur la voie", n.nom);
                for j in 0..i {
                    assert!(!recouvre(&q[i].q, &q[j].q), "{parti} {} : places {i} et {j}", n.nom);
                }
            }
        }
        assert_eq!(l.metrics.pmr, l.metrics.pmr_required, "{parti}");
        assert!(l.stalls[..o.niveaux[0].places[1]].iter().filter(|s| s.k == 1 || s.k == 3).count() == l.metrics.pmr, "places adaptées de plain-pied");
        assert_eq!((l.metrics.irve, l.metrics.irve_equipped), (l.metrics.irve_required, l.metrics.irve_equipped_required), "{parti}");
        assert!(l.stalls[o.niveaux[0].places[1]..].iter().all(|s| s.k == 0), "{parti} : recharge à l'air libre tant qu'il y a la place");
    }
}

#[test]
fn le_plateau_haut_est_de_plain_pied_et_la_rampe_rejoint_le_bas() {
    let l = etude(site(0.45, json!({ "parti": "deux" }), false));
    let o = pente(&l);
    assert!(o.ecart_route < 0.05, "{}", o.ecart_route);
    assert!(o.devers <= 0.02);
    let r = o.rampe.as_ref().expect("rampe");
    assert!(r.pente <= 0.18 && r.pente > 0.08, "{}", r.pente);
    let (depart, arrivee) = (r.axe[0], r.axe[r.axe.len() - 1]);
    assert!((depart[1].abs() - 2.5).abs() < 0.05, "départ au bord de la chaussée : {depart:?}");
    assert!((r.altitudes[0] - (200.0 + 0.012 * depart[0])).abs() < 0.02);
    // Arrivée sur l'axe de la voie basse, à son altitude.
    let bas = &o.niveaux[1];
    let v = &bas.voies[0];
    let milieu = [(v[0][0] + v[3][0]) / 2.0, (v[0][1] + v[3][1]) / 2.0];
    assert!(longueur(arrivee, milieu) < 4.01, "{arrivee:?} {milieu:?}");
    let attendue = (bas.altitudes[0] + bas.altitudes[3]) / 2.0;
    assert!((r.altitudes[r.altitudes.len() - 1] - attendue).abs() < 0.02);
    // Jamais plus raide que la pente annoncée, ni remontante.
    for (z, p) in r.altitudes.windows(2).zip(r.axe.windows(2)) {
        let pente = (z[0] - z[1]) / longueur(p[0], p[1]);
        assert!(pente > -0.03 && pente < r.pente + 0.03, "{pente}");
    }
    assert!((o.etage - o.niveaux[0].poutre) >= 2.2);
    let ecarts: Vec<&str> = l.constats.iter().filter(|c| c.statut == Statut::Ecart).map(|c| c.code.as_str()).collect();
    assert!(ecarts.is_empty(), "{ecarts:?}");
}

/// Un site retourné d'ouest en est donne le même parc, rampe comprise.
#[test]
fn un_site_en_miroir_donne_le_meme_parc() {
    for parti in ["deux", "file"] {
        let r = json!({ "parti": parti, "places": 40 });
        let (a, b) = (etude(site(0.45, r.clone(), false)), etude(site(0.45, r, true)));
        let (a, b) = (pente(&a), pente(&b));
        assert_eq!(a.longueur, b.longueur);
        for (x, y, quoi) in [(a.hauteur, b.hauteur, "hauteur"), (a.deblai, b.deblai, "déblai"), (a.rampe.as_ref().unwrap().longueur, b.rampe.as_ref().unwrap().longueur, "rampe")] {
            assert!((x - y).abs() <= 0.03 * x.max(1.0) + 0.05, "{parti}, {quoi} : {x} et {y}");
        }
    }
}

#[test]
fn le_programme_arrete_la_file() {
    let v = site(0.45, json!({ "places": 46 }), false);
    let l = etude(v);
    let o = pente(&l);
    let tiennent: Vec<_> = o.partis.iter().filter(|p| p.places >= 46).collect();
    assert!(tiennent.len() >= 2);
    // Le moins de plancher parmi ceux qui tiennent le programme.
    let min = tiennent.iter().map(|p| p.surface).fold(f64::MAX, f64::min);
    assert_eq!(o.surface, min);
    assert!(l.metrics.stalls < 56, "file plus longue que nécessaire : {}", l.metrics.stalls);
}

#[test]
fn le_recul_eloigne_des_voisins_mais_pas_de_la_route() {
    let bord = |recul: f64| {
        let l = etude(site(0.45, json!({ "recul": recul, "parti": "un" }), false));
        let o = pente(&l).clone();
        let d = o.niveaux[0].dalle;
        // Coins en aval : distance aux côtés ouest et est de la parcelle, presque verticaux, et au fond.
        let cote = d[2..].iter().map(|q| (32.0 + 2.0 * (-4.5 - q[1]) / 25.5) - q[0].abs()).fold(f64::MAX, f64::min);
        let fond = d.iter().map(|q| q[1] + 30.0).fold(f64::MAX, f64::min);
        (cote.min(fond), o.recul, l.metrics.stalls, d.iter().map(|q| q[1]).fold(f64::MIN, f64::max))
    };
    let (d0, _, n0, haut0) = bord(0.0);
    let (d3, recul, n3, haut3) = bord(3.0);
    assert!(d0 > -0.01 && d3 > 2.98 && recul >= 2.99, "{d0} {d3} {recul}");
    assert!(n3 < n0, "{n3} {n0}");
    // La file reste au bord de la route élargie à 6 m : 3,50 m de l'axe.
    assert!((haut0 + 3.5).abs() < 0.3 && (haut3 + 3.5).abs() < 0.3, "{haut0} {haut3}");
}

#[test]
fn la_hauteur_admise_fait_descendre_le_niveau_bas() {
    let libre = etude(site(0.45, json!({ "parti": "balcon", "places": 40 }), false));
    let h = pente(&libre).hauteur;
    let limite = etude(site(0.45, json!({ "parti": "balcon", "places": 40, "hauteur": h - 0.6 }), false));
    let (a, b) = (pente(&libre), pente(&limite));
    assert!(b.hauteur <= h - 0.6 + 0.01, "{} pour {}", b.hauteur, h - 0.6);
    assert!(b.etage > a.etage && b.deblai > a.deblai);
    let c = limite.constats.iter().find(|c| c.code == "plu.hauteur").unwrap();
    assert_eq!(c.statut, Statut::Conforme);
    // Deux plateaux superposés : rien à gagner, l'écart est dit.
    let deux = etude(site(0.45, json!({ "parti": "deux", "hauteur": 4.0 }), false));
    assert_eq!(deux.constats.iter().find(|c| c.code == "plu.hauteur").unwrap().statut, Statut::Ecart);
}

/// Sur un terrain plat, la terre d'un seul plateau est l'épaisseur de ses poutres et de la fouille.
#[test]
fn la_terre_se_verifie_a_la_main() {
    let l = etude(site(0.0, json!({ "parti": "un", "places": 30 }), false));
    let o = pente(&l);
    let attendu = o.surface * (o.niveaux[0].poutre + 0.15 + 0.01 * o.niveaux[0].largeur / 2.0);
    assert!((o.deblai - attendu).abs() < 0.06 * attendu, "{} pour {attendu}", o.deblai);
    assert!(o.hauteur < 0.9, "{}", o.hauteur);
}

#[test]
fn sans_trace_de_route_le_parc_longe_la_parcelle() {
    let mut v = site(0.45, json!({ "parti": "deux" }), false);
    v["pente"]["routes"] = json!([]);
    let l = etude(v);
    let o = pente(&l);
    let haut = o.niveaux[0].dalle.iter().map(|q| q[1]).fold(f64::MIN, f64::max);
    assert!((haut + 4.5).abs() < 0.2, "{haut}");
    assert!(l.metrics.stalls >= 60, "{}", l.metrics.stalls);
}

#[test]
fn sans_relief_l_etude_le_dit() {
    let mut v = site(0.45, json!({}), false);
    v["relief"] = Value::Null;
    let l = etude(v);
    assert!(l.stalls.is_empty() && l.pente.is_none());
    assert!(l.warnings[0].contains("Relief inconnu"), "{:?}", l.warnings);
}

/// Un petit bâtiment sur la rampe ou sous un plateau les fait passer ailleurs, même s'il tient
/// entre leurs bords.
#[test]
fn le_parc_evite_les_batiments() {
    let r = json!({ "parti": "deux", "places": 46 });
    let libre = etude(site(0.45, r.clone(), false));
    let o = pente(&libre);
    let axe = &o.rampe.as_ref().unwrap().axe;
    let d = o.niveaux[0].dalle;
    for m in [axe[axe.len() / 2], [(d[0][0] + d[2][0]) / 2.0, (d[0][1] + d[2][1]) / 2.0]] {
        let mut v = site(0.45, r.clone(), false);
        v["pente"]["batis"] = json!([[[m[0] - 1.0, m[1] - 1.0], [m[0] + 1.0, m[1] - 1.0], [m[0] + 1.0, m[1] + 1.0], [m[0] - 1.0, m[1] + 1.0]]]);
        let l = etude(v);
        let o = pente(&l);
        assert!(o.rampe.as_ref().unwrap().axe.iter().all(|q| longueur(*q, m) > 3.5), "rampe sur le bâtiment");
        let carre = [[m[0] - 1.0, m[1] - 1.0], [m[0] + 1.0, m[1] - 1.0], [m[0] + 1.0, m[1] + 1.0], [m[0] - 1.0, m[1] + 1.0]];
        assert!(!recouvre(&o.niveaux[0].dalle, &carre), "plateau sur le bâtiment");
    }
}

#[test]
fn les_coupes_montrent_le_terrain_et_l_ouvrage() {
    let l = etude(site(0.45, json!({ "parti": "balcon" }), false));
    let o = pente(&l);
    let portiques = ((o.longueur - 2.75) / o.trame).round() as usize + 1;
    assert_eq!(o.coupes.len(), portiques);
    for c in &o.coupes {
        // Le terrain fini n'est jamais au-dessus du naturel, ni des poutres.
        let [large, z0, _, poutre] = c.plateaux[1];
        assert!(c.fini.len() > 60 && c.fini[c.fini.len() - 1][0] <= large);
        for f in &c.fini {
            let n = c.naturel.iter().find(|n| n[0] == f[0]).unwrap();
            assert!(f[1] <= n[1] + 1e-9);
            assert!(f[1] <= z0 - poutre - 0.1);
        }
        assert_eq!(c.plateaux.len(), 2);
        assert!(c.mur[1] - c.mur[0] > 2.0);
        assert!(c.poteaux.iter().all(|p| p[0] < large && p[2] > p[1]));
        assert!(c.limite.is_some());
        // Tout le dessin tient dans son cadre ; une voiture par rangée, avec ses deux roues.
        let [x0, y0, x1, y1] = c.cadre;
        for q in c.dessin.iter().flat_map(|t| &t.p).chain(c.textes.iter().map(|t| &t.p)) {
            assert!(q[0] >= x0 - 0.01 && q[0] <= x1 + 0.01 && q[1] >= y0 - 0.01 && q[1] <= y1 + 0.01, "{q:?} hors de {:?}", c.cadre);
        }
        assert_eq!(c.dessin.iter().filter(|t| t.c == Nature::Voiture).count(), 3 * 3);
    }
    let max = o.coupes.iter().map(|c| c.facade).fold(0.0, f64::max);
    assert!((max - o.hauteur).abs() < 0.15, "{max} {}", o.hauteur);
}

/// Toutes les places précâblées, places adaptées comprises.
#[test]
fn la_recharge_peut_couvrir_tout_le_parc() {
    let mut v = site(0.45, json!({}), false);
    v["params"] = json!({ "irve_ratio": 1.0, "pmr_ratio": 0.05 });
    let l = etude(v);
    assert!(l.metrics.pmr > 1);
    assert_eq!((l.metrics.irve, l.metrics.irve_required), (l.metrics.stalls, l.metrics.stalls));
}

/// Devant une route à 7 %, un plateau tenu à 2 % s'en écarte : les places ne se prennent plus depuis
/// elle, et le parc conseillé a sa voie.
#[test]
fn une_route_raide_ecarte_les_rangees_prises_depuis_elle() {
    let mut v = site(0.45, json!({ "places": 30 }), false);
    let (nx, x0) = (141, -70.0);
    let z: Vec<i64> = v["relief"]["z"].as_array().unwrap().iter().enumerate().map(|(k, z)| z.as_i64().unwrap() + (5.8 * ((k % nx) as f64 + x0)).round() as i64).collect();
    v["relief"]["z"] = json!(z);
    let l = etude(v);
    let o = pente(&l);
    assert!(o.ecart_route > 0.3, "{}", o.ecart_route);
    for p in &o.partis {
        let prise_depuis_la_route = matches!(serde_json::to_value(p.parti).unwrap().as_str(), Some("balcon" | "file"));
        assert_eq!(p.manques.contains(&"route"), prise_depuis_la_route, "{p:?}");
    }
    assert!(!o.niveaux[0].voies.is_empty());
    assert_eq!(l.constats.iter().find(|c| c.code == "projet.plain_pied").unwrap().statut, Statut::Info);
}

/// Un parti qui ne tient nulle part garde sa ligne au bilan : sur une bande de terrain peu profonde,
/// seuls restent les plateaux étroits.
#[test]
fn un_parti_qui_ne_tient_pas_est_dit() {
    let mut v = site(0.3, json!({}), false);
    v["parcel"] = json!([[-32.0, -4.5], [32.0, -4.5], [32.0, -17.5], [-32.0, -17.5]]);
    let l = etude(v);
    let o = pente(&l);
    assert_eq!(o.partis.len(), 4);
    let deux = &o.partis[0];
    assert_eq!((deux.places, deux.manques.as_slice()), (0, &["terrain"][..]));
    assert!(o.partis.iter().any(|p| p.conseille && p.places > 20 && p.manques.is_empty()), "{:?}", o.partis);
}

/// Un accès posé loin de toute route revient sur celle qui borde la parcelle par le haut ; posé sur
/// une route, il y reste.
#[test]
fn l_acces_se_pose_sur_la_route_du_haut() {
    let mut v = site(0.45, json!({ "parti": "un" }), false);
    v["entries"] = json!([{ "edge": 1, "t": 0.5 }]);
    let basse = json!({ "axe": [[-70.0, -33.0], [70.0, -33.0]], "largeur": 3.0 });
    v["pente"]["routes"].as_array_mut().unwrap().push(basse);
    let l = etude(v.clone());
    assert_eq!(pente(&l).acces, [0.0, -4.5]);
    assert_eq!(pente(&l).route[0], 5.0);
    v["entries"] = json!([{ "edge": 2, "t": 0.5 }]);
    let l = etude(v);
    assert_eq!(pente(&l).acces, [0.0, -30.0]);
    assert!(l.warnings.iter().any(|w| w.contains("monte depuis la route")), "{:?}", l.warnings);
}

/// Une bande cadastrée entre la parcelle et la route ne barre pas l'accès : le parc est le même
/// qu'elle soit voisine, comprise dans l'étude ou absente, et son emprise est signalée. Une vraie
/// parcelle voisine, elle, reste intacte.
#[test]
fn une_bande_cadastree_ne_barre_pas_l_acces() {
    let r = json!({ "places": 50 });
    let bande = [[-32.0, -4.5], [-32.0, -0.5], [32.0, -0.5], [32.0, -4.5]];
    let voisin = |x: f64| json!({ "nom": "A 8", "contour": [[x * 32.0, -4.5], [x * 34.0, -30.0], [x * 60.0, -30.0], [x * 60.0, -4.5]] });
    let seule = etude(site(0.45, r.clone(), false));
    let mut v = site(0.45, r.clone(), false);
    v["pente"]["voisins"] = json!([voisin(-1.0), { "nom": "A 12", "contour": bande }, voisin(1.0)]);
    let bordee = etude(v);
    let mut v = site(0.45, r, false);
    v["parcel"] = json!([[-32.0, -0.5], [32.0, -0.5], [32.0, -4.5], [34.0, -30.0], [-34.0, -30.0], [-32.0, -4.5]]);
    v["pente"]["voisins"] = json!([voisin(-1.0), voisin(1.0)]);
    let reunie = etude(v);
    let partis = |l: &Layout| pente(l).partis.iter().map(|p| p.places).collect::<Vec<_>>();
    assert_eq!(partis(&seule), partis(&bordee));
    assert_eq!(partis(&seule), partis(&reunie));
    let c = |l: &Layout| l.constats.iter().find(|c| c.code == "projet.emprise").map(|c| c.detail.clone());
    let noms: Vec<String> = pente(&bordee).emprises.iter().map(|e| e.0.clone()).collect();
    assert_eq!(noms, ["A 12"]);
    assert!(c(&bordee).unwrap().starts_with("A 12 ("));
    assert_eq!((c(&seule), c(&reunie)), (None, None));
}

/// Export AutoCAD : le niveau bas a ses calques, chaque place est à son altitude, et chaque portique
/// a sa coupe.
#[test]
fn l_export_autocad_separe_les_niveaux_et_dessine_les_coupes() {
    let v = site(0.45, json!({ "parti": "balcon" }), false);
    let l = etude(v.clone());
    let o = pente(&l);
    let dxf = parkimo::dxf::export(&serde_json::from_value(json!({ "site": v })).unwrap()).dxf;
    let entites: Vec<&str> = dxf.split("\n  0\n").collect();
    let sur = |calque: &str| entites.iter().filter(|e| e.starts_with("LWPOLYLINE") && e.contains(&format!("\n  8\n{calque}\n"))).copied().collect::<Vec<_>>();
    let (haut, bas) = (&o.niveaux[0], &o.niveaux[1]);
    assert_eq!(sur("PRJ_PLACES_BAS").len(), bas.places[1] - bas.places[0]);
    let hautes: usize = ["PRJ_PLACES", "PRJ_PLACES_PMR", "PRJ_PLACES_IRVE", "PRJ_PLACES_IRVE_EQ"].iter().map(|c| sur(c).len()).sum();
    assert_eq!(hautes, haut.places[1] + 1, "les places du haut, et la bande de transfert");
    let altitude = |e: &str| -> f64 { e.split("\n 38\n").nth(1).unwrap().lines().next().unwrap().parse().unwrap() };
    let entre = |z: f64, n: &parkimo::pente::NiveauOut| n.altitudes.iter().fold(f64::MAX, |a, &b| a.min(b)) - 0.01 <= z && z <= n.altitudes.iter().fold(f64::MIN, |a, &b| a.max(b)) + 0.01;
    assert!(sur("PRJ_PLACES").iter().all(|e| entre(altitude(e), haut)));
    assert!(sur("PRJ_PLACES_BAS").iter().all(|e| entre(altitude(e), bas)));
    assert_eq!(dxf.matches("Coupe au portique").count(), o.coupes.len());
    assert_eq!(sur("COU_NATUREL").len(), o.coupes.len());
}

/// La scène 3D reprend le parc : mêmes places, à la cote de leur plateau, hauteur libre sous les
/// poutres, poteaux jusqu'à elles, sol jamais au-dessus du terrain naturel.
#[test]
fn la_scene_3d_reprend_le_parc() {
    use parkimo::scene::Matiere;
    for parti in ["deux", "balcon", "file", "un"] {
        let mut v = site(0.45, json!({ "parti": parti }), false);
        assert!(etude(v.clone()).scene.is_none(), "la scène n'est décrite que sur demande");
        v["params"]["scene"] = json!(true);
        let l = etude(v);
        let (o, s) = (pente(&l), l.scene.as_ref().unwrap());
        assert!(s.ngf);
        assert_eq!(s.places.len(), l.stalls.len());
        let n = o.niveaux.len();
        for (i, (p, st)) in s.places.iter().zip(&l.stalls).enumerate() {
            assert_eq!((p.q, p.k, p.borne), (st.q, st.k, st.e));
            let k = o.niveaux.iter().position(|x| (x.places[0]..x.places[1]).contains(&i)).unwrap();
            assert_eq!(p.niveau as usize, n - 1 - k);
            let (bas, haut) = o.niveaux[k].altitudes.iter().fold((f64::MAX, f64::MIN), |(a, b), &z| (a.min(z), b.max(z)));
            assert!(p.z.iter().all(|&z| z > bas - 0.02 && z < haut + 0.03), "{parti} place {i} : {:?} hors de {bas} à {haut}", p.z);
        }
        assert_eq!(s.niveaux.len(), n);
        assert!(s.niveaux.windows(2).all(|w| (w[1].z - w[0].z - o.etage).abs() < 0.02));
        let de = |m: Matiere, niveau: u32| s.blocs.iter().filter(move |b| b.matiere == m && b.niveau == niveau);
        let moyenne = |q: &[[f64; 3]; 4]| q.iter().map(|p| p[2]).sum::<f64>() / 4.0;
        for m in s.blocs.iter() {
            assert!(moyenne(&m.haut) > moyenne(&m.bas) && m.bas.iter().chain(&m.haut).flatten().all(|x| x.is_finite()), "{parti} : {m:?}");
        }
        let poutres = de(Matiere::Poutre, n as u32 - 1).count();
        assert_eq!(poutres, o.coupes.len() + o.blocs - 1, "une poutre par portique, deux aux joints");
        assert!(de(Matiere::Poteau, 0).count() >= o.poteaux.len());
        if n == 2 {
            // Poteaux du niveau bas : du plateau aux poutres, soit la hauteur libre au moins.
            assert!(de(Matiere::Poteau, 1).count() > 0);
            assert!(de(Matiere::Poteau, 1).all(|b| moyenne(&b.haut) - moyenne(&b.bas) >= 2.20 - 1e-6), "{parti}");
        }
        for t in s.nappes.iter().filter(|t| t.matiere == Matiere::Terre) {
            assert_eq!(t.points.len() % t.nx, 0);
        }
        assert_eq!(s.vides.len(), 2 + o.rampe.is_some() as usize);
        assert!(s.haut >= o.niveaux[0].altitudes.iter().copied().fold(f64::MIN, f64::max));
    }
}

#[test]
fn la_rampe_suit_sa_pente_maximale_et_son_trottoir() {
    let largeur = |o: &PenteOut| { let c = &o.rampe.as_ref().unwrap().contour; longueur(c[0], c[c.len() - 1]) };
    let base = etude(site(0.45, json!({ "parti": "deux" }), false));
    let large = etude(site(0.45, json!({ "parti": "deux", "trottoir": 1.4 }), false));
    assert!((largeur(pente(&large)) - largeur(pente(&base)) - 0.5).abs() < 0.02, "{} {}", largeur(pente(&base)), largeur(pente(&large)));
    let douce = etude(site(0.45, json!({ "parti": "deux", "rampe_max": 0.12 }), false));
    match &pente(&douce).rampe {
        Some(r) => assert!(r.pente <= 0.1201, "{}", r.pente),
        None => assert!(!douce.warnings.is_empty()),
    }
}

#[test]
fn l_etage_et_les_poteaux_suivent_les_reglages() {
    let base = etude(site(0.45, json!({ "parti": "deux" }), false));
    let haut = etude(site(0.45, json!({ "parti": "deux", "etage": 3.6, "poteau": 0.5 }), false));
    let bas = etude(site(0.45, json!({ "parti": "deux", "etage": 2.0 }), false));
    assert!((pente(&haut).etage - 3.6).abs() < 1e-6);
    assert_eq!(pente(&bas).etage, pente(&base).etage, "jamais sous 2,20 m libres");
}

/// La position donnée par le concepteur est tenue : le parc s'y pose, y reste au calcul suivant, et
/// un bout tiré ne fait pas bouger l'autre.
/// Où qu'on tire la façade le long de la route, le type de plateaux choisi trouve sa place la plus proche, et y reste.
#[test]
fn le_type_de_plateaux_suit_la_position_donnee() {
    let deux = |f: Value| {
        let l = etude(site(0.45, json!({ "parti": "deux", "file": f }), false));
        (pente(&l).parti == Some(Parti::Deux)).then(|| pente(&l).file)
    };
    for (x, long, biais) in (0..4).flat_map(|i| (0..4).flat_map(move |j| [-12.0, 0.0, 12.0].map(|b| (-34.0 + 12.0 * i as f64, 20.0 + 12.0 * j as f64, b)))) {
        let a = deux(json!({ "p": [[x, -4.0], [x + long, -4.0 + biais]] }));
        let b = a.and_then(|a| deux(json!({ "p": a })));
        assert!(a.zip(b).is_some_and(|(a, b)| (0..2).all(|k| longueur(a[k], b[k]) < 0.01)), "{x} {long} {biais} : {a:?} {b:?}");
    }
}

/// La route repasse en contrebas de la parcelle : seule la portion que le parc longe le repousse.
#[test]
fn une_route_en_lacet_ne_bloque_pas_le_parc() {
    let lacet = |f: Value| {
        let mut v = site(0.45, json!({ "parti": "un", "file": f }), false);
        v["pente"]["routes"] = json!([{ "axe": [[-70.0, 0.0], [62.0, 0.0], [68.0, -8.0], [68.0, -38.0], [62.0, -46.0], [-70.0, -46.0]], "largeur": 5.0 }]);
        etude(v)
    };
    for f in [Value::Null, json!({ "p": [[-20.0, -4.0], [10.0, -4.0]] }), json!({ "p": [[-20.0, -4.0], [8.0, -9.0]] })] {
        let droite = etude(site(0.45, json!({ "parti": "un", "file": f.clone() }), false));
        let (a, b) = (pente(&droite).file, pente(&lacet(f)).file);
        assert!((0..2).all(|k| longueur(a[k], b[k]) < 0.02), "{a:?} {b:?}");
    }
}

#[test]
fn la_position_donnee_est_tenue() {
    let r = |f: Value| json!({ "parti": "un", "file": f });
    let bouts = |l: &Layout| pente(l).file;
    let voulu = [[-20.0, -4.0], [10.0, -4.0]];
    let l = etude(site(0.45, r(json!({ "p": voulu })), false));
    let a = bouts(&l);
    for k in 0..2 {
        assert!((a[k][0] - voulu[k][0]).abs() < 2.6, "{a:?}");
    }
    assert!((longueur(a[0], a[1]) - pente(&l).longueur).abs() < 0.02);
    // Repris tel quel, il ne bouge plus.
    let b = bouts(&etude(site(0.45, r(json!({ "p": a })), false)));
    for k in 0..2 {
        assert!(longueur(a[k], b[k]) < 0.02, "{a:?} {b:?}");
    }
    // De biais et sur une route coudée non plus, où qu'on l'ait posé.
    let coudee = |f: Value| {
        let mut v = site(0.45, r(f), false);
        v["pente"]["routes"] = json!([{ "axe": [[-70.0, 4.0], [0.0, 0.0], [70.0, 3.0]], "largeur": 5.0 }]);
        etude(v)
    };
    for (x, long, biais) in [(-22.0, 22.0, 0.0), (-20.0, 28.0, -5.0), (-14.0, 24.0, -7.0), (-8.0, 30.0, 4.0), (2.0, 20.0, -3.0)] {
        let l = coudee(json!({ "p": [[x, -4.0], [x + long, -4.0 + biais]] }));
        let a = bouts(&l);
        let b = bouts(&coudee(json!({ "p": a })));
        assert!((0..2).all(|k| longueur(a[k], b[k]) < 0.02), "{x} : {a:?} {b:?}");
    }
    // Le bout droit tiré : le gauche reste, les places suivent.
    let long = etude(site(0.45, r(json!({ "p": [a[0], [a[1][0] + 10.0, a[1][1]]], "fixe": 0 })), false));
    let c = bouts(&long);
    assert!(longueur(a[0], c[0]) < 0.3, "{a:?} {c:?}");
    assert!(c[1][0] > a[1][0] + 7.0 && long.stalls.len() > l.stalls.len());
    // Glissé au-delà de la limite, il s'y arrête sans raccourcir.
    let loin = bouts(&etude(site(0.45, r(json!({ "p": [[a[0][0] + 40.0, a[0][1]], [a[1][0] + 40.0, a[1][1]]] })), false)));
    assert!((longueur(loin[0], loin[1]) - longueur(a[0], a[1])).abs() < 0.05 && loin[1][0] < 34.0, "{loin:?}");
}
