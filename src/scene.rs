//! Scène 3D : le plan décrit en éléments typés (emprise, cotes, matière, niveau), que la vue
//! three.js se contente d'afficher. La 3D est une vue du plan, pas un second modèle : rien de ce
//! qui est ici ne se saisit, tout se déduit du site et du plan calculé.
//!
//! Cotes en mètres, z = 0 au niveau du terrain fini ; un parc en pente (`pente::volumes`) est donné
//! en altitudes. Hypothèses de représentation (aucune norme) : hauteur des bâtiments, taille des
//! arbres, hauteur des bordures et des ombrières, profondeur du socle.

use crate::geom::{clean_ring, signed_area, v2, V2};
use crate::ombrage::{a_trous, poly, polygones, reunion};
use crate::model::{Layout, Site, P2};
use crate::region;
use geo::{BooleanOps, Contains, LineString, MultiPolygon};
use serde::Serialize;

/// Dessus de l'enrobé, juste au-dessus du terrain.
pub const ENROBE: f64 = 0.02;
/// Vue d'une bordure : espaces plantés, îlots et trottoirs sont relevés d'autant.
pub const BORDURE: f64 = 0.15;
/// Hauteur d'un bâtiment, faute de la connaître, et acrotère qui le couronne.
pub const HAUTEUR_BATIMENT: f64 = 7.0;
const ACROTERE: (f64, f64) = (0.30, 0.60);
/// Épaisseur de terrain montrée sous le plan : le socle de la maquette.
const SOCLE: f64 = 1.5;
/// Gradins d'un talus de bassin.
const GRADINS: usize = 6;
const GARDE_CORPS: f64 = 1.10;
/// Édicule d'un escalier ou d'un ascenseur au-dessus du dernier niveau.
const EDICULE: f64 = 2.80;
/// Ombrière : dessous et dessus des panneaux, écart et côté de ses poteaux.
const OMBRIERE: (f64, f64) = (2.80, 2.95);
const OMBRIERE_POTEAU: (f64, f64) = (5.0, 0.25);
/// Parc enterré : dallage du dernier sous-sol, terre montrée autour de la paroi, tête de gaine au-dessus du sol.
const DALLAGE: f64 = 0.25;
/// Dallage du rez d'un silo.
const DALLE_REZ: f64 = 0.20;
const COFFRE: f64 = 0.40;
const TETE_GAINE: f64 = 0.90;

pub type P3 = [f64; 3];

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Matiere {
    Terrain,
    Enrobe,
    Plante,
    Noue,
    Bassin,
    Trottoir,
    Batiment,
    Acrotere,
    Porte,
    Auvent,
    Dalle,
    Poteau,
    Poutre,
    Noyau,
    GardeCorps,
    Ombriere,
    Terre,
    Mur,
    Rampe,
    Voile,
    Ventelle,
    Pieton,
    Marque,
    /// Gaines et locaux de désenfumage d'un parc enterré.
    Gaine,
}

/// Prisme droit : emprise (contour extérieur, puis vides) entre deux cotes.
#[derive(Serialize, Clone, Debug)]
pub struct Volume {
    pub matiere: Matiere,
    pub anneaux: Vec<Vec<P2>>,
    pub z0: f64,
    pub z1: f64,
    /// Niveau porteur (0 : sol), pour l'éclaté.
    pub niveau: u32,
    /// Clé BIM de l'élément, s'il en a une.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cle: String,
}

/// Pièce à six faces, inclinée au besoin : ses quatre coins bas, puis hauts.
#[derive(Serialize, Clone, Debug)]
pub struct Bloc {
    pub matiere: Matiere,
    pub bas: [P3; 4],
    pub haut: [P3; 4],
    pub niveau: u32,
}

/// Surface maillée : rangées de `nx` points.
#[derive(Serialize, Clone, Debug)]
pub struct Nappe {
    pub matiere: Matiere,
    pub nx: usize,
    pub points: Vec<P3>,
    pub niveau: u32,
}

/// Garde-corps, donné par la ligne de son pied.
#[derive(Serialize, Clone, Debug)]
pub struct Garde {
    pub axe: Vec<P3>,
    pub niveau: u32,
}

/// Place de stationnement : `q[0]`–`q[1]` au fond, `q[2]`–`q[3]` côté allée ; cote de chaque coin.
#[derive(Serialize, Clone, Debug)]
pub struct Place {
    pub q: [P2; 4],
    pub z: [f64; 4],
    /// 0 standard, 1 PMR, 2 IRVE, 3 PMR + IRVE.
    pub k: u8,
    pub borne: bool,
    pub niveau: u32,
}

#[derive(Serialize, Clone, Debug)]
pub struct Arbre {
    pub p: P2,
    pub z: f64,
    /// Hauteur totale et rayon du houppier.
    pub h: f64,
    pub r: f64,
}

/// Flèche de circulation peinte au sol ; direction en degrés depuis +x.
#[derive(Serialize, Clone, Debug)]
pub struct Fleche {
    pub p: P2,
    pub a: f64,
    pub z: f64,
}

