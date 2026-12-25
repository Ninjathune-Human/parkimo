//! Rampe d'accès d'un parc de surface : profil, tracé, cotes et trafic.

use parkimo::acces::{denivele, longueur, Acces, Profil, Trace, RAYON};
use parkimo::conformite::Statut;
use parkimo::geom::{v2, Quad, Region, V2};
use parkimo::giration::kinematics::{Pose, Profile};
use parkimo::giration::planner::{Costs, Outcome, Search};
use parkimo::giration::scene::{KerbProfile, Obstacle, ObstacleKind, Scene};
use parkimo::giration::vehicle::Vehicle;
use parkimo::model::{Layout, Site, P2};
use parkimo::plateforme::{Calage, Plateforme, PlateformeOut};
use parkimo::relief::Relief;
use parkimo::terrasses::{chercher, niveau, MUR};
use std::f64::consts::{PI, TAU};

fn pt(p: P2) -> V2 {
    v2(p[0], p[1])
}

/// Parcelle rectangulaire de `l` × `p` sur un versant de pente `pente` montant vers le nord, entrée au milieu
/// du côté sud (`haut` faux : la voie est en bas) ou nord.
fn site(l: f64, p: f64, pente: f64, haut: bool, g: Plateforme) -> Site {
    let mut s: Site = serde_json::from_slice(&std::fs::read("scenarios/rect.json").unwrap()).unwrap();
    s.parcel = vec![[0.0, 0.0], [l, 0.0], [l, p], [0.0, p]];
    s.setbacks = vec![2.0; 4];
    s.entries.truncate(1);
    (s.entries[0].edge, s.entries[0].t) = (if haut { 2 } else { 0 }, 0.5);
    let nx = l as usize + 21;
    let z = (0..nx * (p as usize + 21)).map(|k| (5000.0 + 100.0 * pente * (k / nx) as f64) as i32).collect();
    s.relief = Some(Relief { source: "LiDAR HD".into(), o: [-10.0, -10.0], pas: [1.0, 1.0], nx, base: 100.0, z });
    s.plateforme = Plateforme { acces: true, ..g };
    s
}

fn plan(s: &Site) -> (Site, Layout, PlateformeOut) {
    let pose = chercher(s);
    let mut s = Site { coupes: pose.coupes, acces: pose.acces, tenir: true, ..s.clone() };
    s.params.turns = false;
    let lay = parkimo::solve(&s);
    let p = lay.plateforme.clone().unwrap();
    (s, lay, p)
}

#[test]
fn profil() {
    for descend in [true, false] {
        for h in [0.4, 1.0, 2.5, 6.0, 10.0] {
            let l = longueur(h, 0.18, descend);
            assert!(denivele(l, 0.18, descend) >= h - 1e-6, "{h}");
            let l = l.max(12.0);
            let p = Profil::new(l, h, descend);
            assert!(p.pente <= 0.18 + 1e-6 && p.a(0.0) == 0.0 && (p.a(l) - h).abs() < 1e-6, "{h} : {} {}", p.pente, p.a(l));
            // Elle finit par un raccord : presque à plat sur le dernier demi-mètre.
            assert!(l > 12.0 && (h - p.a(l - 0.5)) < 0.02 || l == 12.0, "{h} : {}", h - p.a(l - 0.5));
            // 4 m à 5 % au plus, jamais plus raide que la pente annoncée, sans marche ni contre-pente.
            let z: Vec<f64> = (0..=(l / 0.1) as usize).map(|i| p.a(0.1 * i as f64)).collect();
            assert!(p.a(4.0) <= 0.2 + 1e-9);
            assert!(z.windows(2).all(|w| w[1] >= w[0] - 1e-9 && w[1] - w[0] <= 0.1 * p.pente + 1e-6), "{h}");
        }
    }
    // À toutes les longueurs, le raccord du bout reste.
    for l in (0..200).map(|k| 14.0 + 0.23 * k as f64) {
        let h = 0.93 * denivele(l, 0.18, true);
        assert!(h - Profil::new(l, h, true).a(l - 0.5) < 0.02, "{l}");
    }
    // Trop court : la pente annoncée dépasse la norme.
    assert!(Profil::new(12.0, 3.0, true).pente > 0.18);
}

