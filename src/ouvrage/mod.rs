//! Parcs de stationnement en ouvrage (silos, puis enterrés) : trame structurelle, plateaux,
//! modèle BIM et export IFC.
//!
//! Lot 1 : silo à un niveau sur un plateau rectangulaire (modules de 16 m pour des places de 5,00 m
//! et des allées de 6,00 m), trame de densité longue (poteaux en façade et en dos à dos), moyenne ou
//! courte (poteaux en tête de place), plancher du système constructif retenu (`systemes`).

pub mod adaptees;
pub mod arrivee;
pub mod bim;
pub mod controle;
pub mod enterre;
pub mod enveloppe;
pub mod giration;
pub mod ifc;
pub mod noyaux;
pub use crate::normes;
pub mod pietons;
pub mod plateau;
pub mod systemes;

use crate::geom::{clean_ring, signed_area, v2, Quad, V2};
use crate::layout::{KIND_IRVE, KIND_PMR, KIND_PMR_IRVE, KIND_STD};
use crate::model::{Layout, Metrics, Site, StallOut, P2};
use crate::region;
use geo::{BooleanOps, MultiPolygon};
use normes::{neufert, nf, ps};
use enterre::Acces;
use plateau::{Densite, Emprise, Gabarit, Implantation, Plan};
use systemes::Systeme;
use serde::{Deserialize, Serialize};

/// Réglages d'un parc en ouvrage. Les dimensions de places et d'allées sont celles des
/// paramètres généraux (`Params`).
#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Ouvrage {
    pub actif: bool,
    /// Épaisseur de rive en façade (garde-corps, nez de dalle), en mètres. Hypothèse d'esquisse.
    pub facade: f64,
    /// Poteau : [le long des allées, en travers], en mètres. Pré-dimensionnement à confirmer (BET).
    pub poteau: [f64; 2],
    /// Places entre deux files de poteaux le long des allées.
    pub travee: u32,
    /// Places de rive le long des façades d'extrémité.
    pub rives: bool,
    /// Densité de la trame en travers : "longue", "moyenne" ou "courte".
    pub densite: Densite,
    /// Poteau en tête de place : du nu du poteau au bord de l'allée, en mètres.
    pub retrait: f64,
    /// Système constructif : "coule", "prefa" ou "mixte". Il fixe le plancher (épaisseur, retombée).
    pub systeme: Systeme,
    /// Sens des poutres : en travers des allées ou le long ; absent = celui du système. Sans effet sur
    /// une dalle sans poutre ni sur les solives d'un plancher mixte.
    pub poutres: Option<systemes::Sens>,
    /// Voiles de contreventement dans les façades.
    pub voiles: enveloppe::Voiles,
    /// Nature des façades, et part de vide des ventelles ou du mur (70 % au plus).
    pub parement: enveloppe::Parement,
    pub vide: f64,
    /// Largeur des bandes piétonnes prises dans les allées (m) ; 0 = aucune.
    pub pietons: f64,
    /// Direction imposée des allées (degrés) ; absente = optimisée.
    pub angle: Option<f64>,
    /// Emprise dessinée à la main ; absente = plus grand plateau de la zone constructible.
    pub emprise: Option<EmpriseIn>,
    /// Hauteur d'étage (plancher à plancher), en mètres.
    pub hauteur_etage: f64,
    /// Nombre de niveaux (rez-de-chaussée compris). Au-delà d'un, rampes droites.
    pub niveaux: u32,
    /// Niveau par lequel on entre dans un parc hors sol, 0 au rez ; absent : le rez, ou l'étage qui fait face à
    /// la voie quand elle est trop haute pour lui (voir `arrivee`).
    pub entree: Option<u32>,
    /// Parc enterré : tous les niveaux sous une dalle plantée (voir `enterre`).
    pub enterre: bool,
    /// Terre sur la dalle de couverture, et paroi périphérique (m).
    pub terre: f64,
    pub paroi: f64,
    /// Sprinkleurs à tous les niveaux ; d'office au-delà de deux (PS 29).
    pub sprinkleurs: bool,
    /// Rampe d'accès, et sa pente quand elle est dehors (fraction).
    pub acces: enterre::Acces,
    pub pente_acces: f64,
    /// Implantation des rampes : "auto", "rangee" (le long des allées) ou "pignon".
    pub implantation: Implantation,
    /// Pente des rampes (fraction) : 18 % au plus (NF P 91-100, § 3.4).
    pub pente_rampe: f64,
    /// Largeur des rampes droites à sens unique (m) : 3,00 m au moins (NF P 91-100, § 3.3).
    pub largeur_rampe: f64,
    /// Largeur de la voie des tours hélicoïdales (m) : 4,00 m au moins (NF P 91-100, § 3.3).
    pub voie_helice: f64,
    /// Montée et descente échangent leurs bouts (demi-tour du plateau).
    pub inverse: bool,
    /// Parc largement ventilé (PS 3) : distances aux escaliers de 50 et 30 m au lieu de 40 et 25.
    pub largement_ventile: bool,
    /// Rampes placées à la main : centre voulu de la montée puis de la descente (points du site),
    /// `null` pour une rampe laissée à sa place d'office. Rampes le long des allées seulement.
    pub rampes: Option<Vec<Option<P2>>>,
    /// Rez payant : voies à barrière, îlots et local d'accueil dans une rangée de façade.
    pub controle: bool,
    /// Nombre de voies du contrôle d'accès (1 à 4) : entrée, sortie, et réversibles entre les deux.
    pub voies_controle: u32,
    /// Demi-niveaux : "deux" ascenseurs (un par demi-plateau) ou un seul et un escalier de "liaison".
    pub ascenseurs_demi: noyaux::AscenseursDemi,
    /// Ascenseurs hors demi-niveaux : 1 ou 2, côte à côte.
    pub ascenseurs: u32,
    /// Largeur des volées d'escalier (m) : 0,90 m au moins (PS 13, § 3).
    pub volee: f64,
    /// Escaliers et ascenseurs placés à la main (coordonnées du site) ; absents = placement
    /// automatique.
    pub noyaux: Option<Vec<NoyauIn>>,
    pub nom: String,
}

impl Default for Ouvrage {
    fn default() -> Self {
        Ouvrage {
            actif: false,
            facade: 0.20,
            poteau: [0.30, 0.60],
            travee: 3,
            rives: true,
            densite: Densite::Longue,
            retrait: 0.65,
            systeme: Systeme::Coule,
            poutres: None,
            voiles: enveloppe::Voiles::Aucun,
            parement: enveloppe::Parement::Ouverte,
            vide: 0.60,
            pietons: 0.0,
            angle: None,
            emprise: None,
            hauteur_etage: 2.90,
            niveaux: 1,
            entree: None,
            enterre: false,
            terre: 0.30,
            paroi: 0.60,
            sprinkleurs: false,
            acces: enterre::Acces::Auto,
            pente_acces: 0.15,
            implantation: Implantation::Auto,
            pente_rampe: 0.18,
            largeur_rampe: neufert::RAMPE_SENS_UNIQUE.v,
            voie_helice: nf::VOIE_COURBE_SENS_UNIQUE.v,
            inverse: false,
            largement_ventile: true,
            rampes: None,
            controle: false,
            voies_controle: 3,
            ascenseurs_demi: noyaux::AscenseursDemi::Deux,
            ascenseurs: 1,
            volee: 0.9,
            noyaux: None,
            nom: "Parc de stationnement".into(),
        }
    }
}

/// Emprise du plateau saisie à la main : centre, longueur le long des allées `w`, largeur en
/// travers `h`, direction des allées `rot` (degrés). Les dimensions sont ramenées aux plus proches
/// réalisables ; `fixe` (−1, 0 ou 1 par axe local) désigne le côté qui ne bouge pas pendant ce
/// recalage, 0 gardant le centre.
/// Noyau placé à la main : nature et point du site, recalé par le moteur sur la place la plus proche.
#[derive(Deserialize, Clone, Debug)]
pub struct NoyauIn {
    pub nature: noyaux::Nature,
    pub p: P2,
}

#[derive(Deserialize, Clone, Debug)]
pub struct EmpriseIn {
    pub cx: f64,
    pub cy: f64,
    pub w: f64,
    pub h: f64,
    pub rot: f64,
    #[serde(default)]
    pub fixe: [f64; 2],
}

fn emprise_manuelle(g: &Gabarit, m: &EmpriseIn) -> Emprise {
    let (larg, long) = plateau::dimensions_proches(g, m.h, m.w);
    let r = m.rot.to_radians();
    let u = v2(r.cos(), r.sin());
    let v = u.left();
    let centre = v2(m.cx, m.cy)
        - u * (m.fixe[0] * (long - m.w) / 2.0)
        - v * (m.fixe[1] * (larg - m.h) / 2.0);
    Emprise {
        o: centre - u * (long / 2.0) - v * (larg / 2.0),
        u,
        v,
        largeur: larg,
        longueur: long,
    }
}

impl Ouvrage {
    /// Pente retenue : entre 5 % et 18 % (NF P 91-100, § 3.4).
    fn pente(&self) -> f64 {
        self.pente_rampe.clamp(0.05, nf::PENTE_RAMPE_MAX.v)
    }
    /// Longueur horizontale d'une rampe d'un étage, raccords R 10 en sommet et R 15 en pied compris. Les
    /// rampes d'un parc enterré qui montent jusqu'au sol franchissent aussi la terre : celles du dessous,
    /// à leur aplomb, ont la même longueur et une pente plus douce.
    pub fn longueur_rampe(&self) -> f64 {
        normes::longueur_rampe(if self.monte_au_sol() { self.profondeur() } else { self.hauteur_etage }, self.pente(), nf::RAYON_SOMMET_MIN.v, nf::RAYON_PIED_MIN.v)
    }
    /// Du sol de R-1 au terrain.
    pub fn profondeur(&self) -> f64 {
        self.hauteur_etage + self.terre
    }
    fn monte_au_sol(&self) -> bool {
        self.enterre && self.acces == Acces::Dedans
    }

