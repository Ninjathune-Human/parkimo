//! Parc enterré : niveaux comptés depuis le sol, rampe d'accès dehors ou dans le parc, sas, recoupements,
//! désenfumage, voie de surface, scène et exports.

use parkimo::conformite::Statut;
use parkimo::geom::{signed_area, v2, Quad, QuadHash, Region, V2};
use parkimo::model::{Layout, Site};
use parkimo::ouvrage::enterre::{self, Acces};
use parkimo::ouvrage::plateau::Implantation;
use parkimo::ouvrage::{bim, EmpriseIn, EnterreOut, Ouvrage, OuvrageOut};
use parkimo::scene::Matiere;

type P2 = [f64; 2];

fn site(nom: &str, regle: impl FnOnce(&mut Ouvrage)) -> Site {
    let mut s: Site = serde_json::from_slice(&std::fs::read(format!("scenarios/{nom}.json")).unwrap()).unwrap();
    let mut o = Ouvrage { actif: true, enterre: true, ..Default::default() };
    regle(&mut o);
    s.ouvrage = Some(o);
    s
}

/// Rectangle de 120 × 80 m, dalle de 80 × 33 m au fond, entrée en bas : la rampe a la place d'être dehors.
fn au_large(niveaux: u32, acces: Acces) -> Site {
    let mut s = site("rect", |o| {
        (o.niveaux, o.acces) = (niveaux, acces);
        o.emprise = Some(EmpriseIn { cx: 62.0, cy: 58.0, w: 80.0, h: 33.0, rot: 0.0, fixe: [0.0, 0.0] });
    });
    s.parcel = vec![[0.0, 0.0], [120.0, 0.0], [120.0, 80.0], [0.0, 80.0]];
    s.setbacks = vec![5.0, 3.0, 3.0, 3.0];
    s.entries.truncate(1);
    (s.entries[0].edge, s.entries[0].t) = (0, 1.0 / 3.0);
    s
}

fn plan(s: &Site) -> (Layout, OuvrageOut, EnterreOut) {
    let lay = parkimo::solve(s);
    let o = lay.ouvrage.clone().unwrap_or_else(|| panic!("{:?}", lay.warnings));
    let e = o.enterre.clone().expect("parc enterré");
    (lay, o, e)
}

fn quad(q: &[P2; 4]) -> Quad {
    Quad(q.map(|p| v2(p[0], p[1])))
}
fn aire(q: &[P2; 4]) -> f64 {
    signed_area(&quad(q).0).abs()
}
fn milieu(q: &[P2; 4]) -> V2 {
    quad(q).center()
}

/// Places d'un niveau : celles du plateau, moins celles qu'il n'a pas, plus les siennes.
fn places(lay: &Layout, o: &OuvrageOut, k: u32) -> Vec<[P2; 4]> {
    let x = o.etages.iter().find(|x| x.id != "surface" && x.de <= k && k <= x.a).unwrap();
    lay.stalls.iter().enumerate().filter(|(i, _)| !x.retirees.contains(i)).map(|(_, s)| s.q).chain(x.seules.iter().copied()).collect()
}