/// Droite, virage au rayon de la norme, droite : longueurs, élargissement en courbe, emprise continue.
#[test]
fn trace() {
    let s = site(100.0, 60.0, 0.10, false, Plateforme::default());
    let t = Trace::new(&s, Acces { l1: 10.0, sens: [1.0, 0.0], l: 50.0, cote: 1.0, voie: true }).unwrap();
    assert!(t.axe.windows(2).all(|w| ((w[1] - w[0]).len() - t.pas).abs() < 0.02));
    let arc = RAYON * PI / 2.0;
    let bout = t.bout();
    assert!((bout.x - (50.0 + RAYON + 40.0 - arc)).abs() < 1e-6 && (bout.y - (10.0 + RAYON)).abs() < 1e-6, "{bout:?}");
    // Virage à droite : 3,50 m pour la voie intérieure, 3,00 m pour l'autre ; 2,75 m en ligne droite.
    let i = ((10.0 + arc / 2.0) / t.pas).round() as usize;
    assert!((t.demi[i][1] - 3.5).abs() < 1e-9 && (t.demi[i][0] - 3.0).abs() < 1e-9 && t.demi[0] == [2.75; 2] && t.demi[t.demi.len() - 1] == [2.75; 2]);
    for (i, p) in t.axe.iter().enumerate() {
        assert!((t.abscisse(*p).unwrap() - t.pas * i as f64).abs() < 0.05);
    }
}

/// Voie en haut ou en bas, un ou deux niveaux : l'entrée est à la cote de la voie, la rampe la relie au niveau.
#[test]
fn la_rampe_rejoint_la_voie() {
    let mut vus = [0; 2];
    for (l, p, pente, haut, n) in [(100.0, 60.0, 0.10, false, 1), (100.0, 60.0, 0.10, true, 1), (90.0, 45.0, 0.15, true, 1), (120.0, 80.0, 0.12, true, 2), (120.0, 80.0, 0.12, false, 2)] {
        let nom = format!("{l} {p} {pente} {haut} {n}");
        let (s, lay, x) = plan(&site(l, p, pente, haut, Plateforme { niveaux: n, ..Default::default() }));
        let Some(a) = &x.acces else { panic!("{nom} : {:?}", lay.warnings) };
        vus[n as usize - 1] += 1;
        assert!(a.pente <= 0.18 + 1e-9 && a.pente > 0.05, "{nom} : {}", a.pente);
        assert!(x.entrees[0].ecart.abs() < 0.02, "{nom} : {:?}", x.entrees);
        assert_eq!(lay.constats.iter().find(|c| c.code == "nf.acces.raccord").unwrap().statut, Statut::Conforme);
        assert_eq!(lay.constats.iter().find(|c| c.code == "nf.rampe.pente").unwrap().statut, Statut::Conforme);
        // Dans l'axe de la voie intérieure, plus court que celui de la rampe en courbe, 18 % au plus partout.
        let u = Trace::new(&s, a.acces).unwrap();
        for i in 1..a.axe.len() {
            let courbe = if u.dir[i].dot(u.dir[i - 1]) < 1.0 - 1e-6 { (RAYON - 1.75) / RAYON } else { 1.0 };
            let pente = (a.axe[i][2] - a.axe[i - 1][2]).abs() / (u.pas * courbe);
            assert!(pente < 0.185, "{nom} : {pente} au point {i}");
        }
        // Du niveau de la voie à celui du parc, dans un seul sens.
        let (z0, z1) = (a.axe[0][2], a.axe[a.axe.len() - 1][2]);
        assert!((z0 - x.entrees[0].voie).abs() < 0.011 && (z0 > z1) == haut, "{nom}");
        assert!(a.axe.windows(2).all(|w| (w[1][2] <= w[0][2] + 1e-3) == haut || (w[1][2] - w[0][2]).abs() < 2e-3), "{nom}");
        let t = Trace::new(&s, a.acces).unwrap();
        let bout = t.bout();
        let (cote, repere) = x.niveaux.get(niveau(&s.coupes, bout)).map_or((x.cote, x.repere), |n| (n.cote, n.repere));
        let sol = cote + (bout.x - repere[0]) * x.montee[0] + (bout.y - repere[1]) * x.montee[1];
        assert!((sol - z1).abs() < 0.02, "{nom} : {sol} {z1}");
        // Dans la parcelle, sans place dessus ni sur son palier ; les murs sont positifs.
        let parcelle = Region::new(vec![s.parcel.iter().map(|q| pt(*q)).collect()]);
        let emprise = t.emprise(MUR);
        assert!(emprise.iter().skip(2).chain([&t.palier(&s.params)]).all(|q| parcelle.contains_quad(&q.shrink(0.05), 0.02)), "{nom}");
        for st in &lay.stalls {
            let q = Quad(st.q.map(pt)).shrink(0.03);
            assert!(!emprise.iter().chain([&t.palier(&s.params)]).any(|e| e.overlaps(&q)), "{nom} : place sur la rampe");
        }
        assert!(a.murs.iter().flatten().all(|m| m[2] >= m[3]) && a.hauteur > 0.3, "{nom}");
        assert!(lay.metrics.stalls > 40 && (x.deblai - x.remblai).abs() < 0.35 * x.deblai.max(x.remblai), "{nom} : {} places, {} {}", lay.metrics.stalls, x.deblai, x.remblai);
    }
    assert_eq!(vus, [3, 2]);
}

