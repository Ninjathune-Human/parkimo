//! Parc de surface en niveaux : murs, rampes, cotes, places et trafic.

use parkimo::geom::{v2, Quad, V2};
use parkimo::conformite::Statut;
use parkimo::giration::kinematics::{Pose, Profile};
use parkimo::giration::planner::{Costs, Outcome, Search};
use parkimo::giration::scene::{KerbProfile, Obstacle, ObstacleKind, Scene};
use parkimo::giration::vehicle::Vehicle;
use parkimo::layout::adaptee;
use parkimo::model::{Layout, Site, P2};
use parkimo::plateforme::{Calage, Plateforme, PlateformeOut};
use parkimo::relief::Relief;
use parkimo::terrasses::{chercher, niveau, Coupe};
use std::f64::consts::{PI, TAU};

fn pt(p: P2) -> V2 {
    v2(p[0], p[1])
}

fn milieu(q: &[P2; 4]) -> V2 {
    q.iter().fold(v2(0.0, 0.0), |s, p| s + pt(*p) * 0.25)
}

/// Scénario posé sur un versant plan de pente `pente`, montant vers `cap` (degrés).
fn site(nom: &str, pente: f64, cap: f64, g: Plateforme) -> Site {
    let mut s: Site = serde_json::from_slice(&std::fs::read(format!("scenarios/{nom}.json")).unwrap()).unwrap();
    let bornes = |i: usize| s.parcel.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[i]), b.max(p[i])));
    let ((x0, x1), (y0, y1)) = (bornes(0), bornes(1));
    let (nx, ny) = ((x1 - x0) as usize + 21, (y1 - y0) as usize + 21);
    let (sin, cos) = cap.to_radians().sin_cos();
    let z = (0..nx * ny).map(|k| (20000.0 + 100.0 * pente * ((k % nx) as f64 * cos + (k / nx) as f64 * sin)) as i32).collect();
    s.relief = Some(Relief { source: "LiDAR HD".into(), o: [x0 - 10.0, y0 - 10.0], pas: [1.0, 1.0], nx, base: 100.0, z });
    s.plateforme = g;
    s
}

fn en(niveaux: u32) -> Plateforme {
    Plateforme { niveaux, ..Default::default() }
}

/// Le plan et le site qui porte ses murs et ses rampes.
fn plan(s: &Site) -> (Site, Layout, PlateformeOut) {
    let mut pose = Site { coupes: chercher(s).coupes, tenir: true, ..s.clone() };
    pose.params.turns = false;
    let lay = parkimo::solve(&pose);
    let p = lay.plateforme.clone().unwrap();
    assert_eq!(p.liaisons.iter().map(|l| l.coupe).collect::<Vec<Coupe>>(), pose.coupes);
    (pose, lay, p)
}

/// Ce que tout plan en niveaux respecte.
fn verifier(nom: &str, s: &Site, lay: &Layout, p: &PlateformeOut) {
    let n = s.coupes.len() + 1;
    assert_eq!((p.niveaux.len(), p.niveaux.iter().map(|x| x.places).sum::<usize>()), (n, lay.metrics.stalls), "{nom}");
    assert!(p.niveaux.iter().all(|x| x.places > 0), "{nom} : {:?}", p.niveaux);
    assert!(p.niveaux.windows(2).all(|w| w[0].cote > w[1].cote), "{nom} : {:?}", p.niveaux);
    for (k, st) in lay.stalls.iter().enumerate() {
        let q = Quad(st.q.map(pt)).shrink(0.02);
        for c in &s.coupes {
            assert!(!c.emprises().iter().chain(&c.paliers(&s.params)).any(|e| e.overlaps(&q)), "{nom} : place {k} sur un mur, une rampe ou un palier");
        }
    }
    let parcelle: Vec<V2> = s.parcel.iter().map(|q| pt(*q)).collect();
    for l in &p.liaisons {
        assert!(!l.murs.is_empty() && l.hauteur > 0.0, "{nom}");
        let Some(r) = &l.rampe else { continue };
        assert!(r.pente <= 0.18 + 1e-9 && r.pente > 0.0, "{nom} : rampe à {}", r.pente);
        // La rampe part d'un niveau, arrive à l'autre, et descend tout du long.
        let (a, b) = (r.axe[0], r.axe[r.axe.len() - 1]);
        assert!(r.axe.windows(2).all(|w| w[1][2] <= w[0][2] + 1e-6), "{nom}");
        let plan = |k: usize, q: P2| p.niveaux[k].cote + (0..2).map(|i| (q[i] - p.niveaux[k].repere[i]) * p.montee[i]).sum::<f64>();
        let haut = niveau(&s.coupes, pt([a[0], a[1]]) - pt(l.coupe.sens));
        assert!((a[2] - plan(haut, [a[0], a[1]])).abs() < 0.02 && (b[2] - plan(haut + 1, [b[0], b[1]])).abs() < 0.02, "{nom}");
        // Elle ne sort pas de la parcelle, paliers compris.
        let dedans = parkimo::geom::Region::new(vec![parcelle.clone()]);
        assert!(l.coupe.paliers(&s.params).iter().flat_map(|q| q.shrink(0.05).0).all(|q| dedans.contains(q)), "{nom} : {:?} {:?}", l.coupe, l.coupe.paliers(&s.params));
    }
    // Le sol est partout plus haut d'un côté d'un mur que de l'autre.
    let faux: Vec<_> = p.liaisons.iter().flat_map(|l| l.murs.iter().flatten()).filter(|m| m[2] < m[3] - 0.02).collect();
    assert!(faux.is_empty(), "{nom} : {faux:?} {:?}", p.liaisons);
}