/// Rampe : axe en trois dimensions dans le sens de parcours, largeur roulable.
#[derive(Serialize, Clone, Debug)]
pub struct Rampe {
    pub axe: Vec<[f64; 3]>,
    pub largeur: f64,
    /// Demi-largeurs à gauche et à droite de chaque point, quand elles changent.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub demi: Vec<[f64; 2]>,
    /// Niveau du bas de la rampe.
    pub niveau: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cle: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct Niveau {
    pub z: f64,
    pub nom: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Scene {
    /// Boîte englobante en plan, et cote la plus haute.
    pub min: P2,
    pub max: P2,
    pub haut: f64,
    /// Cotes données en altitude (m NGF) : l'ouvrage est posé sur le relief.
    pub ngf: bool,
    /// Profondeur montrée sous le terrain d'un parc enterré.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fond: Option<f64>,
    /// Autour de l'ouvrage, posé sur la pente, le terrain naturel reste en place.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub naturel: bool,
    /// Parties du terrain naturel que l'ouvrage remplace.
    pub vides: Vec<Vec<P2>>,
    pub volumes: Vec<Volume>,
    pub blocs: Vec<Bloc>,
    pub nappes: Vec<Nappe>,
    pub gardes: Vec<Garde>,
    /// Bandes hachurées au sol : transfert d'une place adaptée, retournement.
    pub zebras: Vec<[P3; 4]>,
    pub places: Vec<Place>,
    pub arbres: Vec<Arbre>,
    pub fleches: Vec<Fleche>,
    pub rampes: Vec<Rampe>,
    pub niveaux: Vec<Niveau>,
}

pub(crate) fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn anneau(ls: &LineString<f64>) -> Vec<P2> {
    clean_ring(&ls.0.iter().map(|c| v2(c.x, c.y)).collect::<Vec<_>>()).iter().map(|p| [r3(p.x), r3(p.y)]).collect()
}

impl Scene {
    fn prismes(&mut self, mp: &MultiPolygon<f64>, matiere: Matiere, z0: f64, z1: f64, niveau: u32) {
        for p in &mp.0 {
            let ext = anneau(p.exterior());
            if ext.len() < 3 || signed_area(&ext.iter().map(|q| v2(q[0], q[1])).collect::<Vec<_>>()).abs() < 0.05 {
                continue;
            }
            let mut anneaux = vec![ext];
            anneaux.extend(p.interiors().iter().map(anneau).filter(|r| r.len() >= 3));
            self.volumes.push(Volume { matiere, anneaux, z0, z1, niveau, cle: String::new() });
        }
    }

    /// Boîte englobante en plan et cote la plus haute, d'après les pièces décrites.
    pub(crate) fn borner(&mut self) {
        let (mut min, mut max, mut haut) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2], f64::NEG_INFINITY);
        let volumes = self.volumes.iter().flat_map(|v| v.anneaux.iter().flatten().map(|q| [q[0], q[1], v.z1]));
        let pieces = self.blocs.iter().flat_map(|b| b.haut.iter().copied()).chain(self.nappes.iter().flat_map(|n| n.points.iter().copied()));
        for q in volumes.chain(pieces) {
            for i in 0..2 {
                min[i] = min[i].min(q[i]);
                max[i] = max[i].max(q[i]);
            }
            haut = haut.max(q[2]);
        }
        if haut.is_finite() {
            (self.min, self.max, self.haut) = (min, max, haut);
        }
    }

    fn prisme(&mut self, ring: &[P2], matiere: Matiere, z0: f64, z1: f64, niveau: u32, cle: &str) {
        self.volumes.push(Volume { matiere, anneaux: vec![ring.to_vec()], z0, z1, niveau, cle: cle.to_string() });
    }
}