/// Sans écart à rattraper, ou si le niveau est calé sur la voie, il n'y a pas de rampe.
#[test]
fn sans_objet() {
    for s in [
        site(100.0, 60.0, 0.01, false, Plateforme::default()),
        site(100.0, 60.0, 0.10, false, Plateforme { calage: Calage::Entree, ..Default::default() }),
        Site { relief: None, ..site(100.0, 60.0, 0.10, false, Plateforme::default()) },
        Site { entries: Vec::new(), ..site(100.0, 60.0, 0.10, false, Plateforme::default()) },
    ] {
        assert!(chercher(&s).acces.is_none() && parkimo::solve(&s).metrics.stalls > 40);
    }
    // Désactivée : l'écart reste signalé.
    let mut s = site(100.0, 60.0, 0.10, true, Plateforme::default());
    s.plateforme.acces = false;
    let lay = parkimo::solve(&s);
    assert!(lay.plateforme.unwrap().acces.is_none() && lay.constats.iter().any(|c| c.code == "nf.acces.raccord" && c.statut == Statut::Info));
}

/// Une cote imposée fixe le dénivelé : la rampe s'allonge avec lui, et prend plus de place.
#[test]
fn cote_imposee() {
    let essai = |cote: f64| {
        let (_, lay, p) = plan(&site(100.0, 60.0, 0.10, true, Plateforme { calage: Calage::Imposee, cote, ..Default::default() }));
        (lay.metrics.stalls, p.acces.unwrap())
    };
    // Voie à 157 m environ, au nord.
    let ((n1, a1), (n2, a2)) = (essai(155.0), essai(151.0));
    assert!(a2.acces.l > a1.acces.l + 12.0 && n2 < n1 && a1.pente <= 0.18 && a2.pente <= 0.18, "{n1} {n2} {:?} {:?}", a1.acces, a2.acces);
}