/// Mêmes règles pour tous : rien ne se chevauche à aucun niveau, les comptes s'accordent, chaque cage a son
/// sas, chaque compartiment ses deux gaines.
#[test]
fn rien_ne_se_chevauche_et_les_comptes_s_accordent() {
    for nom in ["rect", "triangle", "courbe", "ruisseau"] {
        for (niveaux, acces) in [(1, Acces::Auto), (2, Acces::Dehors), (4, Acces::Dedans)] {
            let s = site(nom, |o| (o.niveaux, o.acces) = (niveaux, acces));
            let (lay, o, e) = plan(&s);
            let cas = format!("{nom} {niveaux} {acces:?}");
            assert_eq!(o.niveaux, niveaux, "{cas}");
            let mut total = 0;
            for k in 0..niveaux {
                let l = places(&lay, &o, k);
                let x = o.etages.iter().find(|x| x.id != "surface" && x.de <= k && k <= x.a).unwrap();
                assert_eq!(l.len(), x.places, "{cas} : {}", x.nom);
                total += l.len();
                let mut occupe: Vec<[P2; 4]> = l;
                occupe.extend(o.noyaux.iter().map(|n| n.q));
                occupe.extend(e.gaines.iter().map(|a| a.q));
                occupe.extend(o.rampes.iter().filter(|r| r.forme == "droite").map(|r| r.q));
                if k + 1 == niveaux {
                    occupe.extend(e.locaux.iter().map(|a| a.q));
                }
                let mut h = QuadHash::new(6.0);
                for q in &occupe {
                    let q = quad(q).shrink(0.03);
                    assert!(!h.hits(&q), "{cas}, niveau {k} : chevauchement en {:?}", q.center());
                    h.insert(q);
                }
            }
            assert_eq!(lay.metrics.stalls, total, "{cas}");
            assert!(lay.metrics.pmr >= lay.metrics.pmr_required && lay.metrics.irve >= lay.metrics.irve_required, "{cas}");
            assert_eq!(lay.metrics.standard + lay.metrics.pmr + lay.metrics.irve - lay.stalls.iter().filter(|s| s.k == 3).count() * niveaux as usize, total, "{cas}");

            // Évacuation à 40 et 25 m, un sas de 3 m² au moins par escalier, l'ascenseur contre un sas.
            let ev = o.evacuation.as_ref().unwrap();
            assert_eq!((ev.limite_deux, ev.limite_un, ev.hors, e.sans_sas), (40.0, 25.0, 0, 0), "{cas}");
            for n in &o.noyaux {
                let voisins = |q: &[P2; 4], r: &[P2; 4]| q.iter().filter(|a| r.iter().any(|b| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.01)).count() == 2;
                if n.ascenseur {
                    assert!(o.noyaux.iter().any(|m| m.sas.is_some_and(|s| voisins(&s, &n.q))), "{cas} : ascenseur hors d'un sas");
                } else {
                    let s = n.sas.expect("sas");
                    // Une place de 2,50 × 5,00, voiles de 0,20 déduits : 2,10 × 4,60 = 9,66 m².
                    assert!((aire(&s) - 12.5).abs() < 0.01 && (aire(&n.q) - 25.0).abs() < 0.02 && (aire(&n.cage()) - 12.5).abs() < 0.01, "{cas}");
                    assert!(voisins(&n.cage(), &s), "{cas}");
                }
            }
            // Deux gaines et deux locaux par compartiment.
            assert_eq!((e.gaines.len(), e.locaux.len()), (2 * e.compartiments, 2 * e.compartiments), "{cas} : {:?}", e.manque);
            assert!(e.compartiments == 1 || !e.portes.is_empty(), "{cas}");
            // Aucun poteau contre la paroi : les planchers s'y appuient.
            let bords = Region::new(vec![o.dalle.iter().map(|p| v2(p[0], p[1])).collect()]);
            assert!(o.poteaux.iter().all(|q| bords.contains_quad(&quad(q), 0.0)), "{cas}");
            assert!(o.enveloppe.is_none() && o.controle.is_none());
        }
    }
}