/// Nombre entre 0 et 1 tiré de la position : le même d'un calcul à l'autre.
fn alea(p: P2, sel: u64) -> f64 {
    let mut x = ((p[0] * 1000.0).round() as i64 as u64) ^ ((p[1] * 1000.0).round() as i64 as u64).rotate_left(32) ^ sel.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

pub fn construire(site: &Site, lay: &Layout) -> Scene {
    let mut s = Scene::default();
    let p = &site.params;
    let bassins = reunion(site.basins.iter().cloned());
    let profondeur = lay.basins.iter().map(|b| b.run / 3.0).fold(0.0, f64::max).min(p.basin_h.max(0.0));
    let socle = SOCLE.max(profondeur + 0.5);

    // Entre deux niveaux, le sol s'arrête aux murs et à la rampe : chaque morceau est d'un seul niveau.
    let acces = site.acces.and_then(|a| crate::acces::Trace::new(site, a)).filter(|_| lay.ouvrage.is_none());
    let coupes = crate::mp_of_quads(&site.coupes.iter().flat_map(|c| c.emprises()).chain(acces.iter().flat_map(|t| t.emprise_sol())).collect::<Vec<_>>());
    // Ce qui suit la rampe d'accès est décrit à part ; le jeu évite un sommet commun à deux hauteurs.
    let restes = acces.as_ref().map(|t| t.restes()).unwrap_or_default();
    let coupes = if restes.is_empty() { coupes } else { coupes.union(&region::grow(&crate::mp_of_quads(&restes), 0.03)) };

    // Terrain : la parcelle, ouverte au droit des bassins et d'un parc enterré.
    let enterre = lay.ouvrage.as_ref().and_then(|o| o.enterre.as_ref().map(|e| (o, e)));
    let pose = lay.ouvrage.as_ref().and_then(|o| o.arrivee.as_ref().map(|a| (o, a)));
    if site.parcel.len() >= 3 && pose.is_none() {
        let fouille = enterre.map_or(MultiPolygon::new(vec![]), |(o, e)| {
            let coffre = region::grow(&MultiPolygon::new(vec![poly(&o.dalle)]), COFFRE);
            e.acces.tranchee.iter().fold(coffre, |m, q| m.union(&MultiPolygon::new(vec![poly(q)])))
        });
        // Demi-plateau sous le rez : fouille et mur au nu des façades.
        let enfonce = lay.ouvrage.iter().flat_map(|o| &o.moities).find(|m| m.z < 0.0);
        let fouille = enfonce.map_or(fouille, |m| {
            let (bas, dalle) = (region::grow(&MultiPolygon::new(vec![poly(&m.q)]), crate::ouvrage::enterre::MUR_RAMPE), &lay.ouvrage.as_ref().unwrap().dalle);
            let dalle = MultiPolygon::new(vec![poly(dalle)]);
            s.prismes(&bas.difference(&dalle), Matiere::Mur, r3(m.z - DALLAGE), 0.10, 0);
            s.fond = Some(r3(1.0 - m.z));
            bas.difference(&dalle).union(&MultiPolygon::new(vec![poly(&m.q)])).union(&premiere_rampe(lay.ouvrage.as_ref().unwrap()))
        });
        s.prismes(&MultiPolygon::new(vec![poly(&site.parcel)]).difference(&bassins).difference(&fouille).difference(&coupes), Matiere::Terrain, -socle, 0.0, 0);
    }

    // Bassins : talus en gradins, du haut de talus jusqu'au fond.
    for (contour, b) in site.basins.iter().zip(&lay.basins) {
        if contour.len() < 3 {
            continue;
        }
        let haut = MultiPolygon::new(vec![poly(contour)]);
        let h = (b.run / 3.0).min(p.basin_h.max(0.0));
        if b.run < 0.05 || b.bottom.is_empty() {
            s.prismes(&haut, Matiere::Bassin, -socle, 0.0, 0);
            continue;
        }
        let fond = reunion(b.bottom.iter().cloned());
        let mut dehors = haut.clone();
        for j in 1..=GRADINS {
            let dedans = if j == GRADINS { fond.clone() } else { region::erode(&haut, b.run * j as f64 / GRADINS as f64) };
            s.prismes(&dehors.difference(&dedans), Matiere::Bassin, -socle, r3(-h * j as f64 / (GRADINS + 1) as f64), 0);
            dehors = dedans;
        }
        s.prismes(&fond, Matiere::Bassin, -socle, -h, 0);
    }

    // Enrobé : voirie, fonds de rangées, allées transversales, accès et places, d'un seul tenant.
    // Sous un parc en ouvrage, la dalle basse le remplace.
    let mut enrobe = crate::ombrage::parc(lay);
    if let Some(o) = &lay.ouvrage {
        enrobe = enrobe.difference(&MultiPolygon::new(vec![poly(&o.dalle)]));
    }
    enrobe = enrobe.difference(&coupes);
    for c in site.coupes.iter().filter(|c| c.a_rampe()) {
        let ([a, b], n) = (c.bouts(), c.l.ceil() as usize);
        let axe = (0..=n).map(|i| { let p = a + (b - a) * (i as f64 / n as f64); [r3(p.x), r3(p.y), ENROBE] }).collect();
        s.rampes.push(Rampe { axe, largeur: crate::normes::nf::VOIE_DROITE_DOUBLE_SENS.v, demi: Vec::new(), niveau: 0, cle: String::new() });
    }
    if let Some(t) = &acces {
        let axe = t.axe.iter().map(|p| [r3(p.x), r3(p.y), ENROBE]).collect();
        s.rampes.push(Rampe { axe, largeur: crate::normes::nf::VOIE_DROITE_DOUBLE_SENS.v, demi: t.demi.iter().map(|d| d.map(r3)).collect(), niveau: 0, cle: String::new() });
    }
    s.prismes(&enrobe, Matiere::Enrobe, 0.0, ENROBE, 0);

    // Bâtiments, leur acrotère, leur porte et son auvent.
    let batiments = reunion(site.buildings.iter().map(|b| b.poly.clone()));
    for b in &site.buildings {
        if b.poly.len() < 3 {
            continue;
        }
        let emprise = MultiPolygon::new(vec![poly(&b.poly)]);
        s.prismes(&emprise, Matiere::Batiment, 0.0, HAUTEUR_BATIMENT, 0);
        s.prismes(&emprise.difference(&region::erode(&emprise, ACROTERE.0)), Matiere::Acrotere, HAUTEUR_BATIMENT, HAUTEUR_BATIMENT + ACROTERE.1, 0);
        if let Some(d) = b.door {
            let (o, n) = (v2(d.p[0], d.p[1]), v2(d.n[0], d.n[1]));
            let t = v2(-n.y, n.x);
            let boite = |demi: f64, a: f64, b: f64| -> Vec<P2> {
                [(-demi, a), (demi, a), (demi, b), (-demi, b)].iter().map(|&(u, w)| { let q = o + t * u + n * w; [r3(q.x), r3(q.y)] }).collect()
            };
            s.prisme(&boite(d.w / 2.0, -0.05, 0.06), Matiere::Porte, 0.0, 2.5, 0, "");
            s.prisme(&boite(d.w / 2.0 + 0.6, 0.0, 1.6), Matiere::Auvent, 2.7, 2.85, 0, "");
        }
    }

    // Espaces plantés : espaces verts imposés, plantations et îlots, relevés d'une bordure.
    let plante = a_trous(lay.planted.iter().cloned())
        .union(&reunion(lay.islands.iter().map(|q| q.to_vec()).chain(site.landscapes.iter().cloned())))
        .difference(&bassins)
        .difference(&batiments);
    s.prismes(&plante.difference(&coupes), Matiere::Plante, 0.0, BORDURE, 0);
    // Le long de la rampe d'accès, ce qui reste jusqu'à la limite la suit, tronçon par tronçon.
    let parcelle = MultiPolygon::new(vec![poly(&site.parcel)]);
    for q in restes {
        let reste = crate::mp_of_quads(&[q]).intersection(&parcelle).difference(&bassins);
        s.prismes(&reste, Matiere::Terrain, -socle, 0.0, 0);
        s.prismes(&reste.intersection(&plante), Matiere::Plante, 0.0, BORDURE, 0);
    }

    // Trottoir autour des bâtiments, cheminements devant les portes.
    if !batiments.0.is_empty() && p.building_margin > 0.05 && site.parcel.len() >= 3 {
        let trottoir = region::grow(&batiments, p.building_margin)
            .intersection(&MultiPolygon::new(vec![poly(&site.parcel)]))
            .difference(&batiments)
            .difference(&plante)
            .difference(&bassins);
        s.prismes(&trottoir, Matiere::Trottoir, 0.0, BORDURE, 0);
    }
    for q in &lay.walks {
        s.prisme(q, Matiere::Trottoir, 0.0, ENROBE + 0.01, 0, "");
    }

    // Noues conservées.
    for (i, q) in lay.noues.iter().enumerate() {
        if !lay.noues_off.get(i).copied().unwrap_or(false) {
            s.prisme(q, Matiere::Noue, 0.0, ENROBE + 0.03, 0, "");
        }
    }

    s.arbres = lay.trees.iter().map(|&t| Arbre { p: t, z: BORDURE, h: r3(5.5 + 3.0 * alea(t, 1)), r: r3(1.8 + 0.9 * alea(t, 2)) }).collect();
    s.fleches = lay.circulation.arrows.iter().map(|a| Fleche { p: a.p, a: a.a, z: ENROBE }).collect();

    match &lay.ouvrage {
        Some(o) => {
            // Le sol d'un parc enterré a son propre rang, au-dessus de tous les niveaux.
            if let Some(e) = &o.enterre {
                for v in &mut s.volumes {
                    v.niveau = o.niveaux + 1;
                }
                sol_enterre(&mut s, o, e);
            }
            ouvrage(&mut s, lay, o);
            if let Some(t) = pose.and(site.relief.as_ref()).and_then(crate::pente::lieu::Terrain::new) {
                sur_la_pente(&mut s, o, &t);
            }
        }
        None => {
            s.places = lay.stalls.iter().map(|st| Place { q: st.q, z: [ENROBE; 4], k: st.k, borne: st.e, niveau: 0 }).collect();
            s.niveaux = vec![Niveau { z: 0.0, nom: "Sol".into() }];
        }
    }

    ombrieres(&mut s, lay);
    if let Some((o, _)) = pose {
        (s.naturel, s.vides) = (true, vec![o.dalle.to_vec()]);
    } else if site.parcel.len() >= 3 {
        s.vides.push(site.parcel.clone());
    }
    s.borner();
    s
}

/// Ombrières : un plan de panneaux par rangée, sur une file de poteaux. Entre deux rangées dos à dos
/// la file est au milieu ; au bord d'une rangée simple, elle est au fond des places.
fn ombrieres(s: &mut Scene, lay: &Layout) {
    let fonds: Vec<V2> = lay.stalls.iter().map(|st| (v2(st.q[0][0], st.q[0][1]) + v2(st.q[1][0], st.q[1][1])) * 0.5).collect();
    for q in &lay.ombrieres {
        s.prisme(q, Matiere::Ombriere, OMBRIERE.0, OMBRIERE.1, 0, "");
        let mut q = q.map(|p| v2(p[0], p[1]));
        if (q[1] - q[0]).len() < (q[3] - q[0]).len() {
            q.rotate_left(1);
        }
        let (u, v) = ((q[1] - q[0]).norm(), (q[3] - q[0]).norm());
        let (l, large) = ((q[1] - q[0]).len(), (q[3] - q[0]).len());
        // Éloignement moyen du fond des places, depuis le premier long côté.
        let sous: Vec<f64> = fonds.iter().map(|&f| ((f - q[0]).dot(u), (f - q[0]).dot(v))).filter(|&(a, b)| a > 0.0 && a < l && b > -0.1 && b < large + 0.1).map(|(_, b)| b).collect();
        let fond = if sous.is_empty() { large / 2.0 } else { sous.iter().sum::<f64>() / sous.len() as f64 };
        let (pas, demi) = (OMBRIERE_POTEAU.0, OMBRIERE_POTEAU.1 / 2.0);
        let (d, n) = (fond.clamp(demi, large - demi), (l / pas).round().max(1.0) as usize);
        for i in 0..n {
            let c = q[0] + u * (l * (i as f64 + 0.5) / n as f64) + v * d;
            let coin = |a: f64, b: f64| { let p = c + u * (a * demi) + v * (b * demi); [r3(p.x), r3(p.y)] };
            s.prisme(&[coin(-1.0, -1.0), coin(1.0, -1.0), coin(1.0, 1.0), coin(-1.0, 1.0)], Matiere::Poteau, 0.0, OMBRIERE.0, 0, "");
        }
    }
}

/// Ventelles : pas des lames, et leur place devant la rive (m).
const VENTELLE: (f64, f64, f64) = (0.30, 0.03, 0.08);
/// Mur percé : largeur visée d'une baie avec son trumeau, part de la baie, linteau (m).
const BAIE: (f64, f64, f64) = (4.0, 0.80, 0.15);

/// Façade d'un niveau entre deux cotes, sur l'emprise `q` (nu extérieur de `q[0]` à `q[1]`) : lames ou mur.
fn paroi(s: &mut Scene, x: &crate::ouvrage::EnveloppeOut, q: &[P2; 4], (z0, z1): (f64, f64), k: u32) {
    let p = q.map(|p| v2(p[0], p[1]));
    let (l, u, n) = ((p[1] - p[0]).len(), (p[1] - p[0]).norm(), (p[0] - p[3]).norm());
    let bande = |t0: f64, t1: f64, d0: f64, d1: f64| [(t0, d0), (t1, d0), (t1, d1), (t0, d1)].map(|(t, d)| { let c = p[0] + u * t + n * d; [r3(c.x), r3(c.y)] });
    let e = (p[0] - p[3]).len();
    match x.parement.as_str() {
        "ventelles" => {
            let lame = VENTELLE.0 * (1.0 - x.vide);
            let q = bande(0.0, l, VENTELLE.1, VENTELLE.2);
            for i in 0..((z1 - z0) / VENTELLE.0).floor() as usize {
                let z = z0 + (i as f64 + 0.5) * VENTELLE.0;
                s.prisme(&q, Matiere::Ventelle, r3(z - lame / 2.0), r3(z + lame / 2.0), k, "");
            }
        }
        "maconnerie" => {
            let mur = bande(0.0, l, -e, 0.0);
            let h = x.vide * (z1 - z0) / BAIE.1;
            if h < 0.05 {
                return s.prisme(&mur, Matiere::Mur, z0, z1, k, "");
            }
            let haut = z1 - BAIE.2;
            let bas = (haut - h).max(z0 + 0.05);
            s.prisme(&mur, Matiere::Mur, z0, r3(bas), k, "");
            s.prisme(&mur, Matiere::Mur, r3(haut), z1, k, "");
            let m = (l / BAIE.0).round().max(1.0) as usize;
            let (pas, demi) = (l / m as f64, l / m as f64 * (1.0 - BAIE.1) / 2.0);
            for i in 0..=m {
                let c = i as f64 * pas;
                s.prisme(&bande((c - demi).max(0.0), (c + demi).min(l), -e, 0.0), Matiere::Mur, r3(bas), r3(haut), k, "");
            }
        }
        _ => {}
    }
}

/// Autour d'un parc enterré : terre contre la paroi, tranchée de la rampe d'accès, voie de surface hors
/// de la dalle. Tout au rang du sol.
fn sol_enterre(s: &mut Scene, o: &crate::ouvrage::OuvrageOut, e: &crate::ouvrage::EnterreOut) {
    let sol = o.niveaux + 1;
    s.fond = Some(r3(e.profondeur_totale + 1.0));
    let dalle = MultiPolygon::new(vec![poly(&o.dalle)]);
    let vide = |q: &Option<[P2; 4]>| q.iter().fold(MultiPolygon::new(vec![]), |m: MultiPolygon<f64>, q| m.union(&MultiPolygon::new(vec![poly(q)])));
    let (tranchee, rampe, palier) = (vide(&e.acces.tranchee), vide(&e.acces.rampe), vide(&e.acces.palier));
    s.prismes(&region::grow(&dalle, COFFRE).difference(&dalle).difference(&rampe), Matiere::Terre, r3(-e.profondeur), 0.0, sol);
    s.prismes(&polygones(&e.voie).difference(&dalle).difference(&tranchee), Matiere::Enrobe, 0.0, ENROBE, sol);
    let Some(q) = e.acces.rampe else { return };
    // La tête du palier reste au niveau de la voirie : les murs et le garde-corps s'arrêtent avant elle.
    let murs = tranchee.difference(&rampe).difference(&palier);
    let le_long = |x: &MultiPolygon<f64>| x.difference(&region::grow(&palier, 0.31));
    s.prismes(&palier, Matiere::Enrobe, -SOCLE, ENROBE, sol);
    s.prismes(&le_long(&murs), Matiere::Mur, r3(-e.profondeur - DALLAGE), 0.0, sol);
    s.prismes(&le_long(&murs), Matiere::GardeCorps, 0.0, GARDE_CORPS, sol);
    s.prismes(&murs.difference(&le_long(&murs)), Matiere::Terrain, -SOCLE, 0.0, sol);
    let m = |a: P2, b: P2| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let (pied, tete) = (m(q[0], q[1]), m(q[3], q[2]));
    let axe = vec![[r3(pied[0]), r3(pied[1]), r3(-e.profondeur)], [r3(tete[0]), r3(tete[1]), 0.0]];
    s.rampes.push(Rampe { axe, largeur: r3((q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1])), demi: Vec::new(), niveau: sol, cle: "RA/A".into() });
}