/// La voiture de référence descend de la voie et rejoint celles du parc, et l'inverse, sans reprise, en tenant sa droite.
#[test]
fn la_rampe_se_prend_sans_reprise() {
    for (l, p, pente, haut) in [(100.0, 60.0, 0.10, true), (90.0, 45.0, 0.15, true)] {
        let (s, lay, _) = plan(&site(l, p, pente, haut, Plateforme::default()));
        let t = Trace::new(&s, s.acces.unwrap()).unwrap();
        let v = Vehicle::peugeot_3008();
        let mut obstacles = Scene::from_layout(&s, &lay, &KerbProfile::t2()).obstacles;
        for st in &lay.stalls {
            let c = st.q.iter().fold(v2(0.0, 0.0), |a, q| a + pt(*q) * 0.25);
            let pts = [0, 1, 2, 3, 0].map(|i| { let p = c + (pt(st.q[i]) - c) * 0.88; [p.x, p.y] });
            obstacles.push(Obstacle { kind: ObstacleKind::Car, height: 1.5, pts: pts.to_vec() });
        }
        let scene = Scene::new(obstacles);
        let ecart = |a: f64| { let a = a.rem_euclid(TAU); a.min(TAU - a) };
        let droite = |p: V2, a: f64| Pose { x: p.x + 1.3 * a.sin(), y: p.y - 1.3 * a.cos(), heading: a };
        let passe = |de: Pose, a: Pose, centre: V2, radius: f64| {
            let costs = Costs { forward: 1.0, reverse: 2.0, cusp: 8.0, switch: 0.3, margin: 2.0, collision: None };
            let r = Search { v: &v, profile: Profile::Habile, scene: &scene, margin: 0.15, costs, speed: 5.0 / 3.6, first_reverse: false, forward: true, max_cusps: 0, weight: 1.5, centre: [centre.x, centre.y], radius, max_nodes: 600_000 };
            let but = |p: &Pose| (p.x - a.x).hypot(p.y - a.y) < 2.0 && ecart(p.heading - a.heading) < 0.35;
            matches!(r.run(de, but, |p| (p.x - a.x).hypot(p.y - a.y).max(4.4 * ecart(p.heading - a.heading))), Outcome::Found(_))
        };
        let cap = |i: usize| t.dir[i].y.atan2(t.dir[i].x);
        // La rampe elle-même, virage compris, dans les deux sens.
        let (a, b) = (5, t.axe.len() - 1 - (4.0 / t.pas).ceil() as usize);
        let centre = (t.axe[a] + t.axe[b]) * 0.5;
        assert!(passe(droite(t.axe[a], cap(a)), droite(t.axe[b], cap(b)), centre, 40.0), "{l} {p} : descente");
        assert!(passe(droite(t.axe[b], cap(b) + PI), droite(t.axe[a], cap(a) + PI), centre, 40.0), "{l} {p} : montée");
        // Son arrivée, depuis et vers chaque voie à 16 m.
        let bout = t.bout();
        let mut voies: Vec<(V2, f64)> = Vec::new();
        for w in lay.circulation.axes.iter().flat_map(|a| a.pts.windows(2)) {
            let (p, q) = (pt(w[0]), pt(w[1]));
            let n = ((q - p).len() / 0.5).ceil() as usize;
            for x in (0..n).map(|i| p + (q - p) * (i as f64 / n as f64)) {
                if ((x - bout).len() - 16.0).abs() < 0.4 && t.abscisse(x).is_none() && voies.iter().all(|v| (v.0 - x).len() > 3.0) {
                    voies.push((x, (q - p).y.atan2((q - p).x)));
                }
            }
        }
        assert!(!voies.is_empty());
        // On sort vers chacune ; on entre depuis l'une d'elles au moins, les autres la rejoignent par la boucle du parc.
        let essai = |x: V2, dir: f64, vers: bool| {
            let rampe = droite(t.axe[b], if vers { cap(b) + PI } else { cap(b) });
            [dir, dir + PI].into_iter().any(|a| if vers { passe(droite(x, a), rampe, bout, 24.0) } else { passe(rampe, droite(x, a), bout, 24.0) })
        };
        for &(x, dir) in &voies {
            assert!(essai(x, dir, false), "{l} {p} : sortie vers {:?} depuis le bout {:?}", x - bout, t.acces);
        }
        assert!(voies.iter().any(|&(x, dir)| essai(x, dir, true)), "{l} {p} : aucune entrée dans la rampe {:?}", t.acces);
    }
}