/// Un niveau de 2,90 m sous 0,30 m de terre : 3,20 m à descendre. À 15 %, raccords compris,
/// 3,20 / 0,15 + 25 × 0,15 / 2 = 23,21 m ; à 18 %, 3,20 / 0,18 + 25 × 0,18 / 2 = 20,03 m.
#[test]
fn rampe_d_acces_dehors() {
    let (lay, o, e) = plan(&au_large(1, Acces::Auto));
    assert!(e.acces.dehors && (e.acces.longueur - 23.208).abs() < 1e-3 && e.acces.pente == 0.15, "{:?}", e.acces);
    assert!((e.profondeur - 3.2).abs() < 1e-9 && e.profondeur_totale == e.profondeur);
    assert!(o.rampes.is_empty());
    let (r, p) = (e.acces.rampe.unwrap(), e.acces.palier.unwrap());
    let cote = |a: P2, b: P2| (a[0] - b[0]).hypot(a[1] - b[1]);
    // Deux voies et leurs chasse-roues, 6,50 m ; palier de 4,00 m.
    assert!((cote(r[0], r[1]) - 6.5).abs() < 0.01 && (cote(r[1], r[2]) - 23.208).abs() < 0.01 && (cote(p[1], p[2]) - 4.0).abs() < 0.01);
    // Dans le terrain, hors de la dalle, son pied au nu de la paroi.
    let terrain = Region::new(vec![vec![v2(0.0, 0.0), v2(120.0, 0.0), v2(120.0, 80.0), v2(0.0, 80.0)]]);
    let t = quad(&e.acces.tranchee.unwrap());
    assert!(terrain.contains_quad(&t, 0.01) && !t.shrink(0.02).overlaps(&quad(&o.dalle)));
    // Trois places de 2,50 m en moins à R-1 pour 6,50 + 2 × 0,30 = 7,10 m, et deux par local.
    let r1 = o.etages.iter().find(|x| x.id == "dernier").unwrap();
    assert_eq!((r1.nom.as_str(), r1.retirees.len()), ("R-1", 3 + 4));
    assert_eq!(lay.metrics.stalls, lay.stalls.len() - 7);
    // La voie de surface joint la tête de la rampe à l'entrée, au milieu du bas à 40 m.
    assert!(!e.voie.is_empty() && !lay.warnings.iter().any(|w| w.contains("Voie de surface")), "{:?}", lay.warnings);
    let voie = Region::new(e.voie.iter().map(|r| r.iter().map(|p| v2(p[0], p[1])).collect()).collect());
    assert!(voie.contains(v2(40.0, 0.5)) && voie.contains(milieu(&[p[3], p[2], p[2], p[3]]) - v2(0.0, 0.5)));
}

/// Dans le parc, les rampes entre niveaux montent jusqu'au sol, à l'aplomb les unes des autres : même
/// longueur, donc une pente plus douce sous terre. 2,90 m sur 20,03 m : (20,03 - √(20,03² - 145)) / 25.
#[test]
fn rampes_dans_le_parc() {
    let s = site("ruisseau", |o| o.niveaux = 2);
    let (lay, o, e) = plan(&s);
    assert!(!e.acces.dehors && e.acces.rampe.is_none() && e.acces.pente == 0.18 && (e.acces.longueur - 20.028).abs() < 1e-3);
    let p = (20.027778f64 - (20.027778f64.powi(2) - 145.0).sqrt()) / 25.0;
    assert_eq!(o.rampes.len(), 2);
    assert!(o.rampes.iter().all(|r| (r.longueur - e.acces.longueur).abs() < 1e-3 && (r.pente - p).abs() < 1e-3), "{p}");
    // R-1 garde les épures des deux bouts ; R-2 n'a que celles du bas.
    let noms: Vec<(&str, &str, bool, bool)> = o.etages.iter().map(|x| (x.id, x.nom.as_str(), x.bas, x.haut)).collect();
    assert_eq!(noms, [("surface", "Surface", false, false), ("dernier", "R-1", true, true), ("rdc", "R-2", true, false)]);
    assert!(!lay.warnings.iter().any(|w| w.contains("Voie de surface")), "{:?}", lay.warnings);
    // Quatre niveaux : R-2 et R-3 sont les mêmes. Cinq demandés : quatre, et un avertissement.
    let (_, o, _) = plan(&site("ruisseau", |o| o.niveaux = 4));
    assert_eq!(o.etages.iter().map(|x| x.nom.clone()).collect::<Vec<_>>(), ["Surface", "R-1", "R-2 à R-3", "R-4"]);
    let (lay, o, _) = plan(&site("ruisseau", |o| o.niveaux = 5));
    assert!(o.niveaux == 4 && lay.warnings[0].contains("4 niveaux au plus"));
}