/// Parc où l'on arrive par un étage : sol sous le rez, mur contre la terre en amont, poteaux et cages
/// prolongés en aval, garde-corps du rez au-dessus du vide. Hauteurs comptées depuis le rez.
fn sur_la_pente(s: &mut Scene, o: &crate::ouvrage::OuvrageOut, t: &crate::pente::lieu::Terrain) {
    let Some(a) = &o.arrivee else { return };
    let sol = |p: V2| t.z(p) - a.cote;
    let v = |p: P2| v2(p[0], p[1]);
    let centre = (v(o.dalle[0]) + v(o.dalle[2])) * 0.5;
    // Chaque demi-plateau, sa hauteur et ses façades : tous ses côtés, sauf celui du joint.
    let parts: Vec<([V2; 4], f64, &[usize])> = match o.moities[..] {
        [bas, haut] => vec![(bas.q.map(v), bas.z, &[0, 1, 3]), (haut.q.map(v), haut.z, &[1, 2, 3])],
        _ => vec![(o.dalle.map(v), 0.0, &[0, 1, 2, 3])],
    };
    // Sol sous le rez : le terrain, creusé là où il dépasse, et jusqu'au demi-plateau bas sous la rampe qui en part.
    let premiere = premiere_rampe(o);
    let creuse = |p: V2, f: f64| if premiere.contains(&geo::Point::new(p.x, p.y)) { -DALLAGE } else { f - DALLAGE };
    for (d, f, _) in &parts {
        let n = [(d[1] - d[0]).len(), (d[3] - d[0]).len()].map(|l| l.ceil().max(1.0) as usize);
        let points = (0..=n[1])
            .flat_map(|j| (0..=n[0]).map(move |i| (i, j)))
            .map(|(i, j)| { let p = d[0] + (d[1] - d[0]) * (i as f64 / n[0] as f64) + (d[3] - d[0]) * (j as f64 / n[1] as f64); [r3(p.x), r3(p.y), r3(sol(p).min(creuse(p, *f)))] })
            .collect();
        s.nappes.push(Nappe { matiere: Matiere::Terre, nx: n[0] + 1, points, niveau: 0 });
    }
    // Contre le demi-plateau haut, la terre qui dépasse le bas est tenue par un mur, le long du joint.
    if let [bas, haut] = o.moities[..] {
        let (a, b) = (v(haut.q[0]), v(haut.q[1]));
        let m = (b - a).len().ceil() as usize;
        let ouvert = |x: V2| o.rampes.iter().map(|r| &r.contour[..]).chain(o.noyaux.iter().filter(|n| n.liaison).map(|n| &n.q[..])).any(|c| crate::ouvrage::giration::dans_polygone(x, &c.iter().map(|&p| v(p)).collect::<Vec<_>>()));
        let e = (v(haut.q[3]) - a).norm() * 0.20;
        for k in 0..m {
            let [p, q] = [k, k + 1].map(|k| a + (b - a) * (k as f64 / m as f64));
            let z = sol((p + q) * 0.5).min(haut.z - DALLE_REZ);
            if z > bas.z - DALLAGE && !ouvert((p + q) * 0.5) {
                s.prisme(&[p, q, q + e, p + e].map(|x| [r3(x.x), r3(x.y)]), Matiere::Mur, r3(bas.z - DALLAGE), r3(z), 0, "");
            }
        }
    }
    // Le long de chaque façade : mur au nu extérieur tant que la terre dépasse le rez, garde-corps ailleurs.
    let ouverte = o.enveloppe.as_ref().is_none_or(|x| x.parement == "ouverte");
    for (d, f, i) in parts.iter().flat_map(|(d, f, cotes)| cotes.iter().map(move |&i| (d, *f, i))) {
        let (p, q) = (d[i], d[(i + 1) % 4]);
        let u = (q - p).norm();
        let hors = { let w = u.left(); if w.dot(centre - p) > 0.0 { -w } else { w } };
        let m = (q - p).len().ceil() as usize;
        let l: Vec<(V2, f64)> = (0..=m).map(|k| p + (q - p) * (k as f64 / m as f64)).map(|x| (x, sol(x))).collect();
        let garde = |s: &mut Scene, de: V2, a: V2| {
            let e = hors * -0.15;
            s.prisme(&[de, a, a + e, de + e].map(|x| [r3(x.x), r3(x.y)]), Matiere::GardeCorps, r3(f), r3(f + GARDE_CORPS), 0, "");
        };
        let mut vide: Option<V2> = None;
        for w in l.windows(2) {
            let haut = w[0].1.max(w[1].1);
            if haut > f {
                let e = hors * crate::ouvrage::enterre::MUR_RAMPE;
                let coin = |x: V2, z: f64| [r3(x.x), r3(x.y), r3(z)];
                let base = [w[0].0, w[1].0, w[1].0 + e, w[0].0 + e];
                let z = [w[0].1, w[1].1, w[1].1, w[0].1];
                s.blocs.push(Bloc { matiere: Matiere::Mur, niveau: 0, bas: base.map(|x| coin(x, f - DALLAGE - 0.3)), haut: [0, 1, 2, 3].map(|k| coin(base[k], z[k].max(f) + 0.10)) });
            }
            match (haut < f + 0.5, vide) {
                (true, None) => vide = Some(w[0].0),
                (false, Some(de)) => {
                    if ouverte { garde(s, de, w[0].0) }
                    vide = None;
                }
                _ => {}
            }
        }
        if let Some(de) = vide.filter(|_| ouverte) {
            garde(s, de, q);
        }
    }
    // Ce que porte le vide : poteaux et poutres du rez, cages d'escalier.
    let sous = |q: &[P2]| o.decalage(milieu(q)) - o.dalle_ep;
    for (q, cle) in o.poteaux.iter().zip(&o.poteaux_cles) {
        let z = sol(v(milieu(q)));
        if z < sous(q) {
            s.prisme(q, Matiere::Poteau, r3(z - 0.2), r3(sous(q)), 0, cle);
        }
    }
    let r = o.plancher.retombee.max(0.05);
    for (q, cle) in o.poutres.iter().zip(&o.poutres_cles) {
        if q.iter().all(|&p| sol(v(p)) < sous(q) - r) {
            s.prisme(q, Matiere::Poutre, r3(sous(q) - r), r3(sous(q)), 0, cle);
        }
    }
    for n in &o.noyaux {
        let z = n.q.iter().map(|&p| sol(v(p))).fold(f64::MAX, f64::min);
        if z < sous(&n.q) {
            s.prisme(&n.q, Matiere::Noyau, r3(z - 0.2), r3(sous(&n.q) + o.dalle_ep), 0, &n.cle);
        }
    }
}