    pub fn gabarit(&self, site: &Site) -> Gabarit {
        let p = &site.params;
        Gabarit {
            w: p.stall_w,
            d: p.stall_d,
            allee: p.aisle,
            facade: self.facade.max(0.0),
            pu: self.poteau[0].max(0.05),
            pv: self.poteau[1].max(0.05),
            travee: self.travee.max(1),
            rives: self.rives,
            densite: self.densite,
            retrait: self.retrait.max(0.0),
            rampe: (self.niveaux > 1 || self.monte_au_sol()).then(|| self.longueur_rampe()),
            rampe_largeur: self.largeur_rampe.clamp(nf::VOIE_DROITE_SENS_UNIQUE.v, 5.0),
            voie_helice: self.voie_helice.clamp(nf::VOIE_COURBE_SENS_UNIQUE.v, 6.0),
            implantation: self.implantation,
            ancres: [None; 2],
            hauteur: self.hauteur_etage,
            enterre: self.enterre,
        }
    }
}

/// Rampe : rectangle englobant, contour, axe dans le sens de la montée (ou de la descente),
/// extrémités de l'axe, pente et longueur mesurées sur l'axe (voie intérieure d'une demi-rampe à
/// double sens, NF P 91-100 § 3.4).
#[derive(Serialize, Clone, Debug, Default)]
pub struct RampeOut {
    pub q: [P2; 4],
    pub contour: Vec<P2>,
    pub axe: Vec<P2>,
    pub de: P2,
    pub a: P2,
    pub montee: bool,
    pub double_sens: bool,
    /// "droite", "u" (demi-rampe des demi-niveaux) ou "helice".
    pub forme: String,
    /// Vide intérieur (noyau d'une tour hélicoïdale).
    pub trou: Vec<P2>,
    pub pente: f64,
    pub longueur: f64,
    pub cle: String,
}

/// Épure de giration (NF P 91-100, § 3.3) : trajectoire, contour de la bande balayée, obstacles.
#[derive(Serialize, Clone, Debug, Default)]
pub struct GirationOut {
    pub cle: String,
    pub libelle: String,
    pub axe: Vec<P2>,
    pub contour: Vec<P2>,
    pub conflits: Vec<String>,
    /// Épure au bas d'une rampe (absente du dernier niveau) ; sinon en haut (absente du rez).
    pub bas: bool,
}

/// Voie du contrôle d'accès : emprise, sens ("entree", "sortie" ou "reversible").
#[derive(Serialize, Clone, Debug, Default)]
pub struct VoieOut {
    pub q: [P2; 4],
    pub sens: String,
}

/// Local d'accueil : emprise murs compris, nu intérieur, surface intérieure (m²).
#[derive(Serialize, Clone, Debug, Default)]
pub struct LocalOut {
    pub q: [P2; 4],
    pub interieur: [P2; 4],
    pub surface: f64,
}

/// Contrôle d'accès du rez payant (`controle`).
#[derive(Serialize, Clone, Debug, Default)]
pub struct ControleOut {
    pub voies: Vec<VoieOut>,
    pub ilots: Vec<[P2; 4]>,
    pub barrieres: Vec<[P2; 2]>,
    pub bornes: Vec<P2>,
    pub local: Option<LocalOut>,
    /// Places que le dispositif et son local prennent au rez.
    pub places_prises: usize,
}

/// Escalier ou ascenseur : emprise, porte sur l'axe de l'allée.
#[derive(Serialize, Clone, Debug, Default)]
pub struct NoyauOut {
    pub q: [P2; 4],
    pub porte: P2,
    pub ascenseur: bool,
    pub liaison: bool,
    /// Sas d'un escalier enterré : la moitié de l'emprise du côté de la porte.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sas: Option<[P2; 4]>,
    pub cle: String,
}

impl NoyauOut {
    /// Cage seule : l'emprise, moins le sas.
    pub fn cage(&self) -> [P2; 4] {
        let (q, Some(s)) = (self.q, self.sas) else { return self.q };
        let pres = |a: P2, b: P2| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.01;
        if pres(s[0], q[0]) { [s[1], q[1], q[2], s[2]] } else { [q[0], s[0], s[3], q[3]] }
    }
}

/// Demi-plateau d'un parc en demi-niveaux, et sa hauteur au-dessus de la cote du parc, au rez.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct MoitieOut {
    pub q: [P2; 4],
    pub z: f64,
}

/// Niveau, ou niveaux identiques, du plus haut au plus bas.
#[derive(Serialize, Clone, Debug, Default)]
pub struct EtageOut {
    /// "surface" (dessus d'un parc enterré), "dernier" (le plus haut), "courant" ou "rdc" (le plus bas) ;
    /// "entree" et "dessous" : niveau d'une passerelle, et ceux qui le séparent du rez.
    pub id: &'static str,
    pub nom: String,
    /// Premier et dernier niveau du groupe, comptés depuis le plus bas.
    pub de: u32,
    pub a: u32,
    /// Places d'un de ces niveaux.
    pub places: usize,
    /// Places propres au niveau, et places de `Layout::stalls` qu'il n'a pas.
    pub seules: Vec<[P2; 4]>,
    pub retirees: Vec<usize>,
    /// Une rampe part vers le haut, une rampe arrive du bas : épures de giration à ses extrémités.
    pub bas: bool,
    pub haut: bool,
}

/// Rampe d'accès d'un parc enterré.
#[derive(Serialize, Clone, Debug, Default)]
pub struct AccesOut {
    /// Dehors : une rampe droite à double sens ; sinon les rampes du parc montent jusqu'au sol.
    pub dehors: bool,
    pub pente: f64,
    /// Longueur de la rampe, sans le palier.
    pub longueur: f64,
    /// Dehors : rampe (du pied à la tête), palier, tranchée murs compris, ouverture dans la paroi.
    pub rampe: Option<[P2; 4]>,
    pub palier: Option<[P2; 4]>,
    pub tranchee: Option<[P2; 4]>,
    pub baie: Option<[P2; 4]>,
}

/// Emprise d'une gaine ou d'un local de désenfumage.
#[derive(Serialize, Clone, Debug, Default)]
pub struct AirOut {
    pub q: [P2; 4],
    pub extraction: bool,
}

/// Parc enterré (voir `enterre`).
#[derive(Serialize, Clone, Debug, Default)]
pub struct EnterreOut {
    pub terre: f64,
    pub paroi: f64,
    /// Du terrain au sol de R-1, puis au sol du dernier sous-sol (m).
    pub profondeur: f64,
    pub profondeur_totale: f64,
    /// Dalle de couverture : épaisseur, et retombée des poutres.
    pub couverture: f64,
    pub couverture_retombee: f64,
    pub sprinkleurs: bool,
    /// Sprinkleurs exigés par le nombre de niveaux (PS 29).
    pub sprinkleurs_exiges: bool,
    /// Stabilité au feu (min).
    pub feu: f64,
    pub compartiments: usize,
    pub murs: Vec<[P2; 4]>,
    pub portes: Vec<[P2; 4]>,
    pub gaines: Vec<AirOut>,
    pub locaux: Vec<AirOut>,
    /// Extraction et amenée d'air du compartiment le plus chargé (m³/h).
    pub extraction: f64,
    pub amenee: f64,
    /// Escaliers sans sas, et ascenseurs qui ne sont pas contre un sas.
    pub sans_sas: usize,
    /// Équipements restés sans place.
    pub manque: Vec<String>,
    pub acces: AccesOut,
    /// Voie de surface, de la rampe à l'entrée du terrain : contours et trous.
    pub voie: Vec<Vec<P2>>,
}

/// Bilan d'évacuation (PS 13) : distances admises, plus grande distance, places au-delà.
#[derive(Serialize, Clone, Debug, Default)]
pub struct EvacuationOut {
    pub largement_ventile: bool,
    pub limite_deux: f64,
    pub limite_un: f64,
    pub distance_max: f64,
    pub hors: usize,
    pub escaliers: usize,
    pub ascenseurs: usize,
    pub liaisons: usize,
    pub manuel: bool,
}

/// File de poteaux (axe de trame), prolongée de 3 m au-delà de la dalle.
#[derive(Serialize, Clone, Debug, Default)]
pub struct AxeOut {
    pub nom: String,
    pub a: P2,
    pub b: P2,
}

/// Plancher du système constructif (voir `systemes::Plancher`).
#[derive(Serialize, Clone, Debug, Default)]
pub struct PlancherOut {
    pub code: String,
    pub court: String,
    pub libelle: String,
    pub epaisseur: f64,
    pub retombee: f64,
    /// Hauteur d'étage minimale : 2,20 m sous plafond, 2,00 m sous poutre (NF P 91-100, § 3.2).
    pub hauteur_min: f64,
    pub source: String,
    /// Poutres ou solives : profil, section (m), solives (acier) ou poutres.
    pub ossature: Option<OssatureOut>,
}

/// Paroi de façade : emprise (nu extérieur d'abord, `q[0]` à `q[1]`) sur la hauteur d'un niveau couvert.
#[derive(Serialize, Clone, Debug, Default)]
pub struct EnveloppeOut {
    /// Voiles de contreventement, à tous les niveaux couverts, et leurs clés BIM.
    pub voiles: Vec<[P2; 4]>,
    pub voiles_cles: Vec<String>,
    /// "ouverte", "ventelles" ou "maconnerie", et part de vide des deux dernières.
    pub parement: String,
    pub vide: f64,
    /// Parois d'un niveau courant, et de celui par lequel on entre, où les entrées les coupent.
    pub parois: Vec<[P2; 4]>,
    pub parois_entree: Vec<[P2; 4]>,
    /// Part ouverte des deux façades opposées les plus ouvertes ; absente quand toutes sont à 75 m ou plus.
    pub ouvert: Option<f64>,
    /// Surface ouverte d'un niveau (m²).
    pub surface: f64,
}