/// Chaque place est atteinte depuis la voie, murs compris ; rendue par la page, la rampe redonne le même plan.
#[test]
fn places_atteintes_et_rampe_rendue() {
    for (l, p, pente, haut, n) in [(60.0, 50.0, 0.2, true, 1), (100.0, 60.0, 0.10, false, 1), (120.0, 80.0, 0.12, true, 2)] {
        let (s, lay, x) = plan(&site(l, p, pente, haut, Plateforme { niveaux: n, ..Default::default() }));
        assert_eq!(lay.metrics.removed_unreachable, 0, "{l} {p} : {:?}", lay.warnings);
        let rendue: Site = Site { acces: serde_json::from_value(serde_json::to_value(x.acces.as_ref().unwrap()).unwrap()).unwrap(), ..s.clone() };
        assert_eq!(rendue.acces, s.acces);
        assert_eq!(parkimo::solve(&rendue).metrics.stalls, lay.metrics.stalls);
        // Un glisser garde la rampe.
        let mut vite = s.clone();
        (vite.params.quick, vite.params.angle_hint) = (true, Some(lay.angle));
        assert_eq!(parkimo::solve(&vite).plateforme.unwrap().acces.unwrap().acces, s.acces.unwrap());
    }
}

/// Scène, murs et contour : le sol s'arrête à la rampe, et ce qui la longe jusqu'à la limite la suit.
#[test]
fn scene_et_murs() {
    let mut s = site(60.0, 50.0, 0.2, true, Plateforme::default());
    s.entries[0].t = 0.12;
    s.params.scene = true;
    let (s, lay, x) = plan(&s);
    let a = x.acces.unwrap();
    let t = Trace::new(&s, a.acces).unwrap();
    let scene = lay.scene.unwrap();
    assert!(scene.rampes.len() == 1 && scene.rampes[0].demi.len() == a.axe.len());
    assert!(!t.restes().is_empty(), "la rampe longe la limite");
    let chaussee = Region::new(vec![{ let mut c: Vec<V2> = a.contour().iter().map(|p| pt(*p)).collect(); if parkimo::geom::signed_area(&c) < 0.0 { c.reverse(); } c }]);
    for v in scene.volumes.iter().filter(|v| v.anneaux.len() == 1) {
        let n = v.anneaux[0].len() as f64;
        let c = v.anneaux[0].iter().fold(v2(0.0, 0.0), |c, q| c + pt(*q) * (1.0 / n));
        assert!(!chaussee.contains(c) || !v.anneaux[0].iter().all(|q| chaussee.contains(pt(*q))), "{:?} sur la rampe", v.matiere);
    }
    // Un mur finit sur la limite là où la rampe s'en éloigne ; il n'y en a pas le long du reste.
    for m in &a.murs {
        for p in m {
            assert!(p[2] >= p[3]);
        }
    }
    assert!(a.murs.iter().any(|m| [m[0], m[m.len() - 1]].iter().any(|p| p[0].abs() < 0.02 || (p[0] - 60.0).abs() < 0.02)), "{:?}", a.murs);
}

#[test]
fn exports() {
    let (s, _, x) = plan(&site(100.0, 60.0, 0.10, true, Plateforme::default()));
    let a = x.acces.unwrap();
    let rect: serde_json::Value = serde_json::from_slice(&std::fs::read("scenarios/rect.json").unwrap()).unwrap();
    let mut d: parkimo::dxf::ExportIn = serde_json::from_value(serde_json::json!({ "site": rect, "crs": "LOCAL" })).unwrap();
    d.site = s;
    let dxf = parkimo::dxf::export(&d).dxf;
    assert!(dxf.contains(&format!("Descente {:.0} %", 100.0 * a.pente)));
    assert_eq!(dxf.matches("  8\nSTR_MUR\n").count(), 2 * a.murs.len());
    assert!(dxf.contains("  8\nPRJ_RAMPES\n"));
}