/// Des parcelles, des pentes et des inclinaisons variées : tout plan rendu en niveaux est cohérent.
#[test]
fn niveaux_coherents() {
    let mut vus = [0; 2];
    for nom in ["rect", "ruisseau", "courbe", "etroit", "triangle", "capture45"] {
        for (pente, cap, n, slant) in [(0.06, 90.0, 2, 90.0), (0.12, 200.0, 2, 90.0), (0.12, 60.0, 3, 90.0), (0.10, 90.0, 2, 60.0)] {
            let mut s = site(nom, pente, cap, en(n));
            s.params.slant = slant;
            let (s, lay, p) = plan(&s);
            if s.coupes.is_empty() {
                assert!(lay.warnings.iter().any(|w| w.starts_with("Pas la place")) && p.niveaux.is_empty(), "{nom}");
                continue;
            }
            vus[n as usize - 2] += 1;
            verifier(&format!("{nom} {pente} {cap} {n} {slant}"), &s, &lay, &p);
        }
    }
    assert!(vus[0] >= 6 && vus[1] >= 1, "{vus:?}");
}

/// Une rampe n'est pas un cheminement accessible : les places adaptées restent au niveau de l'entrée.
#[test]
fn places_adaptees_au_niveau_de_l_entree() {
    for cap in [90.0, 270.0] {
        let (s, lay, _) = plan(&site("rect", 0.10, cap, en(2)));
        let e = &s.entries[0];
        let (a, b) = (pt(s.parcel[e.edge]), pt(s.parcel[(e.edge + 1) % s.parcel.len()]));
        let rang = niveau(&s.coupes, a + (b - a) * e.t);
        assert!(!s.coupes.is_empty() && lay.metrics.pmr == lay.metrics.pmr_required);
        assert!(lay.stalls.iter().filter(|x| adaptee(x.k)).all(|x| niveau(&s.coupes, milieu(&x.q)) == rang), "{cap}");
    }
}

#[test]
fn cotes_des_niveaux() {
    let constat = |l: &Layout, code: &str| l.constats.iter().find(|c| c.code == code).cloned().unwrap();
    // Équilibrée : autant de déblai que de remblai, bien moins que sur un seul niveau, et des murs plus bas.
    let base = site("rect", 0.12, 90.0, en(2));
    let (pose, lay, p) = plan(&base);
    let (_, _, un) = plan(&Site { plateforme: en(1), ..base.clone() });
    assert!((p.deblai - p.remblai).abs() < 0.05 * p.deblai && p.deblai < 0.75 * un.deblai, "{} {} {}", p.deblai, p.remblai, un.deblai);
    assert!(p.amont < un.amont - 0.5 && p.aval < un.aval - 0.5 && un.niveaux.is_empty() && un.liaisons.is_empty());
    assert_eq!(constat(&lay, "nf.rampe.pente").statut, Statut::Conforme);

    // Entrée : son niveau est à la cote de la voie, l'autre suit autant que la rampe le permet.
    let (_, lay, e) = plan(&Site { plateforme: Plateforme { calage: Calage::Entree, ..en(2) }, ..base.clone() });
    assert!(e.entrees[0].ecart.abs() < 0.011, "{:?}", e.entrees);
    assert_eq!(constat(&lay, "nf.rampe.pente").statut, Statut::Conforme);

    // Imposée : les deux cotes saisies, même si la rampe devient trop raide ; une seule, et l'autre s'équilibre.
    let impose = |cotes: [Option<f64>; 2]| {
        let lay = parkimo::solve(&Site { plateforme: Plateforme { calage: Calage::Imposee, cote: p.niveaux[0].cote, cotes, ..en(2) }, tenir: true, ..pose.clone() });
        let cotes: Vec<f64> = lay.plateforme.as_ref().unwrap().niveaux.iter().map(|n| n.cote).collect();
        (lay, cotes)
    };
    let (lay, cotes) = impose([Some(p.niveaux[1].cote - 3.0), None]);
    assert!((cotes[0] - cotes[1] - (p.niveaux[0].cote - p.niveaux[1].cote) - 3.0).abs() < 1e-6);
    assert_eq!(constat(&lay, "nf.rampe.pente").statut, Statut::Ecart);
    let (lay, cotes) = impose([None; 2]);
    assert!((cotes[1] - p.niveaux[1].cote).abs() < 0.3, "{cotes:?} {:?}", p.niveaux);
    assert_eq!(constat(&lay, "nf.rampe.pente").statut, Statut::Conforme);
}