/// Circulation des piétons : bandes dans les allées et passages (`q[0]` à `q[1]` dans le sens de la marche).
#[derive(Serialize, Clone, Debug, Default)]
pub struct PietonsOut {
    pub largeur: f64,
    pub bandes: Vec<[P2; 4]>,
    pub passages: Vec<[P2; 4]>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct OssatureOut {
    /// Poutres en travers des allées (sinon le long).
    pub travers: bool,
    pub profil: String,
    pub b: f64,
    pub h: f64,
    pub solive: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct OuvrageOut {
    /// Contour de la dalle.
    pub dalle: [P2; 4],
    /// Direction des allées (degrés).
    pub angle: f64,
    pub largeur: f64,
    pub longueur: f64,
    pub modules: u32,
    pub demi_module: bool,
    /// Plus grande distance entre deux files de poteaux voisines, en travers des allées.
    pub portee: f64,
    pub systeme: String,
    pub plancher: PlancherOut,
    /// Matériau des poteaux pour les types BIM : "BA" ou "Acier".
    pub poteau_materiau: String,
    pub axes: Vec<AxeOut>,
    pub poteaux: Vec<[P2; 4]>,
    pub poteaux_cles: Vec<String>,
    /// Poutres ou solives (empreinte en plan) et leurs clés BIM.
    pub poutres: Vec<[P2; 4]>,
    pub poutres_cles: Vec<String>,
    pub allees: Vec<[P2; 4]>,
    pub allees_cles: Vec<String>,
    /// Clé BIM de chaque place, dans l'ordre de `Layout::stalls`.
    pub places_cles: Vec<String>,
    pub places_rive: usize,
    pub places_modules: usize,
    pub niveaux: u32,
    /// Places d'un niveau courant, du rez et du dernier niveau.
    pub places_niveau: usize,
    pub places_rdc: usize,
    pub places_dernier: usize,
    /// Places propres au rez et au dernier niveau, en plus de celles de l'étage courant
    /// (`Layout::stalls`) : là où l'épure de giration d'un bout de rampe n'a pas lieu d'être.
    pub places_rdc_seul: Vec<[P2; 4]>,
    pub places_dernier_seul: Vec<[P2; 4]>,
    /// Places de l'étage courant (indices dans `Layout::stalls`) absentes du rez : prises par le
    /// contrôle d'accès et son local.
    pub places_rdc_retirees: Vec<usize>,
    /// Rez payant : contrôle d'accès, s'il est demandé et qu'une rangée de façade peut le recevoir.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controle: Option<ControleOut>,
    /// Implantation des rampes retenue : "rangee", "pignon", "demi", ou vide sans rampe.
    pub implantation: String,
    /// Demi-niveaux décalés : chaque niveau compte deux demi-plateaux.
    pub demi_niveaux: bool,
    /// Demi-niveaux : le demi-plateau bas, puis le haut, un demi-étage au-dessus. Celui par lequel on entre au rez
    /// est de plain-pied ; sur un versant, le bas porte la cote du parc.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub moities: Vec<MoitieOut>,
    /// Plateaux inclinés : les deux modules montent d'un demi-étage chacun.
    pub plateaux_inclines: bool,
    /// Rampes droites : emprise de la voie, axe dans le sens de parcours (de → à), pente, longueur.
    pub rampes: Vec<RampeOut>,
    pub girations: Vec<GirationOut>,
    /// Escaliers et ascenseur (plusieurs niveaux), et le bilan d'évacuation.
    pub noyaux: Vec<NoyauOut>,
    pub evacuation: Option<EvacuationOut>,
    /// Voiles et façades (plusieurs niveaux).
    pub enveloppe: Option<EnveloppeOut>,
    pub pietons: Option<PietonsOut>,
    pub etages: Vec<EtageOut>,
    /// Arrivée par un étage : passerelle et pose sur la pente.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrivee: Option<arrivee::ArriveeOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enterre: Option<EnterreOut>,
    pub surface: f64,
    pub m2_place: f64,
    pub hauteur_etage: f64,
    pub dalle_ep: f64,
    /// Altitude du sol fini (m NGF).
    pub cote: f64,
    pub nom: String,
}

impl OuvrageOut {
    /// Hauteur du plancher en un point, par rapport à celle du niveau : celle de son demi-plateau.
    pub fn decalage(&self, p: P2) -> f64 {
        let [bas, haut] = self.moities[..] else { return 0.0 };
        // Le joint est entre les deux derniers coins du bas et les deux premiers du haut.
        let (a, b, dedans) = (v2(haut.q[0][0], haut.q[0][1]), v2(haut.q[1][0], haut.q[1][1]), v2(haut.q[2][0], haut.q[2][1]));
        let cote = |p: V2| (b - a).cross(p - a);
        if cote(v2(p[0], p[1])) * cote(dedans) > 0.0 { haut.z } else { bas.z }
    }
}

/// Longueur en mètres, deux décimales, virgule.
pub(crate) fn fr2(x: f64) -> String {
    format!("{x:.2}").replace('.', ",")
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}
fn p2(p: V2) -> P2 {
    [r3(p.x), r3(p.y)]
}

/// Orientations à essayer (degrés, modulo 90) : directions des limites, puis un balayage tous les 3°.
fn angles_candidats(rings: &[Vec<V2>]) -> Vec<f64> {
    let mut a: Vec<f64> = Vec::new();
    for r in rings {
        for i in 0..r.len() {
            let d = r[(i + 1) % r.len()] - r[i];
            if d.len() > 5.0 {
                a.push((d.y.atan2(d.x).to_degrees().rem_euclid(90.0) * 10.0).round() / 10.0);
            }
        }
    }
    a.extend((0..30).map(|k| k as f64 * 3.0));
    let mut out: Vec<f64> = Vec::new();
    for x in a {
        if !out.iter().any(|y| (x - y).abs() < 0.05 || (x - y).abs() > 89.95) {
            out.push(x);
        }
    }
    out
}

/// Parc en ouvrage. Enterré, sa rampe d'accès est dehors ou dans le parc : celle demandée, sinon l'autre.
pub fn solve(site: &Site, o: &Ouvrage) -> Layout {
    if !o.enterre {
        return hors_sol(site, o);
    }
    let regle = enterre::regles(o, site.params.stall_w);
    let avec = |acces: Acces| resoudre(site, &Ouvrage { acces, ..regle.clone() }, None);
    let dehors_d_abord = o.acces == Acces::Dehors || (o.acces == Acces::Auto && regle.niveaux == 1);
    let (premier, second) = if dehors_d_abord { (Acces::Dehors, Acces::Dedans) } else { (Acces::Dedans, Acces::Dehors) };
    let (mut out, pose) = avec(premier);
    if pose == Pose::Aucune || (pose == Pose::Serree && o.acces == Acces::Auto) {
        let (autre, ailleurs) = avec(second);
        if ailleurs == Pose::Bonne || (ailleurs != Pose::Aucune && pose == Pose::Aucune) {
            out = autre;
            if o.acces == premier {
                out.warnings.insert(0, format!("Rampe d'accès : {}", if premier == Acces::Dehors { "aucune place dehors, elle est dans le parc" } else { "aucune place dans le parc, elle est dehors" }));
            }
        } else if pose == Pose::Aucune {
            out.warnings.insert(0, "Rampe d'accès : aucune place, ni dehors ni dans le parc".into());
        }
    }
    if o.niveaux > enterre::NIVEAUX_MAX {
        out.warnings.insert(0, format!("Parc enterré : {} niveaux au plus", enterre::NIVEAUX_MAX));
    }
    out
}

/// Silo : on y entre par le rez, ou par un étage quand la voie est trop haute pour lui.
fn hors_sol(site: &Site, o: &Ouvrage) -> Layout {
    let lieu = || region::build(site).and_then(|z| arrivee::Lieu::new(site, o, &z));
    // Par l'entrée du projet, sinon par un autre point de la limite que longe la même voie.
    let par_un_etage = |l: arrivee::Lieu| match resoudre(site, o, Some(&l)) {
        (out, Pose::Bonne) => Some(out),
        _ => {
            let (out, Pose::Bonne) = resoudre(site, o, Some(&l.le_long())) else { return None };
            let a = out.ouvrage.as_ref()?.arrivee.as_ref()?;
            // Le parc de cette entrée-là, seule : le calcul suivant, entrée déplacée, redonne le même.
            let ailleurs = a.site(site);
            let seul = region::build(&ailleurs).and_then(|z| arrivee::Lieu::new(&ailleurs, o, &z)).map(|l| resoudre(&ailleurs, o, Some(&l)));
            let avis = format!("Entrée déplacée de {:.0} m le long de la voie, pour que la passerelle rejoigne le parc", a.glisse);
            let mut out = seul.filter(|x| x.1 == Pose::Bonne).map_or(out, |x| x.0);
            out.warnings.insert(0, avis);
            Some(out)
        }
    };
    if o.entree.is_some_and(|k| k > 0) {
        let Some(l) = lieu() else { return resoudre(site, o, None).0 };
        let refus = arrivee::refus(&l);
        return par_un_etage(l).unwrap_or_else(|| {
            let mut out = resoudre(site, o, None).0;
            out.warnings.insert(0, refus);
            out
        });
    }
    let out = resoudre(site, o, None).0;
    // Aucune entrée praticable, et la première sous la voie : la rejoindre d'en haut.
    let trop_haute = || crate::plateforme::calculer(site, &out).is_some_and(|p| p.entrees.iter().all(|e| e.depassement() > 0.0) && p.entrees.first().is_some_and(|e| e.ecart < 0.0));
    if o.entree.is_none() && out.ouvrage.is_some() && trop_haute() {
        if let Some(haut) = lieu().and_then(par_un_etage) {
            return haut;
        }
    }
    out
}

/// Rampe d'accès d'un parc enterré : sans place, posée mais mal reliée à l'entrée, ou bien reliée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pose {
    Aucune,
    Serree,
    Bonne,
}

/// Plateau d'un niveau : emprise optimisée dans la zone stationnable, puis construction. `lieu` : on y entre
/// par un étage ; sans passerelle possible, la pose est `Aucune`.
fn resoudre(site: &Site, o: &Ouvrage, lieu: Option<&arrivee::Lieu>) -> (Layout, Pose) {
    let p = &site.params;
    let mut out = Layout::default();
    let Some(z) = region::build(site) else {
        out.warnings.push("Parcelle invalide".into());
        return (out, Pose::Bonne);
    };
    let mut g = o.gabarit(site);
    let rings = region::rings_of(&z.b, 15.0);
    let (angles, impose) = match (o.angle, p.quick, p.angle_hint) {
        (Some(a), _, _) => (vec![a], true),
        (None, true, Some(h)) => (vec![h.rem_euclid(90.0)], false),
        _ => (angles_candidats(&rings), false),
    };
    let parcel_area = signed_area(&z.parcel).abs();
    out.setback_line = region::rings_of(&z.setback, 1.0)
        .iter()
        .map(|r| r.iter().map(|q| p2(*q)).collect())
        .collect();
    out.metrics = Metrics {
        parcel_area: r3(parcel_area),
        buildable_area: r3(region::mp_area(&z.b)),
        ..Default::default()
    };
    if p.slant < 89.5 {
        out.warnings.push("Silo : places à 90° seulement dans ce lot".into());
    }
    // Poteaux en tête de place : rangées (densités moyenne et courte, profondeur du poteau en
    // travers) et places de rive (profondeur le long des allées).
    let tetes: Vec<f64> = [(g.densite != Densite::Longue, g.pv), (g.rives, g.pu)]
        .into_iter()
        .filter_map(|(oui, ep)| oui.then_some(ep))
        .collect();
    if !tetes.is_empty() {
        if g.retrait < 0.65 - 1e-9 {
            out.warnings
                .push("Poteaux à moins de 0,65 m de l'allée : places à élargir (NF P 91-100, tab. 3)".into());
        }
        if tetes.iter().any(|ep| g.retrait + ep > 1.25 + 1e-9) {
            out.warnings
                .push("Poteaux au-delà de 1,25 m de l'allée : gêne à l'ouverture des portières (Neufert p. 274)".into());
        }
    }
    let e = if let Some(m) = &o.emprise {
        let e = emprise_manuelle(&g, m);
        let dalle = MultiPolygon::new(vec![region::to_poly(&[
            e.monde(v2(0.0, 0.0)),
            e.monde(v2(e.longueur, 0.0)),
            e.monde(v2(e.longueur, e.largeur)),
            e.monde(v2(0.0, e.largeur)),
        ])]);
        let hors = |zone: &MultiPolygon<f64>| region::mp_area(&dalle.difference(zone)) > 0.5;
        if hors(&MultiPolygon::new(vec![region::to_poly(&z.parcel)])) {
            out.warnings.push("La dalle dépasse la parcelle".into());
        } else if hors(&z.b) {
            out.warnings
                .push("La dalle sort de la zone constructible (reculs, bâtiments, servitudes, espaces verts)".into());
        }
        e
    } else if let Some(l) = lieu {
        let Some((e, i)) = l.chercher(&g, o, &rings, &angles, impose) else { return (out, Pose::Aucune) };
        g.implantation = i;
        e
    } else {
        let Some((e, _)) = plateau::chercher(&g, &rings, &angles, 0.5, impose) else {
            out.warnings.push("Emprise trop petite pour une rangée de places et son allée".into());
            return (out, Pose::Bonne);
        };
        e
    };
    let e = match lieu {
        Some(l) => l.orienter(e, plateau::construire(&g, e.largeur, e.longueur).is_some_and(|p| p.versant()), o.inverse),
        None => repere_usuel(e, o.inverse),
    };
    // Rampes placées à la main : points du site ramenés dans le repère du plateau.
    let mut g = g;
    for (i, p) in o.rampes.iter().flatten().take(2).enumerate() {
        g.ancres[i] = p.map(|p| {
            let d = v2(p[0], p[1]) - e.o;
            v2(d.dot(e.u), d.dot(e.v))
        });
    }
    let Some(mut plan) = plateau::construire(&g, e.largeur, e.longueur) else {
        out.warnings.push("Emprise trop petite pour une rangée de places et son allée".into());
        return (out, Pose::Bonne);
    };
    if o.enterre {
        enterre::sans_poteaux_de_rive(&mut plan);
        if o.monte_au_sol() {
            plan.degagements = enterre::degagements(&plan);
        }
    }
    // Escaliers et ascenseur au-delà d'un niveau (PS 13), et dès le premier sous-sol.
    let evac = (o.niveaux > 1 || o.enterre).then(|| match &o.noyaux {
        Some(saisis) => {
            // Points du site ramenés dans le repère du plateau (u, v orthonormés).
            let local = |p: P2| {
                let d = v2(p[0], p[1]) - e.o;
                v2(d.dot(e.u), d.dot(e.v))
            };
            let s: Vec<(noyaux::Nature, V2)> = saisis.iter().map(|n| (n.nature, local(n.p))).collect();
            noyaux::fixer(&mut plan, &g, o.largement_ventile, &s, o.volee)
        }
        None => noyaux::placer(&mut plan, &g, o.largement_ventile, o.ascenseurs_demi, o.ascenseurs, o.volee),
    });
    let haut = lieu.map(|l| l.arrivee(&e, &plan, &g));
    if let Some(None) = haut {
        return (out, Pose::Aucune);
    }
    let haut = haut.flatten();
    // Les places adaptées se groupent près de l'entrée.
    let acces = match &haut {
        Some(a) => { let q = a.axe[a.axe.len() - 1]; let d = v2(q[0], q[1]) - e.o; v2(d.dot(e.u), d.dot(e.v)) }
        None => acces_local(site, &e, plan_milieu(&plan)),
    };
    // Parc enterré : rampe d'accès dehors, puis recoupements et désenfumage dans ce qui reste.
    let sous_sol = o.enterre.then(|| {
        let passage = (o.acces == Acces::Dehors).then(|| choisir_passage(site, &z, o, &g, &e, &plan)).flatten();
        let prises = passage.as_ref().map(|x| x.0.retirees.clone()).unwrap_or_default();
        let equipement = enterre::equiper(&mut plan, &g, o, &prises);
        SousSol { retirees: prises.into_iter().chain(equipement.retirees.iter().cloned()).collect(), passage, equipement }
    });
    let pose = match &sous_sol {
        Some(s) if o.acces == Acces::Dehors => s.passage.as_ref().map_or(Pose::Aucune, |p| if p.1 { Pose::Bonne } else { Pose::Serree }),
        Some(_) if plan.rampes.is_empty() => Pose::Aucune,
        _ => Pose::Bonne,
    };
    let niveaux = o.niveaux.max(1) as usize;
    let en_plus = if o.monte_au_sol() { plan.places_rdc.len() } else if niveaux > 1 { plan.places_rdc.len() + plan.places_dernier.len() } else { 0 };
    let retirees = sous_sol.as_ref().map(|s| &s.retirees[..]).or(haut.as_ref().map(|a| &a.retirees[..])).unwrap_or_default();
    let usages = adaptees::placer(&mut plan, &site.params, niveaux, en_plus, retirees, acces);
    remplir(&mut out, site, o, &g, &e, &plan, &usages, evac.as_ref(), sous_sol.as_ref(), haut, &z);
    // Tour hors de la dalle en travers (tour en façade) : la recherche ne voit que la dalle.
    let hors_dalle = |q: &V2| q.y < -1e-6 || q.y > plan.largeur() + 1e-6;
    if plan.rampes.iter().filter(|r| r.contour.iter().any(hors_dalle)).any(|r| {
        let tour = MultiPolygon::new(vec![region::to_poly(&r.contour.iter().map(|&q| e.monde(q)).collect::<Vec<_>>())]);
        region::mp_area(&tour.difference(&z.b)) > 0.5
    }) {
        out.warnings.push("La tour hélicoïdale sort de la zone constructible (reculs, bâtiments, servitudes, espaces verts)".into());
    }
    (out, pose)
}

/// Ce qu'un parc enterré ajoute au plateau : rampe dehors, recoupements, désenfumage, et clés des places
/// absentes de R-1.
struct SousSol {
    /// Rampe d'accès dehors, et si elle rejoint l'entrée sans virage serré.
    passage: Option<(enterre::Passage, bool)>,
    equipement: enterre::Equipement,
    retirees: Vec<String>,
}

fn contour(p: &[P2]) -> Vec<V2> {
    clean_ring(&p.iter().map(|q| v2(q[0], q[1])).collect::<Vec<_>>())
}

/// Ce que ni la rampe d'accès ni la voie de surface ne traversent.
fn obstacles(site: &Site) -> Vec<Vec<V2>> {
    site.buildings.iter().map(|b| &b.poly).chain(&site.landscapes).chain(&site.basins).map(|p| contour(p)).filter(|r| r.len() >= 3).collect()
}

/// Première entrée du terrain et direction vers l'intérieur.
fn entree(site: &Site, z: &region::Zones) -> Option<(V2, V2)> {
    let n = site.parcel.len();
    let en = site.entries.iter().find(|en| en.edge < n)?;
    let (a, b) = (site.parcel[en.edge], site.parcel[(en.edge + 1) % n]);
    let d = v2(b[0] - a[0], b[1] - a[1]);
    Some((v2(a[0], a[1]) + d * en.t, d.norm().left() * z.parcel_sign))
}

/// Largeur de la rampe d'accès dehors : deux voies et leurs chasse-roues (Neufert, 6,50 m), 5,50 m au
/// moins si la suite de places est plus courte (NF P 91-100, § 3.3). La plus proche de l'entrée qui la
/// rejoint sans virage serré ; à défaut, la plus proche.
fn choisir_passage(site: &Site, z: &region::Zones, o: &Ouvrage, g: &Gabarit, e: &Emprise, plan: &Plan) -> Option<(enterre::Passage, bool)> {
    let longueur = normes::longueur_rampe(o.profondeur(), o.pente_acces, nf::RAYON_SOMMET_MIN.v, nf::RAYON_PIED_MIN.v);
    let libre = obstacles(site)
        .into_iter()
        .chain(site.exclusions.iter().map(|p| contour(p)).filter(|r| r.len() >= 3))
        .fold(MultiPolygon::new(vec![region::to_poly(&z.parcel)]), |l, r| l.difference(&MultiPolygon::new(vec![region::to_poly(&r)])));
    let but = entree(site, z);
    [neufert::RAMPE_DOUBLE_SENS.v, nf::VOIE_DROITE_DOUBLE_SENS.v].into_iter().find_map(|large| {
        let mut l: Vec<(f64, enterre::Passage)> = enterre::passages(plan, g, large, longueur)
            .into_iter()
            .filter(|x| region::mp_area(&MultiPolygon::new(vec![region::to_poly(&x.tranchee().map(|q| e.monde(q)))]).difference(&libre)) < 0.5)
            .map(|x| (but.map_or(0.0, |(p, _)| (e.monde(x.tete + x.dehors * nf::LONGUEUR_DEBOUCHE.v) - p).len()), x))
            .collect();
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some(but) = but else { return l.into_iter().next().map(|x| (x.1, true)) };
        let relie = |x: &enterre::Passage| {
            let (obstacles, trajet) = trajet_dehors(site, e, plan, x, but);
            enterre::chemin(&z.parcel, &obstacles, &trajet, false).is_some()
        };
        let bonne = l.iter().position(|x| relie(&x.1));
        (!l.is_empty()).then(|| (l.swap_remove(bonne.unwrap_or(0)).1, bonne.is_some()))
    })
}

/// Route à double sens de la rampe d'accès dehors à l'entrée, et ce qu'elle contourne : son axe tourne à
/// la limite des deux voies.
fn trajet_dehors(site: &Site, e: &Emprise, plan: &Plan, p: &enterre::Passage, arrivee: (V2, V2)) -> (Vec<Vec<V2>>, enterre::Trajet) {
    let bout = e.monde(p.tete + p.dehors * nf::LONGUEUR_DEBOUCHE.v);
    let mut obstacles = obstacles(site);
    obstacles.extend(plan.noyaux.iter().map(|x| &x.q).chain([&p.rampe]).map(|q| q.map(|p| e.monde(p)).to_vec()));
    (obstacles, enterre::Trajet { amorce: Vec::new(), tete: (bout, (bout - e.monde(p.tete)).norm()), arrivee, demi: nf::VOIE_DROITE_DOUBLE_SENS.v / 2.0, rayon: nf::RAYON_EXTERIEUR_MIN.v })
}

/// Oriente le repère pour la lecture du plan : files numérotées de gauche à droite, depuis le bout
/// de la montée, et lettrées de bas en haut ; `inverse` lui fait faire un demi-tour. La dalle garde
/// son centre ; le repère reste direct, sans quoi on roulerait à gauche.
fn repere_usuel(e: Emprise, inverse: bool) -> Emprise {
    let centre = e.o + e.u * (e.longueur / 2.0) + e.v * (e.largeur / 2.0);
    let u = if e.u.x < -1e-9 || (e.u.x.abs() <= 1e-9 && e.u.y < 0.0) {
        -e.u
    } else {
        e.u
    };
    let u = if inverse { -u } else { u };
    let v = u.left();
    Emprise {
        o: centre - u * (e.longueur / 2.0) - v * (e.largeur / 2.0),
        u,
        v,
        ..e
    }
}

fn plan_milieu(plan: &Plan) -> V2 {
    v2(plan.longueur() / 2.0, 0.0)
}

/// Premier accès du site dans le repère du plateau ; `defaut` sans accès.
fn acces_local(site: &Site, e: &Emprise, defaut: V2) -> V2 {
    acces_locaux(site, e).first().copied().unwrap_or(defaut)
}

/// Accès du site dans le repère du plateau.
fn acces_locaux(site: &Site, e: &Emprise) -> Vec<V2> {
    site.entries
        .iter()
        .filter(|en| en.edge < site.parcel.len())
        .map(|en| {
            let (a, b) = (site.parcel[en.edge], site.parcel[(en.edge + 1) % site.parcel.len()]);
            let p = v2(a[0] + (b[0] - a[0]) * en.t, a[1] + (b[1] - a[1]) * en.t) - e.o;
            v2(p.dot(e.u), p.dot(e.v))
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn remplir(out: &mut Layout, site: &Site, o: &Ouvrage, g: &Gabarit, e: &Emprise, plan: &Plan, usages: &adaptees::Usages, evac: Option<&noyaux::Evacuation>, sous_sol: Option<&SousSol>, haut: Option<arrivee::ArriveeOut>, z: &region::Zones) {
    let p = &site.params;
    let w = |q: V2| e.monde(q);
    let quad = |q: &[V2; 4]| [p2(w(q[0])), p2(w(q[1])), p2(w(q[2])), p2(w(q[3]))];
    let (larg, long) = (plan.largeur(), plan.longueur());

    out.stalls = plan
        .places
        .iter()
        .zip(usages)
        .map(|(pl, &(k, e))| StallOut { q: quad(&pl.q), k, e })
        .collect();
    // Places : niveau courant (le plan affiché) ; au rez et au dernier niveau, les places des
    // épures de giration inutiles à ces niveaux en plus.
    let niv = o.niveaux.max(1) as usize;
    // Pente d'une rampe : celle des réglages pour les rampes droites ; un demi-étage sur l'axe de
    // la voie intérieure pour une demi-rampe en U.
    // Enterré, jusqu'au sol : les rampes entre niveaux ont la longueur de celle qui sort, plus haute.
    let au_sol = o.monte_au_sol();
    let pente = |r: &plateau::RampeLoc| match r.forme {
        plateau::Forme::Droite if au_sol => normes::pente_rampe(o.hauteur_etage, r.longueur, nf::RAYON_SOMMET_MIN.v, nf::RAYON_PIED_MIN.v),
        plateau::Forme::Droite => o.pente(),
        plateau::Forme::DemiU => o.hauteur_etage / 2.0 / r.longueur,
        plateau::Forme::Helice => o.hauteur_etage / r.longueur,
        plateau::Forme::Virage => 0.0,
        plateau::Forme::Plateau => o.hauteur_etage / 2.0 / r.longueur,
    };
    let rives = |v: &[plateau::PlaceLoc]| v.iter().filter(|pl| pl.rive).count();
    let n_niv = out.stalls.len();
    // Rez payant : contrôle d'accès au plus près de l'accès du site.
    let ctrl = (o.controle && haut.is_none()).then(|| {
        controle::placer(plan, o.poteau, acces_local(site, e, plan_milieu(plan)), o.voies_controle)
    });
    let ctrl = ctrl.flatten();
    if o.controle && haut.is_some() {
        out.warnings.push("Contrôle d'accès : au rez seulement, on entre ici par un étage".into());
    } else if o.controle && ctrl.is_none() {
        out.warnings.push("Rez payant : aucune rangée de façade ne peut recevoir le contrôle d'accès et son local".into());
    }
    let moins = ctrl.as_ref().map_or(0, |c| c.retirees.len() - c.elargies.len());
    // Une passerelle traverse une rangée : ces places manquent au niveau par lequel on entre.
    let passage: Option<(u32, Vec<usize>)> = haut.as_ref().map(|a| (a.niveau, (0..n_niv).filter(|&i| a.retirees.contains(&plan.places[i].cle)).collect()));
    let perdues = passage.as_ref().map_or(0, |p| p.1.len());
    // Enterré : R-1 perd les places du passage de la rampe et des locaux de ventilateurs ; il ne gagne
    // celles des épures du bas que si aucune rampe n'en part.
    let retirees_haut: Vec<usize> = sous_sol.map_or(Vec::new(), |s| (0..n_niv).filter(|&i| s.retirees.contains(&plan.places[i].cle)).collect());
    let (n_rdc, n_dernier) = match sous_sol {
        Some(_) => {
            let haut = n_niv - retirees_haut.len() + if au_sol { 0 } else { plan.places_dernier.len() };
            if niv > 1 { (n_niv + plan.places_rdc.len(), haut) } else { let n = haut + if au_sol { plan.places_rdc.len() } else { 0 }; (n, n) }
        }
        None => (n_niv + plan.places_rdc.len() - moins, n_niv + plan.places_dernier.len() - if passage.as_ref().is_some_and(|p| p.0 as usize == niv - 1) { perdues } else { 0 }),
    };
    let rive_niv = rives(&plan.places);
    let (n, rive) = if sous_sol.is_some() {
        let n = if niv > 1 { n_rdc + (niv - 2) * n_niv + n_dernier } else { n_dernier };
        (n, (niv * rive_niv).saturating_sub(retirees_haut.iter().filter(|&&i| plan.places[i].rive).count()))
    } else if niv > 1 {
        let au_dernier = passage.as_ref().is_some_and(|p| p.0 as usize == niv - 1);
        (
            n_rdc + (niv - 2) * n_niv + n_dernier - if au_dernier { 0 } else { perdues },
            niv * rive_niv + rives(&plan.places_rdc) + rives(&plan.places_dernier) - passage.iter().flat_map(|p| &p.1).filter(|&&i| plan.places[i].rive).count(),
        )
    } else {
        (n_niv - moins, rive_niv)
    };

    // Chaussée : réunion des allées.
    let aq: Vec<Quad> = plan
        .allees
        .iter()
        .map(|(q, _)| Quad([w(q[0]), w(q[1]), w(q[2]), w(q[3])]))
        .collect();
    let paved = crate::mp_of_quads(&aq);
    out.paved = region::rings_of(&paved, 0.5)
        .iter()
        .map(|r| r.iter().map(|q| p2(*q)).collect())
        .collect();

    // Dalle : l'emprise, moins les bouts occupés par les tours quand elles sont hors de la dalle.
    let rt = plan.retrait;
    let corners = [v2(rt, 0.0), v2(long - rt, 0.0), v2(long - rt, larg), v2(rt, larg)];
    let ext = 3.0;
    let mut axes: Vec<AxeOut> = Vec::new();
    for (i, &u) in plan.axes_u.iter().enumerate() {
        axes.push(AxeOut {
            nom: (i + 1).to_string(),
            a: p2(w(v2(u, -ext))),
            b: p2(w(v2(u, larg + ext))),
        });
    }
    for (k, &v) in plan.axes_v.iter().enumerate() {
        axes.push(AxeOut {
            nom: plateau::lettre(k),
            a: p2(w(v2(rt - ext, v))),
            b: p2(w(v2(long - rt + ext, v))),
        });
    }
    let (hu, hv) = (g.pu / 2.0, g.pv / 2.0);
    let surface = larg * (long - 2.0 * rt);
    let angle = e.u.y.atan2(e.u.x).to_degrees().rem_euclid(180.0);
    // Mêmes usages à tous les niveaux, sauf les places prises au rez par le contrôle d'accès.
    let compte = |f: &dyn Fn(&(u8, bool)) -> bool| {
        let prises = ctrl.as_ref().map_or(0, |c| c.retirees.iter().filter(|&&i| usages.get(i).is_some_and(f)).count());
        usages.iter().filter(|&u| f(u)).count() * niv - prises
    };
    out.metrics.stalls = n;
    out.metrics.pmr = compte(&|u| u.0 == KIND_PMR || u.0 == KIND_PMR_IRVE);
    out.metrics.irve = compte(&|u| u.0 == KIND_IRVE || u.0 == KIND_PMR_IRVE);
    out.metrics.irve_equipped = compte(&|u| u.1);
    out.metrics.standard = n - compte(&|u| u.0 != KIND_STD);
    out.metrics.pmr_required = adaptees::exige(n, p.pmr_ratio);
    out.metrics.irve_required = adaptees::exige(n, p.irve_ratio);
    out.metrics.irve_equipped_required = adaptees::bornes(n, p);
    out.metrics.paved_area = r3(surface * niv as f64);
    out.metrics.perimeter_stalls = rive;
    out.metrics.interior_stalls = n - rive;
    if n > 0 {
        out.metrics.m2_paved_per_stall = r3(surface * niv as f64 / n as f64);
        out.metrics.m2_parcel_per_stall = r3(out.metrics.parcel_area / n as f64);
    }
    // Pas d'espaces verts calculés en ouvrage : la parcelle hors dalle n'est pas qualifiée.
    out.metrics.green_area = 0.0;
    out.angle = r3(angle);
    out.row_aisle = p.aisle;

    // Plancher du système constructif : portée en travers, travées le long des rangées et aux
    // extrémités ; poutres ou solives de poteau à poteau.
    let portee = plan.axes_v.windows(2).map(|p| p[1] - p[0]).fold(0.0, f64::max);
    let (t_rangees, t_bouts) = plateau::travees(plan);
    let pl = systemes::plancher(o.systeme, g.densite, o.poutres, portee, t_rangees, t_bouts);
    let poutres = pl.ossature.as_ref().map_or(Vec::new(), |os| plateau::ossature(plan, os.sens, os.b));
    out.warnings.extend(pl.alertes.iter().cloned());
    // Enterré : sous la dalle de couverture aussi, plus épaisse que les autres.
    let couverture = sous_sol.map(|_| enterre::couverture(&pl, o.terre));
    let h_min = couverture.as_ref().map_or(0.0, |c| c.hauteur_min()).max(pl.hauteur_min());
    if o.hauteur_etage < h_min - 1e-9 {
        out.warnings.push(format!(
            "Hauteur d'étage de {} m sous le minimum de {} m (NF P 91-100, § 3.2 : 2,20 m sous plafond, 2,00 m sous poutre ; {})",
            fr2(o.hauteur_etage),
            fr2(h_min),
            if couverture.is_some() { "dalle de couverture".to_string() } else { pl.court.clone() }
        ));
    }
    let tw = g.travee as f64 * g.w;
    if o.systeme == Systeme::Prefa && ((tw / systemes::DAP_LARGEUR).round() * systemes::DAP_LARGEUR - tw).abs() > 1e-6 {
        out.warnings.push(format!(
            "Travée de {} m : dalles alvéolées de 1,20 m à démoduler au droit des poteaux (places de 2,40 m : travées multiples de 1,20 m)",
            fr2(tw)
        ));
    }

    // Rampes : implantation possible, épures de giration dégagées, hauteur libre perpendiculaire
    // à la rampe (2,00 m, majorée de la flèche du raccord de sommet, NF P 91-100, § 3.2) sous le
    // plancher du dessus.
    if niv > 1 || au_sol {
        if plan.rampes.is_empty() {
            out.warnings.extend(plan.refus.iter().cloned());
        }
        for gi in plan.girations.iter().filter(|gi| !gi.conflits.is_empty()) {
            out.warnings.push(format!(
                "Giration : {} gênée par {} (NF P 91-100, § 3.3 : voie de 4,00 m en courbe, rayon extérieur de 8,50 m)",
                gi.libelle.to_lowercase(),
                gi.conflits.join(", ")
            ));
        }
        if o.pente_rampe > nf::PENTE_RAMPE_MAX.v + 1e-9 && plan.rampes.iter().any(|r| r.forme == plateau::Forme::Droite) {
            out.warnings.push("Pente des rampes ramenée à 18 % (NF P 91-100, § 3.4)".into());
        }
        if let Some(r) = plan.rampes.iter().find(|r| r.forme == plateau::Forme::Plateau) {
            if pente(r) > neufert::PLANCHER_INCLINE_MAX.v + 1e-9 {
                out.warnings.push(format!(
                    "Plateaux inclinés à {} % : Neufert conseille 6 % au plus (rangées plus longues)",
                    fr2(pente(r) * 100.0)
                ));
            }
            out.warnings.push(
                "Plateaux inclinés : places PMR sur une partie horizontale, dévers de 2 % au plus (arrêté du 20 avril 2017, art. 3)".into(),
            );
        }
        if let Some(r) = plan.rampes.iter().find(|r| matches!(r.forme, plateau::Forme::DemiU | plateau::Forme::Helice) && pente(r) > nf::PENTE_RAMPE_MAX.v + 1e-9) {
            out.warnings.push(format!(
                "Rampe courbe à {} % dans l'axe de la voie (intérieure), plus de 18 % (NF P 91-100, § 3.4)",
                (pente(r) * 100.0).round()
            ));
        }
        if let Some(r) = plan.rampes.iter().find(|r| au_sol && r.forme == plateau::Forme::Helice && o.profondeur() / r.longueur > nf::PENTE_RAMPE_MAX.v) {
            out.warnings.push(format!("Rampe d'accès à {} %, plus de 18 % (NF P 91-100, § 3.4)", (100.0 * o.profondeur() / r.longueur).round()));
        }
        let p_max = plan.rampes.iter().map(&pente).fold(0.0, f64::max);
        let libre = (o.hauteur_etage - pl.epaisseur) * p_max.atan().cos();
        let requis = nf::HAUTEUR_RAMPE.v + normes::fleche(nf::RAYON_SOMMET_MIN.v);
        if libre < requis - 1e-9 {
            out.warnings.push(format!(
                "Hauteur libre sur rampe de {} m sous le minimum de {} m (NF P 91-100, § 3.2 : 2,00 m perpendiculaires à la rampe, plus la flèche du raccord)",
                fr2(libre),
                fr2(requis)
            ));
        }
    }
    if let Some(ev) = evac {
        if ev.hors > 0 {
            out.warnings.push(format!(
                "PS 13 : {} places au-delà de {} m d'un escalier ({} m hors de deux escaliers opposés), mesurés dans l'axe des circulations",
                ev.hors,
                fr2(ev.limites.0),
                fr2(ev.limites.1)
            ));
        }
        if o.largement_ventile && larg >= ps::PSLV_DISTANCE_FACADES.v && long >= ps::PSLV_DISTANCE_FACADES.v {
            out.warnings.push("PS 3 : façades opposées à 75 m ou plus, le parc n'est pas largement ventilé".into());
        }
        if !ev.portes_genees.is_empty() {
            out.warnings.push(format!("Noyaux : porte dans l'épure de giration d'une rampe ({})", ev.portes_genees.iter().map(|c| c.trim_start_matches("NY/")).collect::<Vec<_>>().join(", ")));
        }
        if ev.etroites > 0 {
            out.warnings.push(format!("Escaliers : {} dans une seule place, faute de voisine libre pour des volées de {} m", ev.etroites, fr2(o.volee)));
        }
        if plan.noyaux.iter().any(|n| n.liaison) {
            out.warnings.push("Demi-niveaux : un seul ascenseur, places PMR sur son demi-plateau ; escalier de liaison vers l'autre".into());
        }
    }
    if let Some(s) = sous_sol {
        out.warnings.extend(s.equipement.manque.iter().map(|m| format!("Parc enterré : aucune place pour {m}")));
        if let Some(ev) = evac.filter(|ev| ev.sans_sas > 0) {
            out.warnings.push(format!("PS 13 : {} escalier ou ascenseur sans sas, faute de place voisine libre", ev.sans_sas));
        }
    }
    out.warnings.push(if sous_sol.is_some() {
        "Parc enterré : paroi, couverture et désenfumage pré-dimensionnés, à confirmer par les études de sol, de structure et de désenfumage".into()
    } else if niv > 1 {
        "Silo : cages d'escalier et d'ascenseur dans l'emprise d'une place, à dimensionner".into()
    } else {
        "Silo, lot 1 : plateau unique, sans rampes ni noyaux".into()
    });
    let dalle = [0, 1, 2, 3].map(|i| p2(w(corners[i])));
    // Demi-niveaux : au rez, on entre de plain-pied. Si c'est par le demi-plateau haut, l'autre est sous le sol.
    let demi_etage = o.hauteur_etage / 2.0;
    let en_haut = |a: V2| enveloppe::entree(plan, a, p.entry_w) > larg / 2.0;
    let acces = acces_locaux(site, e);
    let par_le_haut = match &ctrl {
        Some(c) => c.voies.first().is_some_and(|v| v.0[0].y > larg / 2.0),
        None => acces.first().is_some_and(|&a| en_haut(a)),
    };
    let enfonce = if plan.demi_niveaux() && haut.is_none() && par_le_haut { demi_etage } else { 0.0 };
    if plan.demi_niveaux() && haut.is_none() && acces.iter().skip(1).any(|&a| en_haut(a) != par_le_haut) {
        out.warnings.push(format!("Demi-niveaux : au rez, une autre entrée donne sur le demi-plateau à {} m de la voie", fr2(demi_etage)));
    }
    out.ouvrage = Some(OuvrageOut {
        dalle,
        angle: r3(angle),
        largeur: r3(larg),
        longueur: r3(long),
        modules: plan.travers.modules,
        demi_module: plan.travers.demi,
        portee: r3(portee),
        systeme: o.systeme.nom().into(),
        plancher: PlancherOut {
            code: pl.code.clone(),
            court: pl.court.clone(),
            libelle: pl.libelle.clone(),
            epaisseur: r3(pl.epaisseur),
            retombee: r3(pl.retombee),
            hauteur_min: r3(h_min),
            source: pl.source.into(),
            ossature: pl.ossature.as_ref().map(|os| OssatureOut {
                travers: os.sens == systemes::Sens::Travers,
                profil: os.profil.clone(),
                b: r3(os.b),
                h: r3(os.h),
                solive: os.solive,
            }),
        },
        poteau_materiau: o.systeme.materiau_poteau().into(),
        axes,
        poteaux: plan
            .poteaux
            .iter()
            .map(|po| quad(&[po.c + v2(-hu, -hv), po.c + v2(hu, -hv), po.c + v2(hu, hv), po.c + v2(-hu, hv)]))
            .collect(),
        poteaux_cles: plan.poteaux.iter().map(|po| po.cle.clone()).collect(),
        poutres: poutres.iter().map(|(q, _)| quad(q)).collect(),
        poutres_cles: poutres.iter().map(|(_, c)| c.clone()).collect(),
        allees: plan.allees.iter().map(|(q, _)| quad(q)).collect(),
        allees_cles: plan.allees.iter().map(|(_, c)| c.clone()).collect(),
        places_cles: plan.places.iter().map(|pl| pl.cle.clone()).collect(),
        places_rive: rive_niv,
        places_modules: n_niv - rive_niv,
        niveaux: niv as u32,
        places_niveau: n_niv,
        places_rdc: n_rdc,
        places_dernier: n_dernier,
        places_rdc_seul: plan.places_rdc.iter().map(|pl| quad(&pl.q)).chain(ctrl.iter().flat_map(|c| c.elargies.iter().map(&quad))).collect(),
        places_rdc_retirees: ctrl.as_ref().map(|c| c.retirees.clone()).unwrap_or_default(),
        controle: ctrl.as_ref().map(|c| ControleOut {
            voies: c
                .voies
                .iter()
                .map(|(q, sens)| VoieOut {
                    q: quad(q),
                    sens: match sens {
                        controle::Sens::Entree => "entree",
                        controle::Sens::Sortie => "sortie",
                        controle::Sens::Reversible => "reversible",
                    }
                    .into(),
                })
                .collect(),
            ilots: c.ilots.iter().map(&quad).collect(),
            barrieres: c.barrieres.iter().map(|s| [p2(w(s[0])), p2(w(s[1]))]).collect(),
            bornes: c.bornes.iter().map(|&b| p2(w(b))).collect(),
            local: c.local.as_ref().map(|l| LocalOut { q: quad(&l.q), interieur: quad(&l.interieur), surface: r3(l.surface) }),
            places_prises: moins,
        }),
        places_dernier_seul: plan.places_dernier.iter().map(|pl| quad(&pl.q)).collect(),
        implantation: plan.implantation.map_or(String::new(), |i| i.nom().into()),
        demi_niveaux: plan.demi_niveaux(),
        moities: if plan.demi_niveaux() {
            [(0.0, larg / 2.0, 0.0 - enfonce), (larg / 2.0, larg, demi_etage - enfonce)]
                .map(|(a, b, z)| MoitieOut { q: quad(&[v2(rt, a), v2(long - rt, a), v2(long - rt, b), v2(rt, b)]), z: r3(z) })
                .to_vec()
        } else {
            Vec::new()
        },
        plateaux_inclines: plan.implantation == Some(Implantation::Inclines),
        rampes: plan
            .rampes
            .iter()
            .map(|r| {
                let (de, a) = if r.montee { (r.bas, r.haut) } else { (r.haut, r.bas) };
                RampeOut {
                    q: quad(&r.q),
                    contour: r.contour.iter().map(|&q| p2(w(q))).collect(),
                    axe: r.axe.iter().map(|&q| p2(w(q))).collect(),
                    de: p2(w(de)),
                    a: p2(w(a)),
                    montee: r.montee,
                    double_sens: r.double_sens,
                    forme: r.forme.nom().into(),
                    trou: r.trou.iter().map(|&q| p2(w(q))).collect(),
                    pente: r3(pente(r)),
                    longueur: r3(r.longueur),
                    cle: r.cle.clone(),
                }
            })
            .collect(),
        girations: plan
            .girations
            .iter()
            .map(|gi| GirationOut {
                cle: gi.cle.clone(),
                libelle: gi.libelle.clone(),
                axe: gi.axe.iter().map(|&q| p2(w(q))).collect(),
                contour: gi.contour.iter().map(|&q| p2(w(q))).collect(),
                conflits: gi.conflits.clone(),
                bas: gi.bas(),
            })
            .collect(),
        noyaux: plan
            .noyaux
            .iter()
            .map(|n| NoyauOut { q: quad(&n.q), porte: p2(w(n.porte)), ascenseur: n.ascenseur, liaison: n.liaison, sas: n.sas.as_ref().map(quad), cle: n.cle.clone() })
            .collect(),
        evacuation: evac.map(|ev| EvacuationOut {
            largement_ventile: o.largement_ventile,
            limite_deux: ev.limites.0,
            limite_un: ev.limites.1,
            distance_max: r3(ev.distance_max),
            hors: ev.hors,
            escaliers: plan.noyaux.iter().filter(|n| !n.ascenseur && !n.liaison).count(),
            ascenseurs: plan.noyaux.iter().filter(|n| n.ascenseur).count(),
            liaisons: plan.noyaux.iter().filter(|n| n.liaison).count(),
            manuel: ev.manuel,
        }),
        arrivee: haut.clone(),
        etages: etages(plan, niv, &quad, ctrl.as_ref(), sous_sol.map(|_| (au_sol, &retirees_haut)), passage.as_ref(), [n_rdc, n_niv, n_dernier]),
        enterre: sous_sol.zip(couverture).map(|(s, c)| {
            let x = &s.equipement;
            let air = |l: &[([V2; 4], bool)]| l.iter().map(|(q, extraction)| AirOut { q: quad(q), extraction: *extraction }).collect();
            let passage = s.passage.as_ref().map(|p| &p.0);
            let (voie, defaut) = voie_de_surface(site, e, plan, passage, z);
            match defaut {
                enterre::Defaut::Aucun => {}
                enterre::Defaut::Serree => out.warnings.push("Voie de surface : virages trop serrés entre la rampe et l'entrée (rayon extérieur de 8,50 m, NF P 91-100, § 3.3)".into()),
                enterre::Defaut::Coupee => out.warnings.push("Voie de surface : aucun passage entre la rampe et l'entrée du terrain".into()),
            }
            let longueur = passage.map_or_else(|| plan.rampes.first().map_or(0.0, |r| r.longueur), |p| (p.tete - p.pied).len());
            EnterreOut {
                terre: o.terre,
                paroi: g.facade,
                profondeur: r3(o.profondeur()),
                profondeur_totale: r3(o.profondeur() + (niv - 1) as f64 * o.hauteur_etage),
                couverture: r3(c.epaisseur),
                couverture_retombee: r3(c.retombee),
                sprinkleurs: o.sprinkleurs,
                sprinkleurs_exiges: niv as f64 > ps::NIVEAUX_SANS_SPRINKLEURS.v,
                feu: ps::FEU[usize::from(o.sprinkleurs)].v,
                compartiments: x.compartiments,
                murs: x.murs.iter().map(&quad).collect(),
                portes: x.portes.iter().map(&quad).collect(),
                gaines: air(&x.gaines),
                locaux: air(&x.locaux),
                extraction: r3(x.debit),
                amenee: r3(x.debit * ps::AMENEE.v),
                sans_sas: evac.map_or(0, |ev| ev.sans_sas),
                manque: x.manque.iter().map(|m| m.to_string()).collect(),
                acces: AccesOut {
                    dehors: passage.is_some(),
                    pente: r3(match (passage, plan.rampes.first()) {
                        (Some(_), _) => o.pente_acces,
                        (None, Some(r)) if r.forme == plateau::Forme::Droite => o.pente(),
                        (None, Some(r)) => o.profondeur() / r.longueur,
                        _ => 0.0,
                    }),
                    longueur: r3(longueur),
                    rampe: passage.map(|p| quad(&p.rampe)),
                    palier: passage.map(|p| quad(&p.palier)),
                    tranchee: passage.map(|p| quad(&p.tranchee())),
                    baie: passage.map(|p| quad(&p.baie)),
                },
                voie,
            }
        }),
        enveloppe: (niv > 1 && sous_sol.is_none()).then(|| {
            let vide = o.vide.clamp(0.0, enveloppe::VIDE_MAX);
            let voies: Vec<[V2; 4]> = ctrl.as_ref().map_or(Vec::new(), |c| c.voies.iter().map(|v| v.0).collect());
            let r = enveloppe::Reglages { parement: o.parement, voiles: o.voiles, vide, facade: g.facade, libre: (o.hauteur_etage - pl.epaisseur).max(0.1), entree: p.entry_w };
            let x = enveloppe::construire(plan, &r, &acces, &voies, haut.as_ref().map(|a| a.baie), &haut.as_ref().map_or([vec![enfonce], vec![0.0], vec![enfonce, 0.0], vec![enfonce, 0.0]], |a| a.terre.clone()));
            let murs = |l: &[(enveloppe::Cote, (f64, f64))]| l.iter().map(|(c, t)| quad(&c.boite(*t, (0.0, enveloppe::MUR)))).collect();
            EnveloppeOut {
                voiles: x.voiles.iter().map(|v| quad(&v.0)).collect(),
                voiles_cles: x.voiles.iter().map(|v| v.1.clone()).collect(),
                parement: o.parement.nom().into(),
                vide,
                parois: murs(&x.parois),
                parois_entree: murs(&x.parois_entree),
                ouvert: x.ouvert.map(r3),
                surface: r3(x.surface),
            }
        }),
        pietons: (o.pietons > 0.0).then(|| {
            let x = pietons::placer(plan, o.pietons);
            PietonsOut { largeur: r3(x.largeur), bandes: x.bandes.iter().map(quad).collect(), passages: x.passages.iter().map(quad).collect() }
        }),
        surface: r3(surface),
        m2_place: if n > 0 { r3(surface * niv as f64 / n as f64) } else { 0.0 },
        hauteur_etage: o.hauteur_etage,
        dalle_ep: r3(pl.epaisseur),
        cote: 0.0, // celle de la plate-forme, calculée ensuite
        nom: o.nom.clone(),
    });
}

/// Niveaux distincts, du plus haut au plus bas. `sous_sol` : la rampe d'accès est dans le parc, places
/// absentes de R-1 ; `passage` : niveau d'une passerelle, places qu'elle lui prend ; `n` : places du plus
/// bas, d'un niveau courant et du plus haut.
fn etages(plan: &Plan, niv: usize, quad: &dyn Fn(&[V2; 4]) -> [P2; 4], ctrl: Option<&controle::Controle>, sous_sol: Option<(bool, &Vec<usize>)>, passage: Option<&(u32, Vec<usize>)>, n: [usize; 3]) -> Vec<EtageOut> {
    let q = |l: &[plateau::PlaceLoc]| -> Vec<[P2; 4]> { l.iter().map(|p| quad(&p.q)).collect() };
    let haut = niv as u32 - 1;
    // Un parc enterré se compte depuis le sol : R-1 en haut.
    let nom = |k: u32| match sous_sol {
        Some(_) => format!("R-{}", niv as u32 - k),
        None if k == 0 => "RDC".into(),
        None => format!("R+{k}"),
    };
    let au_sol = sous_sol.is_some_and(|s| s.0);
    let retirees_haut = sous_sol.map(|s| s.1.clone()).or(passage.filter(|p| p.0 == haut).map(|p| p.1.clone())).unwrap_or_default();
    let mut out = Vec::new();
    if sous_sol.is_some() {
        out.push(EtageOut { id: "surface", nom: "Surface".into(), de: niv as u32, a: niv as u32, ..Default::default() });
        if niv == 1 {
            let seules = if au_sol { q(&plan.places_rdc) } else { Vec::new() };
            out.push(EtageOut { id: "dernier", nom: nom(0), places: n[2], seules, retirees: retirees_haut, bas: au_sol, ..Default::default() });
            return out;
        }
    }
    if niv > 1 {
        let seules = if au_sol { Vec::new() } else { q(&plan.places_dernier) };
        out.push(EtageOut { id: "dernier", nom: nom(haut), de: haut, a: haut, places: n[2], seules, retirees: retirees_haut, bas: au_sol, haut: true });
    }
    if niv > 2 {
        // Le niveau d'une passerelle se montre à part, entre ceux du dessus et ceux du dessous.
        let suites = match passage.filter(|p| p.0 < haut) {
            Some((k, prises)) => vec![("courant", k + 1, haut - 1, &[][..]), ("entree", *k, *k, &prises[..]), ("dessous", 1, k - 1, &[][..])],
            None => vec![("courant", 1, haut - 1, &[][..])],
        };
        for (id, de, a, prises) in suites.into_iter().filter(|s| s.1 <= s.2) {
            let (premier, second) = if sous_sol.is_some() { (a, de) } else { (de, a) };
            let nom = if de == a { nom(a) } else { format!("{} à {}", nom(premier), nom(second)) };
            out.push(EtageOut { id, nom, de, a, places: n[1] - prises.len(), retirees: prises.to_vec(), bas: true, haut: true, ..Default::default() });
        }
    }
    let seules = q(&plan.places_rdc).into_iter().chain(ctrl.iter().flat_map(|c| c.elargies.iter().map(quad))).collect();
    out.push(EtageOut { id: "rdc", nom: nom(0), places: n[0], seules, retirees: ctrl.map(|c| c.retirees.clone()).unwrap_or_default(), bas: niv > 1, ..Default::default() });
    out
}

/// Voie de surface d'un parc enterré, de ses rampes à l'entrée du terrain ; vide sans entrée.
fn voie_de_surface(site: &Site, e: &Emprise, plan: &Plan, passage: Option<&enterre::Passage>, z: &region::Zones) -> (Vec<Vec<P2>>, enterre::Defaut) {
    let Some((bord, n)) = entree(site, z) else { return (Vec::new(), enterre::Defaut::Aucun) };
    let (obstacles, trajets) = match passage {
        Some(p) => {
            let (o, t) = trajet_dehors(site, e, plan, p, (bord, n));
            (o, vec![t])
        }
        None => {
            let mut o = obstacles(site);
            o.extend(plan.noyaux.iter().map(|x| x.q.to_vec()).chain(plan.rampes.iter().map(|r| r.contour.clone())).map(|q| q.iter().map(|&p| e.monde(p)).collect::<Vec<_>>()));
            // Une voie par rampe ; on roule à droite à l'entrée.
            let demi = nf::VOIE_COURBE_SENS_UNIQUE.v / 2.0;
            let ecart = (site.params.entry_w / 2.0 - demi).max(0.0);
            let trajet = |r: &plateau::RampeLoc| {
                let haut = e.monde(r.haut);
                let (amorce, tete) = if r.forme == plateau::Forme::Droite {
                    (Vec::new(), (haut, (haut - e.monde(r.bas)).norm()))
                } else {
                    // On sort d'une tour en suivant l'épure du haut, jusqu'à son premier point dégagé.
                    let gi = plan.girations.iter().find(|gi| gi.rampe == r.cle && !gi.bas())?;
                    let mut axe: Vec<V2> = gi.axe.iter().map(|&q| e.monde(q)).collect();
                    if (axe[0] - haut).len() > (axe[axe.len() - 1] - haut).len() {
                        axe.reverse();
                    }
                    let tour: Vec<V2> = r.contour.iter().map(|&q| e.monde(q)).collect();
                    let i = axe.iter().position(|&p| !giration::dans_polygone(p, &tour)).filter(|&i| i > 0)?;
                    (axe[..i].to_vec(), (axe[i], (axe[i] - axe[i - 1]).norm()))
                };
                let droite = -n.left() * if r.montee { -1.0 } else { 1.0 };
                Some(enterre::Trajet { amorce, tete, arrivee: (bord + droite * ecart, n), demi, rayon: nf::RAYON_EXTERIEUR_MIN.v - demi })
            };
            (o, plan.rampes.iter().filter_map(trajet).collect())
        }
    };
    let (aire, defaut) = enterre::voie(&z.parcel, &obstacles, &trajets);
    (region::rings_of(&aire, 0.5).iter().map(|r| r.iter().map(|q| p2(*q)).collect()).collect(), defaut)
}