/// Dessus d'un parc enterré : dalle de couverture, terre plantée, voie de surface, édicules, têtes de gaine.
fn surface(s: &mut Scene, o: &crate::ouvrage::OuvrageOut, e: &crate::ouvrage::EnterreOut) {
    let k = o.niveaux;
    let dalle = MultiPolygon::new(vec![poly(&o.dalle)]);
    let tremies = if e.acces.dehors { MultiPolygon::new(vec![]) } else { reunion(o.rampes.iter().map(|r| r.contour.clone())) };
    let bas = -e.terre;
    s.prismes(&dalle.difference(&tremies), Matiere::Dalle, r3(bas - e.couverture), r3(bas), k);
    let voie = polygones(&e.voie).intersection(&dalle);
    let batis = reunion(o.noyaux.iter().map(|n| n.q.to_vec()).chain(e.gaines.iter().map(|g| g.q.to_vec())));
    // Muret autour des trémies, ouvert en tête de rampe.
    let tetes = reunion(o.rampes.iter().filter(|_| !e.acces.dehors).map(|r| {
        let p = if r.montee { r.a } else { r.de };
        [(-2.6, -2.6), (2.6, -2.6), (2.6, 2.6), (-2.6, 2.6)].iter().map(|d| [p[0] + d.0, p[1] + d.1]).collect()
    }));
    let muret = region::grow(&tremies, 0.20).difference(&tremies).difference(&tetes).intersection(&dalle);
    s.prismes(&muret, Matiere::GardeCorps, r3(bas), GARDE_CORPS, k);
    s.prismes(&voie.difference(&tremies).difference(&muret).difference(&batis), Matiere::Enrobe, r3(bas), ENROBE, k);
    s.prismes(&dalle.difference(&tremies).difference(&muret).difference(&voie).difference(&batis), Matiere::Plante, r3(bas), BORDURE, k);
    for n in &o.noyaux {
        s.prisme(&n.q, Matiere::Noyau, r3(bas), EDICULE, k, &n.cle);
    }
    for g in &e.gaines {
        s.prisme(&g.q, Matiere::Gaine, r3(bas), TETE_GAINE, k, "");
    }
}