/// Désenfumage (PS 18) : 900 m³/h par véhicule, 600 avec des sprinkleurs, exigés au-delà de deux niveaux
/// (PS 29) ; amenée d'air de 75 %. Tenue au feu de 2 h ou 1 h 30 (PS 6).
#[test]
fn securite_incendie() {
    let par_niveau = |s: &Site| { let (lay, o, e) = plan(s); (lay.stalls.len() + e.gaines.len(), o, e) };
    let (n, o, e) = par_niveau(&site("ruisseau", |o| o.niveaux = 2));
    // Les places que prennent les gaines comptent encore quand le débit est arrêté ; une place adaptée
    // en remplace une et demie : l'écart reste sous deux places.
    assert!((e.extraction / 900.0 - n as f64).abs() <= 2.0, "{} pour {n} places", e.extraction);
    assert!((e.amenee - 0.75 * e.extraction).abs() < 1e-6 && e.feu == 120.0 && !e.sprinkleurs && !e.sprinkleurs_exiges);
    assert!(e.compartiments == 1 && o.surface <= 3600.0, "{}", o.surface);
    let (n, _, e) = par_niveau(&site("ruisseau", |o| o.niveaux = 3));
    assert!((e.extraction / 600.0 - n as f64).abs() <= 2.0 && e.feu == 90.0 && e.sprinkleurs && e.sprinkleurs_exiges);
    // 71 × 113 m : 3 compartiments de 3 000 m², ou 2 de 6 000 m² avec des sprinkleurs (PS 12).
    let compte = |sprinkleurs: bool| { let (_, o, e) = plan(&site("rect", |o| (o.niveaux, o.sprinkleurs) = (1, sprinkleurs))); (o.surface, e.compartiments) };
    let ((s, a), (_, b)) = (compte(false), compte(true));
    assert_eq!((a, b), ((s / 3000.0).ceil() as usize, (s / 6000.0).ceil() as usize));
    // Gaine : 118 places × 900 m³/h, un niveau, à 8 m/s : 3,69 m², dans une place (2,10 × 4,60 = 9,66 m²) ;
    // quatre niveaux à 900 : 14,75 m² → (14,75 / 4,60 + 0,40) / 2,50 = 1,44, deux places.
    let g = Ouvrage::default().gabarit(&site("rect", |_| {}));
    assert_eq!((enterre::places_gaine(3.69, &g), enterre::places_gaine(9.66, &g), enterre::places_gaine(9.67, &g), enterre::places_gaine(14.75, &g)), (1, 1, 2, 2));
}

/// Couverture : dalle de 40 cm, 10 kN/m² de poids propre ; toiture plantée de 10 kN/m² au lieu de 3,5 :
/// 40 × √(20 / 13,5) = 48,7 → 49 cm. Avec 1,00 m de terre, 14 kN/m² de plus : 40 × √(34 / 13,5) = 63,5 → 64.
#[test]
fn dalle_de_couverture() {
    let ep = |terre: f64| plan(&site("ruisseau", |o| o.terre = terre)).2.couverture;
    assert_eq!((ep(0.3), ep(1.0)), (0.49, 0.64));
    // Un étage de 2,60 m suffit sous un plancher de 40 cm, pas sous la couverture : 2,20 + 0,49 = 2,69.
    let (lay, o, _) = plan(&site("ruisseau", |o| o.hauteur_etage = 2.6));
    assert!((o.plancher.hauteur_min - 2.69).abs() < 1e-9 && lay.warnings.iter().any(|w| w.contains("dalle de couverture")));
}

#[test]
fn ce_qu_un_parc_enterre_n_admet_pas() {
    for i in [Implantation::DemiNiveaux, Implantation::Inclines, Implantation::HeliceExt, Implantation::HeliceFacade, Implantation::Laterale] {
        let (_, o, _) = plan(&site("ruisseau", |o| (o.niveaux, o.implantation, o.controle, o.largement_ventile) = (2, i, true, true)));
        assert!(!o.demi_niveaux && !o.plateaux_inclines && ["rangee", "pignon", "helice", "helice_double", "helice_centre", "helice_anneau"].contains(&o.implantation.as_str()), "{i:?} : {}", o.implantation);
        assert!(!o.evacuation.unwrap().largement_ventile);
    }
}

#[test]
fn constats_d_un_parc_enterre() {
    let (lay, _, _) = plan(&site("ruisseau", |o| o.niveaux = 3));
    let statut = |code: &str| lay.constats.iter().find(|c| c.code == code).unwrap_or_else(|| panic!("{code}")).statut;
    for code in ["nf.rampe.pente", "ps.sas", "ps.compartiment", "ps.sprinkleurs", "ps.evacuation", "nf.hauteur"] {
        assert_eq!(statut(code), Statut::Conforme, "{code}");
    }
    for code in ["ps.desenfumage", "ps.feu", "sol.fouille"] {
        assert_eq!(statut(code), Statut::Info, "{code}");
    }
    assert!(!lay.constats.iter().any(|c| c.code == "ps.ventile"));
}