/// Une entrée par niveau : un mur droit, sans rampe, et des cotes libres.
#[test]
fn une_entree_par_niveau() {
    let mut s = site("rect", 0.12, 90.0, en(2));
    s.entries = vec![s.entries[0], s.entries[0]];
    (s.entries[0].edge, s.entries[0].t, s.entries[1].edge, s.entries[1].t) = (0, 0.5, 2, 0.5);
    let (s, lay, p) = plan(&s);
    assert!(p.liaisons.len() == 1 && p.liaisons[0].rampe.is_none() && !lay.constats.iter().any(|c| c.code == "nf.rampe.pente"));
    verifier("deux entrées", &s, &lay, &p);
}

/// Ce qui n'est pas un parc de surface sur un relief connu n'a qu'un niveau.
#[test]
fn sans_objet() {
    let s = site("rect", 0.12, 90.0, en(2));
    assert!(chercher(&Site { relief: None, ..s.clone() }).coupes.is_empty());
    let ouvrage = Some(parkimo::ouvrage::Ouvrage { actif: true, ..Default::default() });
    assert!(chercher(&Site { ouvrage, ..s.clone() }).coupes.is_empty());
    // Une parcelle trop petite reste sur un seul niveau, et le dit.
    let petite = Site { parcel: vec![[0.0, 0.0], [24.0, 0.0], [24.0, 24.0], [0.0, 24.0]], ..s };
    let lay = parkimo::solve(&petite);
    assert!(lay.warnings.iter().any(|w| w.starts_with("Pas la place")) && lay.plateforme.unwrap().niveaux.is_empty() && lay.metrics.stalls > 0);
}

/// Pendant un glisser, les murs et les rampes du plan affiché restent en place.
#[test]
fn murs_gardes_pendant_un_glisser() {
    let (mut s, _, _) = plan(&site("rect", 0.12, 90.0, en(2)));
    let coupes = s.coupes.clone();
    s.params.quick = true;
    s.parcel[2][0] += 4.0;
    let p = parkimo::solve(&s).plateforme.unwrap();
    assert_eq!(p.liaisons.iter().map(|l| l.coupe).collect::<Vec<_>>(), coupes);
    // Un autre nombre de niveaux : ils sont cherchés à nouveau.
    s.plateforme.niveaux = 1;
    assert!(parkimo::solve(&s).plateforme.unwrap().liaisons.is_empty());
}