fn milieu(q: &[P2]) -> P2 {
    [0, 1].map(|i| q.iter().map(|p| p[i]).sum::<f64>() / q.len() as f64)
}

/// Garde-corps au bord d'une rampe droite : ses deux longs côtés et, `bout`, son bout bas.
fn bords_de_tremie(r: &crate::ouvrage::RampeOut, bout: bool) -> Vec<Vec<P2>> {
    let v = |p: P2| v2(p[0], p[1]);
    let (bas, haut) = if r.montee { (v(r.de), v(r.a)) } else { (v(r.a), v(r.de)) };
    let u = (haut - bas).norm();
    let large = r.q.iter().map(|&p| (v(p) - bas).dot(u.left()).abs()).fold(0.0, f64::max);
    let e = 0.10;
    let bande = |a: V2, b: V2, n: V2| [a, b, b + n * e, a + n * e].map(|p| [r3(p.x), r3(p.y)]).to_vec();
    let mut l: Vec<Vec<P2>> = [1.0, -1.0].map(|s| { let n = u.left() * s; bande(bas + n * large, haut + n * large, n) }).to_vec();
    if bout {
        let n = u.left() * (large + e);
        l.push(bande(bas - n, bas + n, -u));
    }
    l
}

/// En demi-niveaux, contour de la demi-rampe qui monte du demi-plateau bas au haut d'un même niveau.
fn premiere_rampe(o: &crate::ouvrage::OuvrageOut) -> MultiPolygon<f64> {
    reunion(o.rampes.iter().filter(|r| r.axe.len() > 1 && o.decalage(r.axe[0]) < o.decalage(r.axe[r.axe.len() - 1])).map(|r| r.contour.clone()))
}

/// Au milieu du plateau, sur la file que partagent les deux demi-plateaux.
fn au_joint(o: &crate::ouvrage::OuvrageOut, p: P2) -> bool {
    let q = o.moities[1].q.map(|p| v2(p[0], p[1]));
    (q[1] - q[0]).norm().cross(v2(p[0], p[1]) - q[0]).abs() < 0.30
}