/// Scène : deux sous-sols de 2,90 m sous 0,30 m de terre, sols à -6,10 et -3,20 ; la surface à 0 ; le sol
/// et les bâtiments au rang au-dessus.
#[test]
fn scene_d_un_parc_enterre() {
    let mut s = au_large(2, Acces::Dehors);
    s.params.scene = true;
    let (lay, o, e) = plan(&s);
    let x = lay.scene.unwrap();
    assert_eq!(x.niveaux.iter().map(|n| (n.nom.as_str(), n.z)).collect::<Vec<_>>(), [("R-2", -6.1), ("R-1", -3.2), ("Surface", 0.0)]);
    assert_eq!(x.places.len(), lay.metrics.stalls);
    assert!(x.places.iter().all(|p| p.z == [if p.niveau == 0 { -6.1 } else { -3.2 }; 4]));
    let de = |m: Matiere| x.volumes.iter().filter(|v| v.matiere == m).collect::<Vec<_>>();
    assert!(de(Matiere::Terrain).iter().all(|v| v.niveau == 3));
    // La paroi monte au sol ; la couverture est sous la terre.
    assert!(de(Matiere::Mur).iter().any(|v| v.niveau == 1 && v.z0 == -3.2 && v.z1 == 0.0));
    let dessus = de(Matiere::Dalle).into_iter().find(|v| v.niveau == 2).unwrap();
    assert!((dessus.z1 + 0.3).abs() < 1e-9 && (dessus.z1 - dessus.z0 - e.couverture).abs() < 1e-9);
    // La rampe d'accès descend du sol au pied de R-1, en plus des deux rampes entre niveaux.
    assert_eq!(x.rampes.len(), 1 + o.rampes.len());
    let a = x.rampes.iter().find(|r| r.cle == "RA/A").unwrap();
    assert_eq!((a.axe[0][2], a.axe[1][2], a.niveau), (-3.2, 0.0, 3));
    assert_eq!(x.fond, Some(7.1));
}

/// Maquette numérique : R-1, à 3,20 m sous le sol ; la paroi s'ouvre devant la rampe d'accès, les recoupements y sont.
#[test]
fn maquette_numerique() {
    let aire = |m: &bim::Modele, cle: &str| -> (usize, f64) {
        let l: Vec<f64> = m.elements.iter().filter(|x| x.cle.starts_with(cle)).map(|x| signed_area(&x.profil).abs()).collect();
        (l.len(), l.iter().sum())
    };
    for (acces, w, h) in [(Acces::Dedans, 110.0, 65.0), (Acces::Dehors, 80.0, 33.0)] {
        let mut s = au_large(2, acces);
        s.plateforme.cote = 50.0;
        let o = s.ouvrage.as_mut().unwrap();
        (o.emprise.as_mut().unwrap().w, o.emprise.as_mut().unwrap().h) = (w, h);
        if acces == Acces::Dedans {
            (o.emprise.as_mut().unwrap().cx, o.emprise.as_mut().unwrap().cy) = (60.0, 41.0);
        }
        let (lay, _, _) = plan(&s);
        let m = bim::modele(&lay, "g", 2.5, 5.0, 6.0).unwrap();
        assert!(m.niveau == "N-01" && m.etage == "R-1" && m.cote == 50.0 && (m.z + 3.2).abs() < 1e-9);
        let o = lay.ouvrage.as_ref().unwrap();
        let e = o.enterre.as_ref().unwrap();
        // Couronne de 0,60 m : 2 × 0,60 × (L + l) - 4 × 0,60², moins l'ouverture.
        let baie = e.acces.baie.map_or(0.0, |q| signed_area(&q.map(|p| v2(p[0], p[1]))).abs());
        assert_eq!(baie > 0.0, acces == Acces::Dehors);
        let (n, a) = aire(&m, "PE/");
        assert!(n == if baie > 0.0 { 5 } else { 4 } && (a + baie - (1.2 * (o.longueur + o.largeur) - 1.44)).abs() < 0.1, "{n} {a} {baie}");
        assert_eq!(aire(&m, "RE/").0, e.murs.len());
        assert_eq!(e.murs.is_empty(), acces == Acces::Dehors);
    }
}