/// La voiture de référence prend chaque rampe sans reprise, depuis les voies de chaque niveau et vers elles,
/// en tenant sa droite, places voisines occupées : même conducteur que le test des places.
#[test]
fn la_rampe_se_prend_sans_reprise() {
    let mut paliers = [false; 2];
    for (nom, pente, cap) in [("rect", 0.12, 200.0), ("etroit", 0.06, 90.0)] {
        let (s, lay, _) = plan(&site(nom, pente, cap, en(2)));
        let v = Vehicle::peugeot_3008();
        let mut obstacles = Scene::from_layout(&s, &lay, &KerbProfile::t2()).obstacles;
        for st in &lay.stalls {
            let c = milieu(&st.q);
            let pts = [0, 1, 2, 3, 0].map(|i| { let p = c + (pt(st.q[i]) - c) * 0.88; [p.x, p.y] });
            obstacles.push(Obstacle { kind: ObstacleKind::Car, height: 1.5, pts: pts.to_vec() });
        }
        let scene = Scene::new(obstacles);
        let c = &s.coupes[0];
        let (sens, b) = (pt(c.sens), c.l / 2.0);
        let cap = sens.y.atan2(sens.x);
        let ecart = |a: f64| { let a = a.rem_euclid(TAU); a.min(TAU - a) };
        for (rang, bout) in c.bouts().into_iter().enumerate() {
            let dehors = sens * if rang == 0 { -1.0 } else { 1.0 };
            paliers[c.voies[rang] as usize] = true;
            // Un point de voie à 12 m du bout de la rampe, sur ce niveau.
            let mut voies: Vec<(V2, f64)> = Vec::new();
            for w in lay.circulation.axes.iter().flat_map(|a| a.pts.windows(2)) {
                let (p, q) = (pt(w[0]), pt(w[1]));
                let n = ((q - p).len() / 0.5).ceil() as usize;
                for x in (0..n).map(|i| p + (q - p) * (i as f64 / n as f64)) {
                    let loin = ((x - bout).len() - 12.0).abs() < 0.4 && c.local(x).0.abs().max(c.local(x).1.abs()) > 2.8;
                    if loin && c.abscisse(x).is_none() && niveau(&s.coupes, x) == rang && voies.iter().all(|v| (v.0 - x).len() > 3.0) {
                        voies.push((x, (q - p).y.atan2((q - p).x)));
                    }
                }
            }
            assert!(!voies.is_empty(), "{nom} {rang}");
            let sur_rampe = bout - dehors * 4.0;
            for (x, dir) in voies {
                for vers in [true, false] {
                    let cap_rampe = if (rang == 0) == vers { cap } else { cap + PI };
                    let droite = |p: V2, a: f64| Pose { x: p.x + 1.3 * a.sin(), y: p.y - 1.3 * a.cos(), heading: a };
                    let passe = [dir, dir + PI].into_iter().any(|a| {
                        let (de, a) = if vers { (droite(x, a), droite(sur_rampe, cap_rampe)) } else { (droite(sur_rampe, cap_rampe), droite(x, a)) };
                        let costs = Costs { forward: 1.0, reverse: 2.0, cusp: 8.0, switch: 0.3, margin: 2.0, collision: None };
                        let r = Search { v: &v, profile: Profile::Habile, scene: &scene, margin: 0.15, costs, speed: 5.0 / 3.6, first_reverse: false, forward: true, max_cusps: 0, weight: 1.5, centre: [bout.x, bout.y], radius: 18.0, max_nodes: 2_000_000 };
                        let but = |p: &Pose| (p.x - a.x).hypot(p.y - a.y) < 2.0 && ecart(p.heading - a.heading) < 0.35;
                        matches!(r.run(de, but, |p| (p.x - a.x).hypot(p.y - a.y).max(4.4 * ecart(p.heading - a.heading))), Outcome::Found(_))
                    });
                    assert!(passe, "{nom}, niveau {rang}, voie en {:?}, {}, rampe de {b}", c.local(x), if vers { "vers la rampe" } else { "depuis la rampe" });
                }
            }
        }
    }
    assert_eq!(paliers, [true; 2]);
}

/// AutoCAD et 3D : murs, rampe et cotes ; chaque morceau de sol est d'un seul niveau.
#[test]
fn exports() {
    let mut s = site("rect", 0.12, 90.0, en(2));
    s.params.scene = true;
    let (s, lay, p) = plan(&s);
    let scene = lay.scene.as_ref().unwrap();
    assert!(scene.rampes.len() == 1 && (scene.rampes[0].largeur - 5.5).abs() < 1e-9);
    for v in &scene.volumes {
        let rangs: Vec<usize> = v.anneaux[0].iter().map(|q| niveau(&s.coupes, pt(*q))).collect();
        assert!(rangs.iter().all(|r| *r == rangs[0]), "{:?}", v.matiere);
    }
    let json = serde_json::to_value(&p).unwrap();
    for cle in ["o", "amont", "sens", "l", "voies", "ecart", "hauteur", "murs", "rampe"] {
        assert!(!json["liaisons"][0][cle].is_null(), "{cle}");
    }
    // Rendues par la page, les coupes redonnent le même plan.
    let rendues: Vec<Coupe> = serde_json::from_value(json["liaisons"].clone()).unwrap();
    assert_eq!(rendues, s.coupes);
}