/// Rampe d'un ouvrage, qui part de `z` et s'élève de `monte`.
fn rampe(s: &mut Scene, r: &crate::ouvrage::RampeOut, (z, monte): (f64, f64), k: u32) {
    let pts: Vec<V2> = r.axe.iter().map(|q| v2(q[0], q[1])).collect();
    let cumul: Vec<f64> = std::iter::once(0.0).chain(pts.windows(2).scan(0.0, |l, w| { *l += (w[1] - w[0]).len(); Some(*l) })).collect();
    let total = cumul[cumul.len() - 1].max(1e-6);
    let axe = pts
        .iter()
        .zip(&cumul)
        .map(|(q, l)| { let t = l / total; [r3(q.x), r3(q.y), r3(z + monte * if r.montee { t } else { 1.0 - t })] })
        .collect();
    let aire = |ring: &[P2]| signed_area(&ring.iter().map(|q| v2(q[0], q[1])).collect::<Vec<_>>()).abs();
    let largeur = ((aire(&r.contour) - aire(&r.trou)) / total).clamp(2.5, 8.0);
    // À double sens dans une courbe, l'axe est celui de la voie intérieure : la chaussée déborde plus au-dehors.
    let bords = |i: usize| {
        // Aux bouts, le travers longe le bord du contour : on prend celui du point voisin.
        let i = i.clamp(1, pts.len() - 2);
        let (p, n) = (pts[i], (pts[i + 1] - pts[i - 1]).norm().left());
        [n, -n].map(|n| {
            let c = |j: usize| { let q = r.contour[j % r.contour.len()]; v2(q[0], q[1]) - p };
            let coupe = |j: usize| { let (a, b) = (c(j), c(j + 1)); let (x, y) = (n.cross(a), n.cross(b)); (x * y <= 0.0 && x != y).then(|| (a + (b - a) * (x / (x - y))).dot(n)).filter(|d| *d > 0.0) };
            r3((0..r.contour.len()).filter_map(coupe).fold(f64::MAX, f64::min).min(largeur))
        })
    };
    let demi = if r.forme == "u" && pts.len() > 2 { (0..pts.len()).map(bords).collect() } else { Vec::new() };
    s.rampes.push(Rampe { axe, largeur: r3(largeur), demi, niveau: k, cle: r.cle.clone() });
}

/// Parc en ouvrage : les niveaux empilés. Chaque niveau reprend le plateau courant, le rez et le
/// dernier niveau avec leurs places en plus ; le dernier est à ciel ouvert. En demi-niveaux, tout suit la hauteur de
/// son demi-plateau. Les plateaux inclinés sont montrés en niveaux plans.
fn ouvrage(s: &mut Scene, lay: &Layout, o: &crate::ouvrage::OuvrageOut) {
    let (h, ep, niv) = (o.hauteur_etage, o.dalle_ep, o.niveaux.max(1));
    let dalle = MultiPolygon::new(vec![poly(&o.dalle)]);
    let tremies = reunion(o.rampes.iter().map(|r| r.contour.clone()));
    // Enterré : le plus bas niveau est au rang 0, la surface au rang `niv`.
    let enterre = o.enterre.as_ref();
    let sol = |k: u32| enterre.map_or(k as f64 * h, |e| k as f64 * h - e.profondeur_totale);
    // Plancher sous une pièce, à un niveau : celui de son demi-plateau.
    let dz = |q: &[P2]| o.decalage(milieu(q));
    let cote = |k: u32, q: &[P2]| if k == 0 && enterre.is_none() { r3(dz(q) + ENROBE) } else { r3(sol(k) + dz(q)) };
    let demi = !o.moities.is_empty();
    let moities: Vec<(MultiPolygon<f64>, f64)> = if demi { o.moities.iter().map(|m| (MultiPolygon::new(vec![poly(&m.q)]), m.z)).collect() } else { vec![(dalle.clone(), 0.0)] };
    // Bord d'un demi-plateau le long du joint, hors des demi-rampes et de l'escalier de liaison.
    let liaisons = reunion(o.noyaux.iter().filter(|n| n.liaison).map(|n| n.q.to_vec()));
    let joint = |i: usize, large: f64| if demi { region::grow(&moities[1 - i].0, large).intersection(&moities[i].0).difference(&tremies).difference(&liaisons) } else { MultiPolygon::new(vec![]) };
    // La demi-rampe du premier bout relie les deux moitiés d'un même niveau : elle existe aussi au rez et au dernier.
    let premiere = premiere_rampe(o);
    let ferme = o.enveloppe.as_ref().is_some_and(|x| x.parement != "ouverte");
    let voiles = reunion(o.enveloppe.iter().flat_map(|x| x.voiles.iter().map(|q| q.to_vec())));
    for k in 0..niv {
        let z = sol(k);
        s.niveaux.push(Niveau { z: r3(z), nom: if enterre.is_some() { format!("R-{}", niv - k) } else if k == 0 { "RDC".into() } else { format!("R+{k}") } });
        let etage = o.etages.iter().find(|x| x.de <= k && k <= x.a && x.id != "surface");
        if let Some(e) = enterre {
            s.prismes(&if k == 0 { dalle.clone() } else { dalle.difference(&tremies) }, Matiere::Dalle, r3(z - if k == 0 { DALLAGE } else { ep }), r3(z), k);
            let baie = reunion(e.acces.baie.iter().filter(|_| k + 1 == niv).map(|q| q.to_vec()));
            let paroi = dalle.difference(&region::erode(&dalle, e.paroi)).difference(&baie);
            s.prismes(&paroi, Matiere::Mur, r3(z), if k + 1 == niv { 0.0 } else { r3(z + h) }, k);
            for q in &e.murs {
                s.prisme(q, Matiere::Voile, r3(z), r3(z + h - ep), k, "");
            }
            for g in e.gaines.iter().chain(e.locaux.iter().filter(|_| k + 1 == niv)) {
                s.prisme(&g.q, Matiere::Gaine, r3(z), r3(z + h - ep), k, "");
            }
        } else {
            for (i, (part, d)) in moities.iter().enumerate() {
                let z = z + d;
                if k == 0 {
                    let part = if i == 1 { part.difference(&premiere) } else { part.clone() };
                    // Porté par des poteaux au-dessus du vide, le rez a l'épaisseur des autres planchers.
                    s.prismes(&part, Matiere::Dalle, r3(z - if o.arrivee.is_some() { ep } else { DALLE_REZ }), r3(z + ENROBE), 0);
                    // Demi-plateau haut : mur sous sa rive, et contre l'autre.
                    if i == 1 && o.arrivee.is_none() {
                        s.prismes(&part.difference(&region::erode(&moities[1].0, 0.20)), Matiere::Mur, r3(moities[0].1), r3(z - DALLE_REZ), 0);
                    }
                } else {
                    s.prismes(&part.difference(&tremies), Matiere::Dalle, r3(z - ep), r3(z), k);
                }
                // Une façade pleine ou à ventelles tient lieu de garde-corps, sauf au dernier niveau. Au rez, seul un
                // demi-plateau au-dessus du sol en a besoin.
                let dernier = k + 1 == niv;
                if (dernier || !ferme) && (k > 0 || (z > 0.5 && o.arrivee.is_none())) {
                    let entree = reunion(o.arrivee.iter().filter(|a| a.niveau == k).map(|a| a.seuil.to_vec()));
                    let rive = dalle.difference(&region::erode(&dalle, 0.15)).difference(&entree).intersection(part);
                    let rive = if dernier { rive } else { rive.difference(&voiles) };
                    s.prismes(&rive, Matiere::GardeCorps, r3(z), r3(z + GARDE_CORPS), k);
                }
                // Trémie d'une rampe droite : de chaque côté et, au dernier niveau, au bout d'où l'on tomberait.
                if k > 0 && enterre.is_none() {
                    let bords = reunion(o.rampes.iter().filter(|r| r.forme == "droite").flat_map(|r| bords_de_tremie(r, dernier)));
                    s.prismes(&bords.intersection(&part.difference(&tremies)), Matiere::GardeCorps, r3(z), r3(z + GARDE_CORPS), k);
                }
                if k > 0 || i == 1 {
                    s.prismes(&joint(i, 0.10), Matiere::GardeCorps, r3(z), r3(z + GARDE_CORPS), k);
                }
            }
        }
        // Sans les places qu'un niveau n'a pas : contrôle d'accès au rez, rampe et locaux à R-1.
        s.places.extend(lay.stalls.iter().enumerate().filter(|(i, _)| !etage.is_some_and(|x| x.retirees.contains(i))).map(|(_, st)| Place { q: st.q, z: [cote(k, &st.q); 4], k: st.k, borne: st.e, niveau: k }));
        // Circulation des piétons, peinte au sol.
        if let Some(x) = &o.pietons {
            for q in &x.bandes {
                s.prisme(q, Matiere::Pieton, cote(k, q), r3(cote(k, q) + 0.004), k, "");
            }
            for q in x.passages.iter().flat_map(crate::ouvrage::pietons::rayures) {
                s.prisme(&q.map(|p| [r3(p[0]), r3(p[1])]), Matiere::Marque, cote(k, &q), r3(cote(k, &q) + 0.006), k, "");
            }
        }
        // Places propres au niveau.
        {
            let seules = etage.map_or(&[][..], |x| &x.seules);
            s.places.extend(seules.iter().map(|&q| Place { q, z: [cote(k, &q); 4], k: 0, borne: false, niveau: k }));
        }
        // Escaliers et ascenseurs : un tronçon par niveau, un édicule au-dessus du dernier.
        if niv > 1 || enterre.is_some() {
            for n in &o.noyaux {
                // L'escalier de liaison va d'un demi-plateau à l'autre : il monte jusqu'au plus haut.
                let (z, monte) = if n.liaison { (z + moities[0].1, h / 2.0) } else { (z + dz(&n.q), 0.0) };
                let z1 = if k + 1 < niv { z + h } else { enterre.map_or(z + monte + EDICULE, |e| -e.terre) };
                s.prisme(&n.q, Matiere::Noyau, r3(z), r3(z1), k, &n.cle);
            }
        }
        // Demi-rampes : du plancher d'où elles partent, d'un demi-étage. La première relie les moitiés du dernier niveau.
        for r in o.rampes.iter().filter(|r| demi && r.axe.len() > 1) {
            let (de, a) = (dz(&r.axe[..1]), dz(&r.axe[r.axe.len() - 1..]));
            if k + 1 < niv || de < a {
                rampe(s, r, (z + de, h / 2.0), k);
            }
        }
        if k + 1 == niv && enterre.is_none() {
            // Au dernier niveau, la file du joint porte encore le demi-plateau haut.
            for (q, cle) in o.poteaux.iter().zip(&o.poteaux_cles).filter(|x| demi && au_joint(o, milieu(x.0))) {
                s.prisme(q, Matiere::Poteau, r3(z + moities[0].1), r3(z + moities[1].1 - ep), k, cle);
            }
            break;
        }
        // Structure qui porte la dalle du dessus.
        let (ep, retombee) = enterre.filter(|_| k + 1 == niv).map_or((ep, o.plancher.retombee), |e| (e.couverture, e.couverture_retombee));
        let sous = |q: &[P2]| r3(z + dz(q) + h - ep);
        for (q, cle) in o.poteaux.iter().zip(&o.poteaux_cles) {
            s.prisme(q, Matiere::Poteau, cote(k, q), sous(q), k, cle);
        }
        for (q, cle) in o.poutres.iter().zip(&o.poutres_cles) {
            s.prisme(q, Matiere::Poutre, r3(sous(q) - retombee.max(0.05)), sous(q), k, cle);
            // Le long du joint, chaque demi-plateau a sa poutre.
            if demi && au_joint(o, milieu(q)) {
                let haut = r3(sous(q) + h / 2.0);
                s.prisme(q, Matiere::Poutre, r3(haut - retombee.max(0.05)), haut, k, cle);
            }
        }
        if let Some(x) = &o.enveloppe {
            for (q, cle) in x.voiles.iter().zip(&x.voiles_cles) {
                s.prisme(q, Matiere::Voile, cote(k, q), sous(q), k, cle);
            }
            for q in if k == o.arrivee.as_ref().map_or(0, |a| a.niveau) { &x.parois_entree } else { &x.parois } {
                paroi(s, x, q, (cote(k, q), sous(q)), k);
            }
        }
        // Rampes vers le niveau du dessus ; de R-1 au sol quand la rampe d'accès est dans le parc.
        let monte = if k + 1 < niv { h } else { enterre.map_or(0.0, |e| e.profondeur) };
        for r in o.rampes.iter().filter(|r| !demi && r.axe.len() > 1 && (k + 1 < niv || enterre.is_some_and(|e| !e.acces.dehors))) {
            rampe(s, r, (z, monte), k);
        }
    }
    if let Some(e) = enterre {
        s.niveaux.push(Niveau { z: 0.0, nom: "Surface".into() });
        surface(s, o, e);
    }
}
