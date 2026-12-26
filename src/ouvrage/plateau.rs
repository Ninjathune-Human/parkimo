//! Plateau de silo à grande portée : modules de rangées doubles (place + allée + place) côte à
//! côte, poteaux en façade et sur les lignes de dos à dos, places de rive le long des façades
//! d'extrémité, allées transversales aux deux bouts.
//!
//! Repère local : u le long des allées, v en travers ; origine au coin de la dalle.
//!
//! Poteaux, à cheval sur une séparation de places ou contre l'allée transversale :
//! - au fond de place, dans le premier mètre (≤ 1,10 m, NF P 91-100 fig. 2) ; la largeur au droit
//!   de l'obstacle reste d'au moins 2,00 m pour des places de 2,30 m et plus ;
//! - en tête de place (densités moyenne et courte, places de rive), le nu à `retrait` du bord de
//!   l'allée : 0,65 m au moins sans surlargeur (NF P 91-100, tab. 3), le poteau entier dans les
//!   1,25 m côté allée pour garder libre la zone des portières (Neufert p. 274).

use super::giration::{self, Trace, Troncon};
use super::normes::{neufert, nf};
use super::systemes::Sens;
use crate::geom::{rotate_rings, strip_intervals, v2, V2};
use serde::Deserialize;
use std::f64::consts::{FRAC_PI_2, PI};

/// Densité de la trame en travers des allées.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Densite {
    /// Files en façade et sur les lignes de dos à dos : portée d'un module (16 m).
    #[default]
    Longue,
    /// Files en tête des deux rangées de chaque dos à dos, en retrait de l'allée.
    Moyenne,
    /// Files en tête de chaque rangée, de part et d'autre de chaque allée.
    Courte,
}

/// Implantation des rampes droites entre niveaux (voir `docs/corpus-rampes.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Implantation {
    /// Celle qui garde le plus de places par niveau courant.
    #[default]
    Auto,
    /// Le long des allées, dans la rangée de façade : montée depuis le premier bout contre la
    /// façade v bas, descente depuis le second contre la façade opposée.
    Rangee,
    /// En travers des allées, dans les bandes de pignon : montée à un bout, descente à l'autre.
    Pignon,
    /// Demi-niveaux décalés (système d'Humy) : deux demi-plateaux d'un module, décalés d'un
    /// demi-étage, reliés à chaque bout par une demi-rampe en U à double sens.
    #[serde(rename = "demi")]
    DemiNiveaux,
    /// Tours hélicoïdales à sens unique, montée à un bout, descente à l'autre, un tour par niveau,
    /// porte sur l'allée transversale.
    Helice,
    /// Plateaux inclinés : deux modules en pente de sens opposés, chacun d'un demi-étage sur la
    /// longueur des rangées, reliés à chaque bout par un demi-tour horizontal à double sens.
    Inclines,
    /// Tours hélicoïdales hors de la dalle : mêmes tours, à la même place, mais la dalle s'arrête à
    /// la file de poteaux derrière l'allée transversale ; la tour, adossée au pignon, n'entre dans
    /// la dalle que par sa porte. Plateaux rectangulaires et libres, sans places de pignon.
    #[serde(rename = "helice_ext")]
    HeliceExt,
    /// Une tour hélicoïdale à double sens au premier bout (Neufert, rampe courbe à deux voies) :
    /// voie intérieure pour monter, voie extérieure pour descendre, un tour par niveau, une porte
    /// sur l'allée transversale où les deux sens se croisent. Le second bout garde une bande de
    /// pignon ordinaire.
    #[serde(rename = "helice_double")]
    HeliceDouble,
    /// La même tour au milieu de la façade haute, en grande partie hors de la dalle : l'allée la
    /// plus haute s'élargit devant elle pour que ses deux voies prolongent les deux voies de la
    /// tour ; on y entre et on en sort dans le sens de l'allée, sans quart de tour.
    #[serde(rename = "helice_facade")]
    HeliceFacade,
    /// La même tour au milieu des rangées, portes à l'ouest : elle coupe les allées qu'elle croise,
    /// les deux allées qui l'encadrent passent de part et d'autre et bouclent la circulation ; allée
    /// des portes de 8,10 m à l'ouest de la tour, allée transversale à l'est.
    #[serde(rename = "helice_centre")]
    HeliceCentre,
    /// La même tour contre l'allée transversale du premier bout, élargie à 8,10 m (allée des
    /// portes), les allées passant autour : sur un plan carré, le parking entoure la tour.
    #[serde(rename = "helice_anneau")]
    HeliceAnneau,
    /// Un seul module et, le long de sa façade haute, hors des rangées, une rampe droite à double sens : le
    /// plus étroit des parcs à rampe.
    Laterale,
}

impl Implantation {
    pub fn nom(self) -> &'static str {
        match self {
            Implantation::Auto => "auto",
            Implantation::Rangee => "rangee",
            Implantation::Pignon => "pignon",
            Implantation::DemiNiveaux => "demi",
            Implantation::Helice => "helice",
            Implantation::Inclines => "inclines",
            Implantation::HeliceExt => "helice_ext",
            Implantation::HeliceDouble => "helice_double",
            Implantation::HeliceFacade => "helice_facade",
            Implantation::HeliceCentre => "helice_centre",
            Implantation::HeliceAnneau => "helice_anneau",
            Implantation::Laterale => "laterale",
        }
    }
}

/// Forme d'une rampe : droite, demi-rampe en U (demi-niveaux), hélice, demi-tour horizontal et
/// plateau incliné (plateaux inclinés ; un plateau incliné garde ses places).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Forme {
    #[default]
    Droite,
    DemiU,
    Helice,
    Virage,
    Plateau,
}

impl Forme {
    pub fn nom(self) -> &'static str {
        match self {
            Forme::Droite => "droite",
            Forme::DemiU => "u",
            Forme::Helice => "helice",
            Forme::Virage => "virage",
            Forme::Plateau => "plateau",
        }
    }
}

/// Dimensions du plateau.
#[derive(Clone, Copy, Debug)]
pub struct Gabarit {
    /// Largeur de place.
    pub w: f64,
    /// Longueur de place.
    pub d: f64,
    pub allee: f64,
    /// Épaisseur de rive en façade (garde-corps, nez de dalle), du nu extérieur au fond des places.
    pub facade: f64,
    /// Poteau : dimension le long des allées.
    pub pu: f64,
    /// Poteau : dimension en travers.
    pub pv: f64,
    /// Places entre deux files de poteaux.
    pub travee: u32,
    /// Places de rive le long des façades d'extrémité.
    pub rives: bool,
    pub densite: Densite,
    /// Poteau en tête de place : du nu du poteau au bord de l'allée.
    pub retrait: f64,
    /// Plusieurs niveaux : longueur horizontale des rampes droites (raccords compris).
    pub rampe: Option<f64>,
    /// Largeur de la voie de rampe à sens unique.
    pub rampe_largeur: f64,
    /// Largeur de la voie d'une tour hélicoïdale (voie intérieure d'une tour à double sens).
    pub voie_helice: f64,
    pub implantation: Implantation,
    /// Rampes placées à la main (montée, descente) : centre voulu, en repère du plateau.
    pub ancres: [Option<V2>; 2],
    /// Hauteur d'étage (plancher à plancher).
    pub hauteur: f64,
    /// Parc enterré : des plateaux plans seulement, sous une même dalle.
    pub enterre: bool,
}

impl Gabarit {
    /// Rayon d'une tour hélicoïdale (Neufert, voie intérieure de 4,00 m), augmenté de ce que la voie a en plus.
    fn large(&self, rayon: super::normes::Val) -> f64 {
        rayon.v + self.voie_helice - (neufert::HELICE_VOIE_EXT.v - neufert::HELICE_VOIE_INT.v)
    }
    /// Module de rangée double : place + allée + place.
    pub fn module(&self) -> f64 {
        2.0 * self.d + self.allee
    }
    /// Deux demi-plateaux d'un module reliés à chaque bout par un U à double sens : demi-niveaux
    /// décalés ou plateaux inclinés (plusieurs niveaux).
    pub fn en_u(&self) -> bool {
        self.rampe.is_some() && matches!(self.implantation, Implantation::DemiNiveaux | Implantation::Inclines)
    }
    /// Tours hélicoïdales retenues (plusieurs niveaux).
    pub fn helice(&self) -> bool {
        self.rampe.is_some() && matches!(self.implantation, Implantation::Helice | Implantation::HeliceExt)
    }
    /// Tour hélicoïdale à double sens au premier bout.
    pub fn double(&self) -> bool {
        self.rampe.is_some() && self.implantation == Implantation::HeliceDouble
    }
    /// Une seule tour à double sens, montée et descente construites d'un seul tenant.
    fn une_tour(i: Implantation) -> bool {
        matches!(i, Implantation::HeliceDouble | Implantation::HeliceFacade | Implantation::HeliceCentre | Implantation::HeliceAnneau)
    }
    /// Tour à double sens contre l'allée transversale du premier bout, dans les rangées.
    fn anneau(&self) -> bool {
        self.rampe.is_some() && self.implantation == Implantation::HeliceAnneau
    }
    /// Largeur de l'allée transversale du premier bout : avec la tour à double sens, ses deux voies
    /// (au quart de l'allée) sont à l'écartement des axes des deux voies de la tour, 11,05 − 7,00 =
    /// 4,05 m, d'où 8,10 m.
    pub fn allee_x1(&self) -> f64 {
        if self.double() || self.anneau() {
            let (r_int, r_ext) = ((neufert::HELICE_VOIE_INT.v + self.large(neufert::HELICE_VOIE_EXT)) / 2.0, (self.large(neufert::HELICE2_EXT_INT) + self.large(neufert::HELICE2_EXT_EXT)) / 2.0);
            2.0 * (r_ext - r_int)
        } else {
            self.allee
        }
    }
    /// Bande du second bout : celle du premier, sauf avec la tour à double sens (bande ordinaire).
    fn bout2(&self) -> f64 {
        if self.double() || self.anneau() {
            if self.rives { self.d + self.allee } else { self.pu + self.allee }
        } else {
            self.bout()
        }
    }
    /// Rampe à double sens le long d'un seul module.
    pub fn laterale(&self) -> bool {
        self.rampe.is_some() && self.implantation == Implantation::Laterale
    }
    /// Rampe latérale : ses deux bords en travers. Sa voie côté module est à deux rayons de giration de l'allée :
    /// 13,00 m de demi-tour, à 2,00 m du bord de l'allée d'un côté, à 1,50 m de celui de la rampe de l'autre.
    fn bande_laterale(&self) -> (f64, f64) {
        let demi_tour = self.d + giration::marge() + 2.0 * giration::rayon() - giration::demi_droite();
        let v0 = self.facade + demi_tour.max(self.module() + self.pv);
        (v0, v0 + nf::VOIE_DROITE_DOUBLE_SENS.v + 2.0 * (self.rampe_largeur - nf::VOIE_DROITE_SENS_UNIQUE.v).max(0.0))
    }
    /// Longueur de dalle qu'il faut à une rampe latérale de `lr` mètres : une allée transversale et un quart de
    /// tour à chaque bout.
    fn longueur_laterale(&self, lr: f64) -> f64 {
        lr + 2.0 * (self.facade + self.pu + giration::marge() + giration::rayon())
    }
    /// Tours hélicoïdales hors de la dalle.
    pub fn exterieur(&self) -> bool {
        self.rampe.is_some() && self.implantation == Implantation::HeliceExt
    }
    /// Joint entre les deux demi-plateaux (demi-niveaux, plateaux inclinés) : de quoi loger la voie
    /// intérieure du U (trajectoires des voies intérieures des deux allées à 2 × 6,75 m l'une de
    /// l'autre). 0,50 m pour des places de 5,00 m et des allées de 6,00 m.
    pub fn joint(&self) -> f64 {
        if self.en_u() {
            (2.0 * giration::double_sens().0 .0 - self.allee / 2.0 - 2.0 * self.d).max(0.0)
        } else {
            0.0
        }
    }
    /// Début (v) du module `k` : le joint des demi-niveaux s'ajoute au-delà du premier.
    fn vb(&self, k: u32) -> f64 {
        self.facade + k as f64 * self.module() + if k >= 1 { self.joint() } else { 0.0 }
    }
    /// Zone d'extrémité depuis le nu intérieur de la façade : rive (places de pignon ou rampe en
    /// pignon) et allée transversale ; en demi-niveaux, la demi-rampe en U au-delà de la file de
    /// façade (rayon extérieur de la voie extérieure : 11,50 m).
    fn bout(&self) -> f64 {
        if self.double() {
            // Tour contre la file de façade, axe de la voie intérieure sur la voie ouest de l'allée
            // transversale (au quart de l'allée), puis l'allée : 0,30 + 13,10 + 7,00 − 2,025 +
            // 8,10 = 26,475 m.
            let a1 = self.allee_x1();
            return self.pu + self.large(neufert::HELICE2_BORDURE) + (neufert::HELICE_VOIE_INT.v + self.large(neufert::HELICE_VOIE_EXT)) / 2.0 - a1 / 4.0 + a1;
        }
        if self.en_u() {
            let ((_, _), (re, he)) = giration::double_sens();
            return self.pu + re + he;
        }
        if self.helice() {
            // Tour contre la file de façade, voie de la tour alignée sur la voie ouest de l'allée
            // transversale (au quart de l'allée), puis l'allée transversale : 0,30 + 9,50 + 9,00 −
            // 1,50 − 1,50 + 6,00 = 21,80 m pour des allées de 6,00 m.
            let ve = self.large(neufert::HELICE_VOIE_EXT);
            return self.pu + self.large(neufert::HELICE_BORDURE) + ve - giration::demi_droite() - self.allee / 4.0 + self.allee;
        }
        if (self.rives && !self.laterale()) || (self.rampe.is_some() && self.implantation == Implantation::Pignon) {
            self.d + self.allee_x1()
        } else {
            self.pu + self.allee_x1()
        }
    }
}

/// Découpage en travers : modules entiers, demi-module (rangée + allée) éventuel, largeur utile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Travers {
    pub modules: u32,
    pub demi: bool,
    pub largeur: f64,
}

pub fn travers(g: &Gabarit, larg: f64) -> Option<Travers> {
    let m = g.module();
    if g.en_u() {
        // Deux demi-plateaux d'un module et leur joint.
        let largeur = 2.0 * g.facade + 2.0 * m + g.joint();
        return (larg + 1e-9 >= largeur).then_some(Travers { modules: 2, demi: false, largeur });
    }
    if g.laterale() {
        let largeur = g.bande_laterale().1 + g.pv + g.facade;
        return (larg + 1e-9 >= largeur).then_some(Travers { modules: 1, demi: false, largeur });
    }
    let dispo = larg - 2.0 * g.facade;
    if dispo <= 0.0 {
        return None;
    }
    let n = ((dispo + 1e-9) / m).floor() as u32;
    let demi_l = g.d + g.allee + g.pv;
    let demi = dispo - n as f64 * m + 1e-9 >= demi_l;
    if n == 0 && !demi {
        return None;
    }
    let largeur = 2.0 * g.facade + n as f64 * m + if demi { demi_l } else { 0.0 };
    Some(Travers {
        modules: n,
        demi,
        largeur,
    })
}

/// Découpage en long : places par rangée de module, début des rangées, longueur utile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Long {
    pub par_rangee: u32,
    pub debut: f64,
    /// Fin des rangées : `debut` + places ; la bande du second bout va de là à `longueur`.
    pub fin: f64,
    pub longueur: f64,
}

pub fn long(g: &Gabarit, l: f64) -> Option<Long> {
    let (debut, debut2) = (g.facade + g.bout(), g.facade + g.bout2());
    let n = ((l - debut - debut2 + 1e-9) / g.w).floor();
    if n < 1.0 {
        return None;
    }
    Some(Long {
        par_rangee: n as u32,
        debut,
        fin: debut + n * g.w,
        longueur: debut + debut2 + n * g.w,
    })
}

/// Files de poteaux en travers (positions v, croissantes) : les deux façades et, selon la densité,
/// les lignes de dos à dos (longue), la tête des deux rangées de chaque dos à dos (moyenne) ou la
/// tête de chaque rangée (courte).
pub fn lignes_v(g: &Gabarit, t: &Travers) -> Vec<f64> {
    let (m, d) = (g.module(), g.d);
    // Axe d'un poteau en tête de place, depuis le bord de l'allée.
    let r = g.retrait + g.pv / 2.0;
    // Dos à dos : entre deux modules, puis entre le dernier module et le demi-module ; fond de la
    // rangée du dessous et fond de celle du dessus (le joint des demi-niveaux les sépare).
    let dos: Vec<(f64, f64)> = (1..t.modules)
        .chain((t.demi && t.modules > 0).then_some(t.modules))
        .map(|k| (g.vb(k - 1) + m, g.vb(k)))
        .collect();
    let mut out = vec![g.facade + g.pv / 2.0];
    if g.laterale() {
        // Une file derrière la rangée haute, entre le module et la rampe.
        if g.densite == Densite::Courte {
            out.extend([g.facade + d - r, g.facade + m - d + r]);
        }
        out.push(g.facade + m + g.pv / 2.0);
    }
    match g.densite {
        _ if g.laterale() => {}
        Densite::Longue => out.extend(dos.iter().map(|&(a, b)| (a + b) / 2.0)),
        Densite::Moyenne => {
            for &(a, b) in &dos {
                out.extend([a - (d - r), b + (d - r)]);
            }
        }
        Densite::Courte => {
            for k in 0..t.modules {
                let vb = g.vb(k);
                out.extend([vb + d - r, vb + m - d + r]);
            }
            if t.demi {
                out.push(g.vb(t.modules) + d - r);
            }
        }
    }
    out.push(t.largeur - g.facade - g.pv / 2.0);
    out
}

/// Places de rive d'une façade d'extrémité : places entières entre deux files de poteaux.
fn rive_par_bout(g: &Gabarit, t: &Travers) -> usize {
    lignes_v(g, t)
        .windows(2)
        .map(|p| ((p[1] - p[0] + 1e-9) / g.w).floor() as usize)
        .sum()
}

/// Début des `k` places de rive entre les files `a` et `b` : calées contre la file intérieure quand
/// l'intervalle touche une façade (le reste part contre la façade), centrées sinon.
fn debut_rive(a: f64, b: f64, k: usize, w: f64, facade_a: bool, facade_b: bool) -> f64 {
    let reste = b - a - k as f64 * w;
    match (facade_a, facade_b) {
        (true, false) => a + reste,
        (false, true) => a,
        _ => a + reste / 2.0,
    }
}

/// Dimensions réalisables les plus proches de `larg` × `l` (l le long des allées) : en travers,
/// façades + modules entiers (+ demi-module) ; en long, extrémités + places entières. Au moins
/// une rangée de places et son allée.
pub fn dimensions_proches(g: &Gabarit, larg: f64, l: f64) -> (f64, f64) {
    let m = g.module();
    let demi_l = g.d + g.allee + g.pv;
    let n_max = ((larg - 2.0 * g.facade).max(0.0) / m).ceil() as u32 + 1;
    let mut best = 2.0 * g.facade + demi_l;
    for n in 0..=n_max {
        for demi in [false, true] {
            if n == 0 && !demi {
                continue;
            }
            let x = 2.0 * g.facade + n as f64 * m + if demi { demi_l } else { 0.0 };
            if (x - larg).abs() < (best - larg).abs() - 1e-9 {
                best = x;
            }
        }
    }
    if g.en_u() {
        best = 2.0 * g.facade + 2.0 * m + g.joint();
    }
    if g.laterale() {
        best = g.bande_laterale().1 + g.pv + g.facade;
    }
    let (debut, debut2) = (g.facade + g.bout(), g.facade + g.bout2());
    let k = ((l - debut - debut2) / g.w).round().max(1.0);
    (best, debut + debut2 + k * g.w)
}

/// Nombre de places d'un plateau `larg` × `l` (l le long des allées), sans rien construire ; avec
/// des rampes, celles d'un niveau courant (plateau construit).
pub fn compte(g: &Gabarit, larg: f64, l: f64) -> Option<(usize, Travers, Long)> {
    if g.rampe.is_some() {
        return construire(g, larg, l).map(|p| (p.places.len(), p.travers, p.long));
    }
    let t = travers(g, larg)?;
    let lo = long(g, l)?;
    let rangees = 2 * t.modules as usize + t.demi as usize;
    let mut n = rangees * lo.par_rangee as usize;
    if g.rives {
        n += 2 * rive_par_bout(g, &t);
    }
    Some((n, t, lo))
}

pub type Evaluation = Option<(bool, usize, Travers, Long, Option<Implantation>)>;

/// Pour la recherche : rampes placées (ou inutiles), places d'un niveau courant, dimensions et implantation. Un plateau où les
/// rampes demandées ne tiennent pas passe après tous ceux où elles tiennent. Avec des rampes, le
/// plateau ne dépend que des modules et des places par rangée (des deux implantations) : un même
/// découpage n'est construit qu'une fois.
pub type Cle = (u32, bool, [u32; 7], [bool; 2]);

pub fn evalue(g: &Gabarit, larg: f64, l: f64, memo: &mut std::collections::HashMap<Cle, Evaluation>) -> Evaluation {
    if g.rampe.is_none() {
        return compte(g, larg, l).map(|(n, t, lo)| (true, n, t, lo, None));
    }
    let t = travers(&Gabarit { implantation: Implantation::Rangee, ..*g }, larg)?;
    let gi = |i: Implantation| Gabarit { implantation: i, ..*g };
    let n = |i: Implantation| long(&gi(i), l).map_or(0, |lo| lo.par_rangee);
    let tient = [Implantation::DemiNiveaux, Implantation::Laterale].map(|i| travers(&gi(i), larg).is_some());
    let cle = (
        t.modules,
        t.demi,
        [
            n(Implantation::Rangee),
            n(Implantation::Pignon),
            n(Implantation::DemiNiveaux),
            n(Implantation::Helice),
            n(Implantation::HeliceDouble),
            n(Implantation::HeliceAnneau),
            n(Implantation::Laterale),
        ],
        tient,
    );
    *memo
        .entry(cle)
        .or_insert_with(|| {
            construire(g, larg, l).map(|p| (!p.rampes.is_empty(), p.places.len(), p.travers, p.long, p.implantation))
        })
}

/// Place en repère local : [fond a, fond b, avant b, avant a] et sa clé BIM.
#[derive(Clone, Debug)]
pub struct PlaceLoc {
    pub q: [V2; 4],
    pub cle: String,
    pub rive: bool,
}

/// Rampe, en repère local : rectangle englobant, contour, extrémités basse et haute, axe dans le
/// sens de parcours (de la montée pour une demi-rampe à double sens), longueur de l'axe sur
/// laquelle se mesure la pente.
#[derive(Clone, Debug)]
pub struct RampeLoc {
    pub q: [V2; 4],
    pub contour: Vec<V2>,
    pub bas: V2,
    pub haut: V2,
    pub axe: Vec<V2>,
    pub longueur: f64,
    pub montee: bool,
    /// Demi-rampe en U à double sens (demi-niveaux) : montée par la voie intérieure, descente par
    /// la voie extérieure, sur un demi-étage.
    pub double_sens: bool,
    pub forme: Forme,
    /// Vide intérieur du contour (noyau d'une tour hélicoïdale).
    pub trou: Vec<V2>,
    pub cle: String,
}

impl RampeLoc {
    /// La rampe prend la place des places et des poteaux (pas un plateau incliné).
    pub fn occupe(&self) -> bool {
        self.forme != Forme::Plateau
    }
}

/// Épure de giration d'une entrée ou d'une sortie de rampe, en repère local (voir `giration`).
#[derive(Clone, Debug)]
pub struct Giration {
    pub cle: String,
    pub libelle: String,
    /// Clé de la rampe desservie.
    pub rampe: String,
    pub montee: bool,
    pub entree: bool,
    pub axe: Vec<V2>,
    pub contour: Vec<V2>,
    /// Obstacles dans l'épure : poteaux, autre rampe, façade.
    pub conflits: Vec<String>,
}

impl Giration {
    /// À l'extrémité basse de la rampe (entrée de la montée, sortie de la descente) : utile à tous
    /// les niveaux sauf le dernier ; à l'extrémité haute : à tous sauf le rez.
    pub fn bas(&self) -> bool {
        self.entree == self.montee
    }
}

fn libelle(entree: bool, montee: bool) -> String {
    match (entree, montee) {
        (true, true) => "Entrée de la montée",
        (false, true) => "Sortie de la montée",
        (true, false) => "Entrée de la descente",
        (false, false) => "Sortie de la descente",
    }
    .into()
}

#[derive(Clone, Debug)]
pub struct PoteauLoc {
    pub c: V2,
    pub cle: String,
}

/// Plateau construit, en repère local.
#[derive(Clone, Debug)]
pub struct Plan {
    pub travers: Travers,
    pub long: Long,
    /// Places d'un niveau courant.
    pub places: Vec<PlaceLoc>,
    /// Places de plus au rez (épures des extrémités hautes inutiles) et au dernier niveau (épures
    /// des extrémités basses inutiles). Les emprises des rampes restent prises à tous les niveaux :
    /// au dernier, la montée qui arrive laisse une trémie.
    pub places_rdc: Vec<PlaceLoc>,
    pub places_dernier: Vec<PlaceLoc>,
    pub allees: Vec<([V2; 4], String)>,
    pub rampes: Vec<RampeLoc>,
    /// Implantation retenue, s'il y a des rampes.
    pub implantation: Option<Implantation>,
    pub girations: Vec<Giration>,
    /// Implantations impossibles et pourquoi (quand aucune rampe n'a pu être placée).
    pub refus: Vec<String>,
    pub poteaux: Vec<PoteauLoc>,
    /// Escaliers et ascenseur (voir `noyaux::placer`, appelé après la construction).
    pub noyaux: Vec<super::noyaux::Noyau>,
    /// Recoupements d'un parc enterré : murs en travers des allées (positions u) ou le long (positions v).
    pub recoupements: (bool, Vec<f64>),
    /// Rampes d'un parc enterré qui montent jusqu'au sol : demi-tour à garder libre en surface devant leur
    /// tête, en contour ; ni cage ni gaine dessous.
    pub degagements: Vec<Vec<V2>>,
    /// Files transversales (positions u), numérotées 1, 2, 3…
    pub axes_u: Vec<f64>,
    /// Files longitudinales (positions v), lettrées A, B, C…
    pub axes_v: Vec<f64>,
    /// Retrait de la dalle à chaque bout (tours hors de la dalle) : la dalle va de `retrait` à
    /// `longueur() - retrait` ; l'emprise, tours comprises, de 0 à `longueur()`.
    pub retrait: f64,
}

impl Plan {
    /// Deux demi-plateaux de part et d'autre du milieu, celui des v les plus grands un demi-étage plus haut.
    pub fn demi_niveaux(&self) -> bool {
        self.implantation == Some(Implantation::DemiNiveaux)
    }
    /// Sur un versant, le côté des v les plus grands va à l'amont : demi-plateau haut, ou rampe latérale, qui laisse
    /// la vue et la façade ouverte aux places.
    pub fn versant(&self) -> bool {
        Self::a_l_amont(self.implantation)
    }
    pub fn a_l_amont(i: Option<Implantation>) -> bool {
        matches!(i, Some(Implantation::DemiNiveaux | Implantation::Laterale))
    }

    pub fn largeur(&self) -> f64 {
        self.travers.largeur
    }
    pub fn longueur(&self) -> f64 {
        self.long.longueur
    }
}

/// Nom d'une file longitudinale : A … Z, puis AA, AB…
pub fn lettre(i: usize) -> String {
    let a = (b'A' + (i % 26) as u8) as char;
    if i < 26 {
        a.to_string()
    } else {
        format!("{}{}", (b'A' + (i / 26 - 1) as u8) as char, a)
    }
}

fn rect(u0: f64, v0: f64, u1: f64, v1: f64) -> [V2; 4] {
    [v2(u0, v0), v2(u1, v0), v2(u1, v1), v2(u0, v1)]
}

/// Deux rectangles alignés sur les axes se chevauchent (au-delà d'un contact).
fn chevauche(a: &[V2; 4], b: &[V2; 4]) -> bool {
    let bornes = |q: &[V2; 4]| {
        q.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |(x0, y0, x1, y1), p| {
            (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y))
        })
    };
    let ((ax0, ay0, ax1, ay1), (bx0, by0, bx1, by1)) = (bornes(a), bornes(b));
    ax1.min(bx1) - ax0.max(bx0) > 1e-6 && ay1.min(by1) - ay0.max(by0) > 1e-6
}

/// Le plateau vu depuis le bout d'une rampe : allée transversale de ce bout, fin des rangées,
/// allées et rangées en travers (v croissants). La descente se construit comme la montée, sur le
/// plateau tourné d'un demi-tour.
struct Cadre {
    facade: f64,
    largeur: f64,
    /// Allée transversale : u de `x0` à `x1` (début des rangées) ; bande de pignon avant `x0`.
    x0: f64,
    x1: f64,
    fin: f64,
    allees: Vec<(f64, f64)>,
    /// Rangées : v bas, v haut, allée juste au-dessus.
    rangees: Vec<(f64, f64, bool)>,
}

fn cadres(g: &Gabarit, t: &Travers, lo: &Long) -> [Cadre; 2] {
    let (m, d, a, f) = (g.module(), g.d, g.allee, g.facade);
    let fin = lo.debut + lo.par_rangee as f64 * g.w;
    let (mut allees, mut rangees) = (Vec::new(), Vec::new());
    for k in 0..t.modules {
        let vb = f + k as f64 * m;
        rangees.push((vb, vb + d, true));
        allees.push((vb + d, vb + d + a));
        rangees.push((vb + m - d, vb + m, false));
    }
    if t.demi {
        let vb = f + t.modules as f64 * m;
        rangees.push((vb, vb + d, true));
        allees.push((vb + d, vb + d + a));
    }
    let (l, w) = (lo.longueur, t.largeur);
    let mut allees2: Vec<(f64, f64)> = allees.iter().map(|&(v0, v1)| (w - v1, w - v0)).collect();
    allees2.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut rangees2: Vec<(f64, f64, bool)> = rangees.iter().map(|&(v0, v1, h)| (w - v1, w - v0, !h)).collect();
    rangees2.sort_by(|p, q| p.0.total_cmp(&q.0));
    [
        Cadre { facade: f, largeur: w, x0: lo.debut - g.allee_x1(), x1: lo.debut, fin, allees, rangees },
        Cadre { facade: f, largeur: w, x0: l - fin - a, x1: l - fin, fin: l - lo.debut, allees: allees2, rangees: rangees2 },
    ]
}

/// Rampe et girations dans le repère d'un cadre : emprise, bouche (où l'on entre), bout (où l'on
/// sort), trajectoires d'entrée et de sortie, zone gardée libre de poteaux.
struct Esquisse {
    q: [V2; 4],
    /// Contour et vide intérieur ; axe dessiné dans le sens de parcours (vides : rectangle et
    /// segment bouche → bout).
    contour: Vec<V2>,
    trou: Vec<V2>,
    axe: Vec<V2>,
    bouche: V2,
    bout: V2,
    /// Longueur de l'axe par niveau et forme ; une rampe droite garde la longueur des réglages.
    longueur: Option<f64>,
    forme: Forme,
    entree: Vec<Troncon>,
    sortie: Vec<Troncon>,
    zone: [V2; 4],
}

/// Amorce dessinée dans l'allée, avant l'entrée et après la sortie.
const AMORCE: f64 = 3.0;

/// Rampe le long des allées, dans la plus basse rangée qui a une allée juste au-dessus ; voie contre
/// l'allée. On l'aborde par l'allée transversale en venant d'une allée plus haute (deux quarts de
/// tour), on en sort en S dans l'allée voisine.
///
/// Placée à la main (`ancre`, centre voulu dans le repère du cadre) : dans la rangée la plus proche
/// qui peut la recevoir, au plus près du point ; on l'aborde alors en S depuis l'allée voisine,
/// comme on en sort. Sans rangée possible, la rampe reprend sa place d'office.
fn en_rangee(c: &Cadre, g: &Gabarit, lr: f64, ancre: Option<V2>) -> Result<Esquisse, String> {
    if let Some(p) = ancre {
        let mut rangees: Vec<(f64, f64)> = c.rangees.iter().filter(|x| x.2).map(|x| (x.0, x.1)).collect();
        rangees.sort_by(|a, b| ((a.0 + a.1) / 2.0 - p.y).abs().total_cmp(&((b.0 + b.1) / 2.0 - p.y).abs()));
        if let Some(e) = rangees.into_iter().find_map(|r| en_rangee_dans(c, g, lr, r, Some(p.x)).ok()) {
            return Ok(e);
        }
    }
    let Some(&(r0, r1, _)) = c.rangees.iter().find(|x| x.2) else {
        return Err("Rampes le long des allées : pas de rangée contre une allée".into());
    };
    en_rangee_dans(c, g, lr, (r0, r1), None)
}

/// Rampe dans la rangée `(r0, r1)` ; `centre` : position voulue de son milieu le long de la rangée.
fn en_rangee_dans(c: &Cadre, g: &Gabarit, lr: f64, (r0, r1): (f64, f64), centre: Option<f64>) -> Result<Esquisse, String> {
    let (r, mg, hs, wr) = (giration::rayon(), giration::marge(), giration::demi_droite(), g.rampe_largeur);
    let pre = "Rampes le long des allées";
    if c.x1 - c.x0 < mg + hs - 1e-9 {
        return Err(format!("{pre} : allée transversale de {} m, il en faut {} pour tourner", super::fr2(c.x1 - c.x0), super::fr2(mg + hs)));
    }
    if r1 - r0 < wr - 1e-9 {
        return Err(format!("{pre} : rangée de {} m, voie de rampe de {} m", super::fr2(r1 - r0), super::fr2(wr)));
    }
    let vl = r1 - wr / 2.0;
    // Trajectoire dans l'allée transversale, à 2,00 m de son bord côté pignon.
    let up = c.x0 + mg;
    let uc = up + r;
    let um = c.x1.max(uc);
    let Some(va) = c
        .allees
        .iter()
        .filter(|a| a.0 >= r1 - 1e-9)
        .map(|a| a.1 - mg)
        .find(|va| va - vl >= 2.0 * r - 1e-9)
    else {
        return Err(format!(
            "{pre} : il faut une autre allée à {} m au moins de la voie de rampe pour l'aborder (deux girations de {} m)",
            super::fr2(2.0 * r),
            super::fr2(r)
        ));
    };
    let entree = Trace::depuis(v2(uc + AMORCE, va), PI)
        .droit(AMORCE)
        .tourne(FRAC_PI_2)
        .droit(va - vl - 2.0 * r)
        .tourne(FRAC_PI_2)
        .droit(um - uc)
        .troncons;
    // Sortie en S jusqu'à 1,50 m du bord de l'allée.
    let vt = r1 + hs;
    let phi = (1.0 - (vt - vl) / (2.0 * r)).acos();
    let s = 2.0 * r * phi.sin();
    // À la main : au plus près du point voulu, entre l'entrée d'office et la fin de la rangée ;
    // au-delà d'un S après le début de la rangée, on entre en S depuis l'allée voisine.
    let (um, entree, zone0) = match centre {
        Some(x) if c.fin - s - lr > um => {
            let u = (x - lr / 2.0).clamp(um, c.fin - s - lr);
            if u - s >= c.x1 - 1e-9 && u > um + 1e-9 {
                (u, Trace::depuis(v2(u - s - AMORCE, vt), 0.0).droit(AMORCE).tourne(-phi).tourne(phi).troncons, u - s)
            } else {
                (um, entree, c.x1)
            }
        }
        _ => (um, entree, c.x1),
    };
    let haut = um + lr;
    if haut + s > c.fin + 1e-9 {
        return Err(format!(
            "{pre} : {} m de rangée nécessaires (giration d'entrée, rampe de {} m, giration de sortie), {} m disponibles",
            super::fr2(haut + s - c.x1),
            super::fr2(lr),
            super::fr2(c.fin - c.x1)
        ));
    }
    let sortie = Trace::depuis(v2(haut, vl), 0.0).tourne(phi).tourne(-phi).droit(AMORCE).troncons;
    Ok(Esquisse {
        q: rect(um, r1 - wr, haut, r1),
        contour: Vec::new(),
        trou: Vec::new(),
        axe: Vec::new(),
        bouche: v2(um, vl),
        bout: v2(haut, vl),
        longueur: None,
        forme: Forme::Droite,
        entree,
        sortie,
        zone: rect(zone0, r1 - wr, haut + s, r1),
    })
}

/// Tour hélicoïdale à double sens au premier bout (Neufert, rampe courbe à deux voies), un tour par
/// niveau : voie intérieure pour monter (sens des aiguilles d'une montre vue de dessus), voie
/// extérieure pour descendre (sens inverse), chacun tenant sa droite. La tour est dans la bande de
/// pignon, contre la file de façade ; l'allée transversale, à l'est, a ses deux voies dans le
/// prolongement des deux voies de la tour (la porte) : voie ouest, descendante en v, sur l'axe de
/// la voie intérieure ; voie est, montante en v, sur l'axe de la voie extérieure. On monte en
/// venant de l'allée la plus haute (quart de tour vers la voie ouest), on sort de la montée vers
/// l'allée la plus basse ; on descend en venant de l'allée la plus basse (quart de tour vers la
/// voie est), on sort de la descente vers l'allée la plus haute. Les deux sens se croisent aux
/// carrefours de l'allée transversale et des allées.
fn en_helice_double(c: &Cadre, g: &Gabarit) -> Result<Vec<Esquisse>, String> {
    let pre = "Hélice à double sens";
    let (r, mg, hs) = (giration::rayon(), giration::marge(), giration::demi_droite());
    let (r_int, r_sep) = ((neufert::HELICE_VOIE_INT.v + g.large(neufert::HELICE_VOIE_EXT)) / 2.0, (g.large(neufert::HELICE_VOIE_EXT) + g.large(neufert::HELICE2_EXT_INT)) / 2.0);
    let r_ext = (g.large(neufert::HELICE2_EXT_INT) + g.large(neufert::HELICE2_EXT_EXT)) / 2.0;
    let (h_int, h_ext) = ((g.large(neufert::HELICE_VOIE_EXT) - neufert::HELICE_VOIE_INT.v) / 2.0, (g.large(neufert::HELICE2_EXT_EXT) - g.large(neufert::HELICE2_EXT_INT)) / 2.0);
    let r_tour = g.large(neufert::HELICE2_BORDURE);
    let a1 = c.x1 - c.x0;
    let (xw, xe) = (c.x0 + a1 / 4.0, c.x1 - a1 / 4.0);
    let uc = xw - r_int;
    if uc - r_tour < c.facade - 1e-9 {
        return Err(format!("{pre} : bande de pignon trop courte pour la tour"));
    }
    let (Some(&ha), Some(&ba)) = (c.allees.last(), c.allees.first()) else {
        return Err(format!("{pre} : pas d'allée"));
    };
    if ha == ba {
        return Err(format!("{pre} : il faut deux allées, l'une pour arriver, l'autre pour repartir"));
    }
    // Voies des allées : on tient sa droite (vers l'ouest au nord de l'allée, vers l'est au sud).
    let (va, va2, vb, vb2) = (ha.1 - mg, ha.0 + mg, ba.0 + mg, ba.1 - mg);
    let lo = (vb + r).max(vb2 + r).max(c.facade + r_tour);
    let hi = (va - r).min(va2 - r).min(c.largeur - c.facade - r_tour);
    if lo > hi + 1e-9 {
        return Err(format!(
            "{pre} : {} m nécessaires entre les voies des allées (deux girations de {} m), {} m disponibles",
            super::fr2(2.0 * r),
            super::fr2(r),
            super::fr2((va2 - vb2).max(0.0))
        ));
    }
    let vc = (lo + hi) / 2.0;
    let centre = v2(uc, vc);
    let tour = rect(uc - r_tour, vc - r_tour, uc + r_tour, vc + r_tour);
    let montee = Esquisse {
        q: rect(uc - r_sep, vc - r_sep, uc + r_sep, vc + r_sep),
        contour: cercle(centre, r_sep),
        trou: cercle(centre, neufert::HELICE2_PARAPET.v),
        axe: giration::axe(&Trace::depuis(v2(uc + r_int, vc), 1.5 * PI).gabarit(r_int, h_int, hs).tourne(-11.0 * PI / 6.0).troncons),
        bouche: v2(uc + r_int, vc),
        bout: v2(uc + r_int, vc),
        longueur: Some(2.0 * PI * r_int),
        forme: Forme::Helice,
        entree: Trace::depuis(v2(xw + r + AMORCE, va), PI)
            .droit(AMORCE)
            .tourne(FRAC_PI_2)
            .droit(va - r - vc)
            .gabarit(r_int, h_int, hs)
            .tourne(-FRAC_PI_2)
            .troncons,
        sortie: Trace::depuis(v2(uc, vc + r_int), 0.0)
            .gabarit(r_int, h_int, hs)
            .tourne(-FRAC_PI_2)
            .gabarit(r, mg, hs)
            .droit(vc - (vb + r))
            .tourne(FRAC_PI_2)
            .droit(AMORCE)
            .troncons,
        zone: tour,
    };
    let descente = Esquisse {
        q: tour,
        contour: cercle(centre, r_tour),
        trou: cercle(centre, r_sep),
        axe: giration::axe(&Trace::depuis(v2(uc + r_ext, vc), 0.5 * PI).gabarit(r_ext, h_ext, hs).tourne(11.0 * PI / 6.0).troncons),
        bouche: v2(uc + r_ext, vc),
        bout: v2(uc + r_ext, vc),
        longueur: Some(2.0 * PI * r_ext),
        forme: Forme::Helice,
        entree: Trace::depuis(v2(xe + r + AMORCE, vb2), PI)
            .droit(AMORCE)
            .tourne(-FRAC_PI_2)
            .droit(vc - (vb2 + r))
            .gabarit(r_ext, h_ext, hs)
            .tourne(FRAC_PI_2)
            .troncons,
        sortie: Trace::depuis(v2(uc, vc - r_ext), 0.0)
            .gabarit(r_ext, h_ext, hs)
            .tourne(FRAC_PI_2)
            .gabarit(r, mg, hs)
            .droit(va2 - r - vc)
            .tourne(-FRAC_PI_2)
            .droit(AMORCE)
            .troncons,
        // Les quarts de tour de la descente passent en tête des rangées : pas de poteau au droit
        // de la tour.
        zone: rect(uc - r_tour, vc - r_tour, c.x1 + g.pu, vc + r_tour),
    };
    Ok(vec![montee, descente])
}

/// Décalage latéral en S de `dv` (en v) d'une trajectoire de cap `cap` (0 ou π) : deux arcs de
/// rayon `r`, en sens contraires.
fn en_s(t: Trace, cap: f64, dv: f64, r: f64) -> Trace {
    if dv.abs() < 1e-3 {
        return t;
    }
    let phi = (1.0 - dv.abs() / (2.0 * r)).acos();
    let s = if dv * cap.cos() > 0.0 { 1.0 } else { -1.0 };
    t.tourne(s * phi).tourne(-s * phi)
}

/// Longueur en u d'un décalage en S de `dv`.
fn long_s(dv: f64, r: f64) -> f64 {
    if dv.abs() < 1e-3 {
        0.0
    } else {
        2.0 * r * (1.0 - dv.abs() / (2.0 * r)).acos().sin()
    }
}

/// Tour hélicoïdale à double sens au milieu de la façade haute, en grande partie hors de la dalle.
/// L'allée la plus haute s'élargit à 8,10 m devant la tour (de son bord bas) pour que ses deux voies,
/// au quart de sa largeur, soient tangentes au sud de la tour aux axes des deux voies de la tour :
/// voie nord, vers l'ouest, sur la voie intérieure qui monte (sens des aiguilles d'une montre vu de
/// dessus) ; voie sud, vers l'est, sur la voie extérieure qui descend. On y entre et on en sort dans
/// le sens de l'allée, sans quart de tour (un S de raccord de part et d'autre) : on monte en venant
/// de l'est et l'on repart vers l'ouest, on descend en venant de l'ouest et l'on repart vers l'est ;
/// les allées transversales bouclent d'une moitié du plateau à l'autre. Il faut une rangée de façade
/// derrière l'allée (sinon, avec un demi-module, la tour va sur l'autre façade, plateau tourné d'un
/// demi-tour). Rend aussi l'allée élargie.
fn en_helice_facade(c: &Cadre, g: &Gabarit) -> Result<(Vec<Esquisse>, [V2; 4]), String> {
    let pre = "Hélice à double sens en façade";
    let (r, mg, hs) = (giration::rayon(), giration::marge(), giration::demi_droite());
    let (r_int, r_sep) = ((neufert::HELICE_VOIE_INT.v + g.large(neufert::HELICE_VOIE_EXT)) / 2.0, (g.large(neufert::HELICE_VOIE_EXT) + g.large(neufert::HELICE2_EXT_INT)) / 2.0);
    let r_ext = (g.large(neufert::HELICE2_EXT_INT) + g.large(neufert::HELICE2_EXT_EXT)) / 2.0;
    let (h_int, h_ext) = ((g.large(neufert::HELICE_VOIE_EXT) - neufert::HELICE_VOIE_INT.v) / 2.0, (g.large(neufert::HELICE2_EXT_EXT) - g.large(neufert::HELICE2_EXT_INT)) / 2.0);
    let r_tour = g.large(neufert::HELICE2_BORDURE);
    let a1 = 2.0 * (r_ext - r_int);
    if c.allees.len() < 2 {
        return Err(format!("{pre} : il faut deux allées pour boucler la circulation d'une moitié du plateau à l'autre"));
    }
    let ha = *c.allees.last().unwrap();
    if !c.rangees.iter().any(|x| (x.0 - ha.1).abs() < 1e-6) {
        return Err(format!("{pre} : pas de rangée de façade derrière l'allée la plus haute pour l'élargir"));
    }
    // Voies de l'allée élargie (au quart) et voies ordinaires (on tient sa droite).
    let (vo, vi) = (ha.0 + a1 / 4.0, ha.0 + 3.0 * a1 / 4.0);
    let vc = vi + r_int;
    let (va, va2) = (ha.1 - mg, ha.0 + mg);
    let (sm, sd) = (long_s(vi - va, r), long_s(vo - va2, r));
    let s = sm.max(sd);
    let uc = (c.x1 + c.fin) / 2.0;
    if c.fin - c.x1 < 2.0 * (r_tour + s) - 1e-9 {
        return Err(format!(
            "{pre} : {} m de rangées nécessaires (tour de {} m et raccords de {} m de part et d'autre), {} m disponibles",
            super::fr2(2.0 * (r_tour + s)),
            super::fr2(2.0 * r_tour),
            super::fr2(s),
            super::fr2(c.fin - c.x1)
        ));
    }
    let centre = v2(uc, vc);
    let tour = rect(uc - r_tour, vc - r_tour, uc + r_tour, vc + r_tour);
    let montee = Esquisse {
        q: rect(uc - r_sep, vc - r_sep, uc + r_sep, vc + r_sep),
        contour: cercle(centre, r_sep),
        trou: cercle(centre, neufert::HELICE2_PARAPET.v),
        axe: giration::axe(&Trace::depuis(v2(uc, vi), PI).gabarit(r_int, h_int, hs).tourne(-11.0 * PI / 6.0).troncons),
        bouche: v2(uc, vi),
        bout: v2(uc, vi),
        longueur: Some(2.0 * PI * r_int),
        forme: Forme::Helice,
        entree: en_s(Trace::depuis(v2(uc + r_tour + sm + AMORCE, va), PI).droit(AMORCE), PI, vi - va, r)
            .droit(r_tour)
            .gabarit(r_int, h_int, hs)
            .tourne(-FRAC_PI_2)
            .troncons,
        sortie: en_s(
            Trace::depuis(v2(uc + r_int, vc), 1.5 * PI).gabarit(r_int, h_int, hs).tourne(-FRAC_PI_2).gabarit(r, mg, hs).droit(r_tour),
            PI,
            va - vi,
            r,
        )
        .droit(AMORCE)
        .troncons,
        zone: tour,
    };
    let descente = Esquisse {
        q: tour,
        contour: cercle(centre, r_tour),
        trou: cercle(centre, r_sep),
        axe: giration::axe(&Trace::depuis(v2(uc, vo), 0.0).gabarit(r_ext, h_ext, hs).tourne(11.0 * PI / 6.0).troncons),
        bouche: v2(uc, vo),
        bout: v2(uc, vo),
        longueur: Some(2.0 * PI * r_ext),
        forme: Forme::Helice,
        entree: en_s(Trace::depuis(v2(uc - r_tour - sd - AMORCE, va2), 0.0).droit(AMORCE), 0.0, vo - va2, r)
            .droit(r_tour)
            .gabarit(r_ext, h_ext, hs)
            .tourne(FRAC_PI_2)
            .troncons,
        sortie: en_s(
            Trace::depuis(v2(uc - r_ext, vc), 1.5 * PI).gabarit(r_ext, h_ext, hs).tourne(FRAC_PI_2).gabarit(r, mg, hs).droit(r_tour),
            0.0,
            va2 - vo,
            r,
        )
        .droit(AMORCE)
        .troncons,
        zone: tour,
    };
    Ok((vec![montee, descente], rect(uc - r_tour - s, ha.0, uc + r_tour + s, ha.0 + a1)))
}

/// Bande d'une tour au milieu des rangées : de `u0` à `u1`, les rangées qui bordent les allées
/// coupées (v de leur bord bas et haut) n'ont plus de places.
struct Bande {
    u0: f64,
    u1: f64,
    coupees: Vec<(f64, f64)>,
}

/// La tour à double sens peut empiéter sur les deux allées qui l'encadrent de 0,50 m, la réduction
/// admise sur la somme allée + longueur de place (NF P 91-100, tab. 1, catégorie 2).
const EMPIETEMENT: f64 = 0.50;

/// Tour hélicoïdale à double sens dans les rangées, portes à l'ouest, sur l'allée des portes de
/// 8,10 m dont les deux voies (au quart) prolongent les deux voies de la tour : voie est, vers le
/// nord, sur la voie intérieure qui monte (sens des aiguilles d'une montre) ; voie ouest, vers le
/// sud, sur la voie extérieure qui descend. La tour coupe les allées qu'elle croise ; les deux qui
/// l'encadrent passent de part et d'autre. On monte en venant de l'allée basse (quart de tour à
/// droite), on sort vers l'allée haute ; on descend en venant de l'allée haute (quart de tour à
/// gauche), on sort vers l'allée basse. Au centre (`anneau` faux) : bande au milieu des rangées,
/// allée des portes et allée transversale à l'est de la tour, des rangées de part et d'autre. En
/// anneau : l'allée des portes est l'allée transversale du premier bout ; à l'est, une allée
/// transversale s'il reste des rangées au-delà, sinon celle du second bout. Rend aussi les allées
/// propres à la bande et la bande.
fn en_helice_centre(c: &Cadre, g: &Gabarit, anneau: bool) -> Result<(Vec<Esquisse>, Vec<([V2; 4], String)>, Bande), String> {
    let pre = if anneau { "Hélice à double sens en anneau" } else { "Hélice à double sens au centre" };
    let (r, mg, hs) = (giration::rayon(), giration::marge(), giration::demi_droite());
    let (r_int, r_sep) = ((neufert::HELICE_VOIE_INT.v + g.large(neufert::HELICE_VOIE_EXT)) / 2.0, (g.large(neufert::HELICE_VOIE_EXT) + g.large(neufert::HELICE2_EXT_INT)) / 2.0);
    let r_ext = (g.large(neufert::HELICE2_EXT_INT) + g.large(neufert::HELICE2_EXT_EXT)) / 2.0;
    let (h_int, h_ext) = ((g.large(neufert::HELICE_VOIE_EXT) - neufert::HELICE_VOIE_INT.v) / 2.0, (g.large(neufert::HELICE2_EXT_EXT) - g.large(neufert::HELICE2_EXT_INT)) / 2.0);
    let r_tour = g.large(neufert::HELICE2_BORDURE);
    let a1 = 2.0 * (r_ext - r_int);
    // Allées qui encadrent la tour : au moins une coupée entre elles ; la paire la plus serrée, puis
    // la plus centrée.
    let n = c.allees.len();
    let besoin = 2.0 * (r_tour - EMPIETEMENT);
    let paire = (0..n)
        .flat_map(|i| (i + 2..n).map(move |j| (i, j)))
        .filter(|&(i, j)| c.allees[j].0 - c.allees[i].1 >= besoin - 1e-9)
        .min_by(|&(i, j), &(k, l)| {
            let ecart = |a: usize, b: usize| c.allees[b].0 - c.allees[a].1;
            let centre = |a: usize, b: usize| ((c.allees[b].0 + c.allees[a].1) / 2.0 - c.largeur / 2.0).abs();
            ecart(i, j).total_cmp(&ecart(k, l)).then(centre(i, j).total_cmp(&centre(k, l)))
        });
    let Some((i, j)) = paire else {
        return Err(format!(
            "{pre} : il faut une allée de part et d'autre de la tour ({} m entre elles, {} m d'empiètement admis), soit trois modules",
            super::fr2(2.0 * r_tour),
            super::fr2(EMPIETEMENT)
        ));
    };
    let (ba, ha) = (c.allees[i], c.allees[j]);
    let vc = (ba.1 + ha.0) / 2.0;
    // Voies des allées : on tient sa droite (vers l'ouest au nord de l'allée, vers l'est au sud).
    let (va, va2, vb, vb2) = (ha.1 - mg, ha.0 + mg, ba.0 + mg, ba.1 - mg);
    // Bande : allée des portes à l'ouest de la tour, allée transversale à l'est.
    let (w, al) = (g.w, g.allee);
    let grille = |u: f64| c.x1 + ((u - c.x1) / w - 1e-9).ceil() * w;
    let (uc, u0, u1, est) = if anneau {
        let uc = c.x1 + r_int - a1 / 4.0;
        if uc + r_tour > c.fin + 1e-9 {
            return Err(format!(
                "{pre} : {} m de rangées nécessaires pour la tour, {} m disponibles",
                super::fr2(uc + r_tour - c.x1),
                super::fr2(c.fin - c.x1)
            ));
        }
        // Au-delà de la tour, une allée et une place au moins, sinon l'allée du second bout.
        let x3 = grille(uc + r_tour + al);
        if c.fin - x3 >= w - 1e-9 {
            (uc, c.x1, x3, Some(uc + r_tour))
        } else {
            (uc, c.x1, c.fin, None)
        }
    } else {
        // Bande au milieu des rangées, son bord est sur la grille des places ; une place au moins
        // de part et d'autre.
        let largeur = r_ext + a1 / 4.0 + r_tour + al;
        let milieu = (c.x1 + c.fin) / 2.0;
        let x3 = grille(milieu + largeur / 2.0 - w / 2.0);
        let uc = x3 - al - r_tour;
        let x0 = uc - r_ext - a1 / 4.0;
        if x0 < c.x1 + w - 1e-9 || x3 > c.fin - w + 1e-9 {
            return Err(format!(
                "{pre} : {} m de rangées nécessaires (bande de la tour et une place de part et d'autre), {} m disponibles",
                super::fr2(x3 - x0 + 2.0 * w),
                super::fr2(c.fin - c.x1)
            ));
        }
        (uc, x0, x3, Some(uc + r_tour))
    };
    let (xi, xo) = (uc - r_int, uc - r_ext);
    let centre = v2(uc, vc);
    let tour = rect(uc - r_tour, vc - r_tour, uc + r_tour, vc + r_tour);
    let montee = Esquisse {
        q: rect(uc - r_sep, vc - r_sep, uc + r_sep, vc + r_sep),
        contour: cercle(centre, r_sep),
        trou: cercle(centre, neufert::HELICE2_PARAPET.v),
        axe: giration::axe(&Trace::depuis(v2(xi, vc), FRAC_PI_2).gabarit(r_int, h_int, hs).tourne(-11.0 * PI / 6.0).troncons),
        bouche: v2(xi, vc),
        bout: v2(xi, vc),
        longueur: Some(2.0 * PI * r_int),
        forme: Forme::Helice,
        entree: Trace::depuis(v2(xi + r + AMORCE, vb2), PI)
            .droit(AMORCE)
            .tourne(-FRAC_PI_2)
            .droit(vc - (vb2 + r))
            .gabarit(r_int, h_int, hs)
            .tourne(-FRAC_PI_2)
            .troncons,
        sortie: Trace::depuis(v2(uc, vc - r_int), PI)
            .gabarit(r_int, h_int, hs)
            .tourne(-FRAC_PI_2)
            .gabarit(r, mg, hs)
            .droit(va2 - r - vc)
            .tourne(-FRAC_PI_2)
            .droit(AMORCE)
            .troncons,
        zone: tour,
    };
    let descente = Esquisse {
        q: tour,
        contour: cercle(centre, r_tour),
        trou: cercle(centre, r_sep),
        axe: giration::axe(&Trace::depuis(v2(xo, vc), 1.5 * PI).gabarit(r_ext, h_ext, hs).tourne(11.0 * PI / 6.0).troncons),
        bouche: v2(xo, vc),
        bout: v2(xo, vc),
        longueur: Some(2.0 * PI * r_ext),
        forme: Forme::Helice,
        entree: Trace::depuis(v2(xo + r + AMORCE, va), PI)
            .droit(AMORCE)
            .tourne(FRAC_PI_2)
            .droit(va - r - vc)
            .gabarit(r_ext, h_ext, hs)
            .tourne(FRAC_PI_2)
            .troncons,
        sortie: Trace::depuis(v2(uc, vc + r_ext), PI)
            .gabarit(r_ext, h_ext, hs)
            .tourne(FRAC_PI_2)
            .gabarit(r, mg, hs)
            .droit(vc - (vb + r))
            .tourne(FRAC_PI_2)
            .droit(AMORCE)
            .troncons,
        zone: tour,
    };
    let mut couloirs = Vec::new();
    let mut k = 3;
    if !anneau {
        couloirs.push((rect(u0, ba.1, uc - r_int + a1 / 4.0, ha.0), format!("AL/X{k}")));
        k += 1;
    }
    if let Some(x2) = est {
        couloirs.push((rect(x2, ba.1, u1, ha.0), format!("AL/X{k}")));
    }
    let coupees = c.allees[i + 1..j].to_vec();
    Ok((vec![montee, descente], couloirs, Bande { u0, u1, coupees }))
}

/// Rampe en pignon, contre l'allée transversale : on y entre depuis la plus haute allée (quart de
/// tour), on en sort dans la plus basse (quart de tour). Entre les deux trajectoires, la rampe et
/// deux rayons de giration.
fn en_pignon(c: &Cadre, g: &Gabarit, lr: f64) -> Result<Esquisse, String> {
    let (r, mg, wr) = (giration::rayon(), giration::marge(), g.rampe_largeur);
    let pre = "Rampes en pignon";
    let ul = c.x0 - wr / 2.0;
    if ul - mg < c.facade - 1e-9 {
        return Err(format!("{pre} : bande de pignon de {} m, il en faut {}", super::fr2(c.x0 - c.facade), super::fr2(wr / 2.0 + mg)));
    }
    let (Some(ha), Some(ba)) = (c.allees.last(), c.allees.first()) else {
        return Err(format!("{pre} : pas d'allée"));
    };
    let (va, vb) = (ha.1 - mg, ba.0 + mg);
    if va - vb < lr + 2.0 * r - 1e-9 {
        return Err(format!(
            "{pre} : {} m nécessaires d'une allée à l'autre (rampe de {} m et deux girations de {} m), {} m disponibles",
            super::fr2(lr + 2.0 * r),
            super::fr2(lr),
            super::fr2(r),
            super::fr2((va - vb).max(0.0))
        ));
    }
    let vm = va - r;
    let ua = c.x1.max(ul + r) + AMORCE;
    let entree = Trace::depuis(v2(ua, va), PI).droit(ua - (ul + r)).tourne(FRAC_PI_2).troncons;
    let sortie = Trace::depuis(v2(ul, vm - lr), 3.0 * FRAC_PI_2)
        .droit(vm - lr - (vb + r))
        .tourne(FRAC_PI_2)
        .droit(ua - (ul + r))
        .troncons;
    Ok(Esquisse {
        q: rect(c.x0 - wr, vm - lr, c.x0, vm),
        contour: Vec::new(),
        trou: Vec::new(),
        axe: Vec::new(),
        bouche: v2(ul, vm),
        bout: v2(ul, vm - lr),
        longueur: None,
        forme: Forme::Droite,
        entree,
        sortie,
        zone: rect(c.x0 - wr, vb - mg, c.x0, va + mg),
    })
}

fn cercle(c: V2, r: f64) -> Vec<V2> {
    (0..96).map(|i| c + v2((i as f64 * PI / 48.0).cos(), (i as f64 * PI / 48.0).sin()) * r).collect()
}

/// Tour hélicoïdale à sens unique au premier bout, un tour par niveau, tournant dans le sens des
/// aiguilles d'une montre vue de dessus (Neufert, rampe courbe une voie : mur intérieur R 4,00,
/// voie de 4,00 m entre R 5,00 et R 9,00, bordure à R 9,50). La tour est dans la bande de pignon,
/// contre la file de façade ; sa voie est tangente, à l'est, à la voie ouest de l'allée
/// transversale (descendante en v, circulation à droite) : la porte de chaque niveau. On y arrive
/// depuis l'allée la plus haute (quart de tour), on la quitte vers la plus basse (quart de tour) ;
/// entre ces deux trajectoires, deux rayons de giration et la longueur de la porte de part et
/// d'autre de la tangence (là où la voie de l'allée passe sur la tour).
fn en_helice(c: &Cadre, g: &Gabarit) -> Result<Esquisse, String> {
    let pre = "Hélice";
    let (r, mg, hs) = (giration::rayon(), giration::marge(), giration::demi_droite());
    let (r_int, r_ext, r_tour) = (neufert::HELICE_VOIE_INT.v, g.large(neufert::HELICE_VOIE_EXT), g.large(neufert::HELICE_BORDURE));
    let (ra, ha) = ((r_int + r_ext) / 2.0, (r_ext - r_int) / 2.0);
    let xl = c.x0 + g.allee / 4.0;
    let uc = xl + hs - r_ext;
    if uc - r_tour < c.facade - 1e-9 {
        return Err(format!("{pre} : bande de pignon trop courte pour la tour"));
    }
    let (Some(ha_), Some(ba_)) = (c.allees.last(), c.allees.first()) else {
        return Err(format!("{pre} : pas d'allée"));
    };
    // La voie de l'allée transversale entre dans la tour à la porte, comme pour la tour à double
    // sens : les quarts de tour des allées peuvent aller jusqu'à la porte.
    let (va, vb) = (ha_.1 - mg, ba_.0 + mg);
    let besoin = 2.0 * r;
    if va - vb < besoin - 1e-9 {
        return Err(format!(
            "{pre} : {} m nécessaires d'une allée à l'autre (deux girations de {} m), {} m disponibles",
            super::fr2(besoin),
            super::fr2(r),
            super::fr2((va - vb).max(0.0))
        ));
    }
    let vc = ((va + vb) / 2.0).clamp(c.facade + r_tour, (c.largeur - c.facade - r_tour).max(c.facade + r_tour));
    if vc + r > va + 1e-9 || vc - r < vb - 1e-9 {
        return Err(format!("{pre} : la tour ne tient pas entre les façades latérales"));
    }
    let centre = v2(uc, vc);
    let entree = Trace::depuis(v2(xl + r + AMORCE, va), PI)
        .droit(AMORCE)
        .tourne(FRAC_PI_2)
        .droit(va - r - vc)
        .saute(v2(uc + ra, vc))
        .gabarit(ra, ha, hs)
        .tourne(-FRAC_PI_2)
        .troncons;
    let sortie = Trace::depuis(v2(uc, vc + ra), 0.0)
        .gabarit(ra, ha, hs)
        .tourne(-FRAC_PI_2)
        .saute(v2(xl, vc))
        .gabarit(r, mg, hs)
        .droit(vc - (vb + r))
        .tourne(FRAC_PI_2)
        .droit(AMORCE)
        .troncons;
    let axe = Trace::depuis(v2(uc + ra, vc), 1.5 * PI).gabarit(ra, ha, hs).tourne(-11.0 * PI / 6.0).troncons;
    let q = rect(uc - r_tour, vc - r_tour, uc + r_tour, vc + r_tour);
    Ok(Esquisse {
        q,
        contour: cercle(centre, r_tour),
        trou: cercle(centre, neufert::HELICE_MUR.v),
        axe: giration::axe(&axe),
        bouche: v2(uc + ra, vc),
        bout: v2(uc + ra, vc),
        longueur: Some(2.0 * PI * ra),
        forme: Forme::Helice,
        entree,
        sortie,
        zone: q,
    })
}

/// Rampe latérale : une rampe droite à double sens au milieu de la façade haute, qui monte vers le second bout, et
/// ses girations (montée ou descente, entrée, axe, contour). On circule à droite : on monte par la voie côté
/// module, on descend par l'autre. À chaque bout, un demi-tour par l'allée transversale relie l'allée à la rampe :
/// voie unique de 4,00 m pour la montée, voie extérieure de 3,00 m pour la descente (NF P 91-100, § 3.3). Les
/// deux sens s'y croisent, comme au bout de toute allée.
#[allow(clippy::type_complexity)]
fn en_lateral(g: &Gabarit, lo: &Long, lr: f64) -> (RampeLoc, Vec<(bool, bool, Vec<V2>, Vec<V2>)>) {
    let (r, mg, hs) = (giration::rayon(), giration::marge(), giration::demi_droite());
    let ((v0, v1), a0, x0) = (g.bande_laterale(), g.facade + g.d, g.facade + g.pu);
    let (um, uc, ue) = ((lo.longueur - lr) / 2.0, x0 + mg + r, x0 + hs + r);
    // Montée : du milieu de l'allée, on serre à gauche pour prendre le demi-tour.
    let (vi, va) = (v0 + hs, a0 + g.allee - mg);
    let dv = va - (vi - 2.0 * r);
    let monte = Trace::depuis(v2(uc + long_s(dv, r) + AMORCE, va), PI).droit(AMORCE);
    let monte = en_s(monte, PI, -dv, r).tourne(-FRAC_PI_2).tourne(-FRAC_PI_2).droit(um - uc).troncons;
    let (ve, vb) = (v1 - hs, a0 + hs);
    let descend = Trace::depuis(v2(um, ve), PI).gabarit(r, hs, hs).droit(um - ue).tourne(FRAC_PI_2).droit(ve - vb - 2.0 * r).tourne(FRAC_PI_2).droit(AMORCE).troncons;
    // Au second bout, les mêmes en miroir, parcourus dans l'autre sens.
    let miroir = |l: Vec<V2>| l.into_iter().rev().map(|p| v2(lo.longueur - p.x, p.y)).collect::<Vec<_>>();
    let mut tours = Vec::new();
    for (montee, t) in [(true, &monte), (false, &descend)] {
        let (axe, contour) = (giration::axe(t), giration::contour(t));
        tours.push((montee, montee, axe.clone(), contour.clone()));
        tours.push((montee, !montee, miroir(axe), miroir(contour)));
    }
    let (q, m) = (rect(um, v0, um + lr, v1), (v0 + v1) / 2.0);
    let (bas, haut) = (v2(um, m), v2(um + lr, m));
    let rampe = RampeLoc { q, contour: q.to_vec(), bas, haut, axe: vec![bas, haut], longueur: lr, montee: true, double_sens: true, forme: Forme::Droite, trou: Vec::new(), cle: "RA/1".into() };
    (rampe, tours)
}

/// Demi-rampe en U à double sens au premier bout (repère du plateau ; le second bout s'en déduit
/// par un demi-tour). Elle relie l'allée du demi-plateau bas (v petits) à celle du demi-plateau
/// haut, décalé d'un demi-étage. On circule à droite : la montée tourne deux fois à droite par la
/// voie intérieure (3,50 m, trajectoire au rayon 6,75), la descente deux fois à gauche par la
/// voie extérieure (3,00 m, rayon 10,00), autour des mêmes centres. Rend la rampe et ses deux
/// trajectoires.
fn demi_rampe(g: &Gabarit, lo: &Long) -> (RampeLoc, Vec<Troncon>, Vec<Troncon>) {
    let ((ri, hi), (re, he)) = giration::double_sens();
    let (d, a) = (g.d, g.allee);
    let (aa, ab) = (g.vb(0) + d, g.vb(1) + d);
    // Voies des allées à double sens : intérieure (côté joint) et extérieure, au quart de l'allée.
    let (a_int, a_ext) = (aa + a - a / 4.0, aa + a / 4.0);
    let (b_int, b_ext) = (ab + a / 4.0, ab + a - a / 4.0);
    let uc = lo.debut;
    let (c1, c2) = (a_int + ri, b_int - ri);
    let s = (c2 - c1).max(0.0);
    let hd = giration::demi_droite();
    let montee = Trace::depuis(v2(uc + AMORCE, a_int), PI)
        .gabarit(ri, hi, hd)
        .droit(AMORCE)
        .tourne(-FRAC_PI_2)
        .droit(s)
        .tourne(-FRAC_PI_2)
        .droit(AMORCE)
        .troncons;
    let descente = Trace::depuis(v2(uc + AMORCE, b_ext), PI)
        .gabarit(re, he, hd)
        .droit(AMORCE)
        .saute(v2(uc, c2 + re))
        .tourne(FRAC_PI_2)
        .droit(s)
        .tourne(FRAC_PI_2)
        .saute(v2(uc, a_ext))
        .droit(AMORCE)
        .troncons;
    // Dalle de la rampe : de 5,00 à 11,50 m des centres.
    let (rm, hm) = ((ri - hi + re + he) / 2.0, (re + he - (ri - hi)) / 2.0);
    let dalle = Trace::depuis(v2(uc, c1 - rm), PI).gabarit(rm, hm, hm).tourne(-FRAC_PI_2).droit(s).tourne(-FRAC_PI_2).troncons;
    let axe = Trace::depuis(v2(uc, c1 - ri), PI).gabarit(ri, hi, hd).tourne(-FRAC_PI_2).droit(s).tourne(-FRAC_PI_2).troncons;
    let axe = giration::axe(&axe);
    let r = RampeLoc {
        q: rect(uc - re - he, c1 - re - he, uc, c2 + re + he),
        contour: giration::contour(&dalle),
        bas: axe[0],
        haut: *axe.last().unwrap(),
        axe,
        longueur: PI * ri + s,
        montee: true,
        double_sens: true,
        forme: Forme::DemiU,
        trou: Vec::new(),
        cle: String::new(),
    };
    (r, montee, descente)
}

/// Construit le plateau `larg` × `l` (dimensions utiles, voir `compte`). En implantation
/// automatique, garde celle qui laisse le plus de places par niveau courant.
pub fn construire(g: &Gabarit, larg: f64, l: f64) -> Option<Plan> {
    if g.rampe.is_some() && g.implantation == Implantation::Auto {
        let (mut best, mut refus): (Option<Plan>, Vec<String>) = (None, Vec::new());
        for implantation in [
            Implantation::Rangee,
            Implantation::Pignon,
            Implantation::DemiNiveaux,
            Implantation::Helice,
            Implantation::Inclines,
            Implantation::HeliceDouble,
            Implantation::HeliceCentre,
            Implantation::HeliceAnneau,
            Implantation::Laterale,
        ] {
            if g.enterre && matches!(implantation, Implantation::DemiNiveaux | Implantation::Inclines | Implantation::Laterale) {
                continue;
            }
            let Some(p) = construire(&Gabarit { implantation, ..*g }, larg, l) else { continue };
            refus.extend(p.refus.iter().cloned());
            let cle = |p: &Plan| (!p.rampes.is_empty(), p.places.len());
            if best.as_ref().is_none_or(|b| cle(&p) > cle(b)) {
                best = Some(p);
            }
        }
        return best.map(|mut b| {
            b.refus = if b.rampes.is_empty() { refus } else { Vec::new() };
            b
        });
    }
    // Demi-niveaux sur une emprise trop étroite pour deux modules : plateau sans rampe, refusé.
    if g.en_u() && travers(g, larg).is_none() {
        let mut p = construire(&Gabarit { implantation: Implantation::Rangee, rampe: None, ..*g }, larg, l)?;
        p.refus.push(format!(
            "{} : deux modules et leur joint, {} m de large, la dalle en offre {}",
            if g.implantation == Implantation::Inclines { "Plateaux inclinés" } else { "Demi-niveaux" },
            super::fr2(2.0 * g.facade + 2.0 * g.module() + g.joint()),
            super::fr2(larg)
        ));
        return Some(p);
    }
    // Rampe latérale sur une emprise trop étroite : plateau sans rampe, refusé.
    if g.laterale() && travers(g, larg).is_none() {
        let mut p = construire(&Gabarit { implantation: Implantation::Rangee, rampe: None, ..*g }, larg, l)?;
        p.refus.push(format!("Rampe latérale : {} m de large, la dalle en offre {}", super::fr2(g.bande_laterale().1 + g.pv + g.facade), super::fr2(larg)));
        return Some(p);
    }
    let t = travers(g, larg)?;
    let lo = long(g, l)?;
    let (w, d) = (g.w, g.d);
    let (debut, n) = (lo.debut, lo.par_rangee as usize);
    let fin = debut + n as f64 * w;
    let mut places = Vec::new();
    let mut allees = Vec::new();

    // Rangées de modules : rangée A (fond côté v bas), rangée B (fond côté v haut).
    let rangee = |places: &mut Vec<PlaceLoc>, fond: f64, sens: f64, nom: &str| {
        for j in 0..n {
            let (ua, ub) = (debut + j as f64 * w, debut + (j + 1) as f64 * w);
            let av = fond + sens * d;
            places.push(PlaceLoc {
                q: [v2(ua, fond), v2(ub, fond), v2(ub, av), v2(ua, av)],
                cle: format!("{nom}/{}", j + 1),
                rive: false,
            });
        }
    };
    for k in 0..t.modules {
        let vb = g.vb(k);
        rangee(&mut places, vb, 1.0, &format!("M{}A", k + 1));
        rangee(&mut places, vb + g.module(), -1.0, &format!("M{}B", k + 1));
        allees.push((rect(debut, vb + d, fin, vb + d + g.allee), format!("AL/M{}", k + 1)));
    }
    if t.demi {
        let vb = g.vb(t.modules);
        rangee(&mut places, vb, 1.0, "D");
        allees.push((rect(debut, vb + d, fin, vb + d + g.allee), "AL/D".into()));
    }
    // Allées transversales aux deux bouts, sur toute la largeur intérieure (en demi-niveaux, les
    // demi-rampes en U en tiennent lieu).
    let (v0, v1) = (g.facade, t.largeur - g.facade);
    if g.laterale() {
        // La rangée basse se prolonge devant les allées transversales ; celles-ci vont jusqu'à la rampe.
        for (nom, u, s) in [("X1A", debut, -1.0), ("X2A", fin, 1.0)] {
            for j in 0..(g.allee / w + 1e-9) as usize {
                let (a, b) = (u + s * j as f64 * w, u + s * (j + 1) as f64 * w);
                let (ua, ub) = (a.min(b), a.max(b));
                places.push(PlaceLoc { q: [v2(ua, v0), v2(ub, v0), v2(ub, v0 + d), v2(ua, v0 + d)], cle: format!("{nom}/{}", j + 1), rive: false });
            }
        }
        allees.push((rect(g.facade, v0 + d, debut, v1), "AL/X1".into()));
        allees.push((rect(fin, v0 + d, lo.longueur - g.facade, v1), "AL/X2".into()));
    } else if !g.en_u() {
        allees.push((rect(debut - g.allee_x1(), v0, debut, v1), "AL/X1".into()));
        allees.push((rect(fin, v0, fin + g.allee, v1), "AL/X2".into()));
    }
    let rives = g.rives && !g.en_u() && !g.exterieur() && !g.laterale();

    // Files longitudinales.
    let axes_v = lignes_v(g, &t);

    // Rampes droites (plusieurs niveaux), à sens unique : montée depuis le premier bout, descente
    // depuis le second, symétrique par rapport au centre du plateau. Elles se superposent d'un
    // niveau à l'autre ; leurs épures de giration d'entrée et de sortie (NF P 91-100, § 3.3).
    let (mut rampes, mut girations, mut zones, mut refus) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut implantation = None;
    // Allées propres à une implantation (allée élargie devant une tour en façade) : ni place ni
    // poteau dedans.
    let mut couloirs: Vec<([V2; 4], String)> = Vec::new();
    // Tour dans les rangées : bande sans places le long des allées qu'elle coupe.
    let mut bande: Option<Bande> = None;
    // Tour en façade construite sur le plateau tourné d'un demi-tour.
    let mut retourne = false;
    if g.en_u() {
        let inclines = g.implantation == Implantation::Inclines;
        let pre = if inclines { "Plateaux inclinés" } else { "Demi-niveaux" };
        // Plateaux inclinés : un demi-étage sur la longueur des rangées ; la plus grande pente d'une
        // place reste sous 7,5 % (NF P 91-100, § 3.4 ; l'axe des places à 90° est horizontal).
        let p_plateau = g.hauteur / 2.0 / (fin - debut);
        if g.allee < nf::VOIE_DROITE_DOUBLE_SENS.v - 1e-9 {
            refus.push(format!(
                "{pre} : allées de {} m, il en faut {} à double sens (NF P 91-100, § 3.3)",
                super::fr2(g.allee),
                super::fr2(nf::VOIE_DROITE_DOUBLE_SENS.v)
            ));
        } else if inclines && p_plateau > nf::PENTE_PLACE_MAX.v + 1e-9 {
            refus.push(format!(
                "{pre} : {} % sur {} m de rangées, la plus grande pente d'une place est limitée à 7,5 % (NF P 91-100, § 3.4) ; il faut {} m",
                super::fr2(p_plateau * 100.0),
                super::fr2(fin - debut),
                super::fr2(g.hauteur / 2.0 / nf::PENTE_PLACE_MAX.v)
            ));
        } else {
            implantation = Some(g.implantation);
            let (mut r0, tm, td) = demi_rampe(g, &lo);
            if inclines {
                r0.forme = Forme::Virage;
            }
            let nom = if inclines { "Demi-tour" } else { "Demi-rampe" };
            for i in 0..2 {
                let p = |q: V2| if i == 1 { v2(lo.longueur - q.x, t.largeur - q.y) } else { q };
                let cle = format!("RA/{}", i + 1);
                rampes.push(RampeLoc {
                    q: r0.q.map(p),
                    contour: r0.contour.iter().map(|&q| p(q)).collect(),
                    bas: p(r0.bas),
                    haut: p(r0.haut),
                    axe: r0.axe.iter().map(|&q| p(q)).collect(),
                    cle: cle.clone(),
                    ..r0.clone()
                });
                for (montee, tr) in [(true, &tm), (false, &td)] {
                    girations.push(Giration {
                        cle: format!("GI/{}/{}", i + 1, if montee { "M" } else { "D" }),
                        libelle: format!("{nom} {}, {}", i + 1, if montee { "montée" } else { "descente" }),
                        rampe: cle.clone(),
                        montee,
                        entree: montee,
                        axe: giration::axe(tr).into_iter().map(p).collect(),
                        contour: giration::contour(tr).into_iter().map(p).collect(),
                        conflits: Vec::new(),
                    });
                }
                zones.push(r0.q.map(p));
            }
            if inclines {
                // Les deux modules, chacun montant vers le bout où il rejoint l'autre au demi-étage :
                // le premier vers le second bout, le second vers le premier.
                for k in 0..2u32 {
                    let (v0, va) = (g.vb(k), g.vb(k) + d + g.allee / 2.0);
                    let q = rect(debut, v0, fin, v0 + g.module());
                    let (a, b) = if k == 0 { (v2(debut, va), v2(fin, va)) } else { (v2(fin, va), v2(debut, va)) };
                    rampes.push(RampeLoc {
                        q,
                        contour: q.to_vec(),
                        bas: a,
                        haut: b,
                        axe: vec![a, b],
                        longueur: fin - debut,
                        montee: true,
                        double_sens: true,
                        forme: Forme::Plateau,
                        trou: Vec::new(),
                        cle: format!("PI/{}", k + 1),
                    });
                }
            }
        }
    } else if let Some(lr) = g.rampe.filter(|_| g.laterale()) {
        if g.allee < nf::VOIE_DROITE_DOUBLE_SENS.v - 1e-9 {
            refus.push(format!("Rampe latérale : allée de {} m, il en faut {} à double sens (NF P 91-100, § 3.3)", super::fr2(g.allee), super::fr2(nf::VOIE_DROITE_DOUBLE_SENS.v)));
        } else if lo.longueur < g.longueur_laterale(lr) - 1e-9 {
            refus.push(format!("Rampe latérale : dalle de {} m de long, il en faut {} pour une rampe de {} m et deux demi-tours", super::fr2(lo.longueur), super::fr2(g.longueur_laterale(lr)), super::fr2(lr)));
        } else {
            implantation = Some(Implantation::Laterale);
            let (rampe, tours) = en_lateral(g, &lo, lr);
            for (montee, entree, axe, contour) in tours {
                girations.push(Giration {
                    cle: format!("GI/1/{}{}", if montee { "M" } else { "D" }, if entree { "E" } else { "S" }),
                    libelle: libelle(entree, montee),
                    rampe: rampe.cle.clone(),
                    montee,
                    entree,
                    axe,
                    contour,
                    conflits: Vec::new(),
                });
            }
            // Paliers, des allées transversales à la rampe : sans recul pour y entrer de la façade.
            let (a, b) = (rampe.q[0], rampe.q[2]);
            allees.push((rect(debut, a.y, a.x, v1), "AL/P1".into()));
            allees.push((rect(b.x, a.y, fin, v1), "AL/P2".into()));
            zones.push(rampe.q);
            rampes.push(rampe);
        }
    } else if let Some(lr) = g.rampe {
        let imp = match g.implantation {
            Implantation::Pignon | Implantation::Helice | Implantation::HeliceExt | Implantation::HeliceDouble | Implantation::HeliceFacade | Implantation::HeliceCentre | Implantation::HeliceAnneau => g.implantation,
            _ => Implantation::Rangee,
        };
        // Tour à double sens : une seule tour, montée et descente, au premier bout ou en façade
        // (avec l'allée élargie devant elle).
        let essai: Result<Vec<Esquisse>, String> = if imp == Implantation::HeliceDouble {
            en_helice_double(&cadres(g, &t, &lo)[0], g)
        } else if imp == Implantation::HeliceFacade {
            let cs = cadres(g, &t, &lo);
            en_helice_facade(&cs[0], g)
                .or_else(|_| {
                    retourne = true;
                    en_helice_facade(&cs[1], g)
                })
                .map(|(es, el)| {
                    couloirs.push((if retourne { el.map(|q| v2(lo.longueur - q.x, t.largeur - q.y)) } else { el }, "AL/E1".to_string()));
                    es
                })
        } else if matches!(imp, Implantation::HeliceCentre | Implantation::HeliceAnneau) {
            en_helice_centre(&cadres(g, &t, &lo)[0], g, imp == Implantation::HeliceAnneau).map(|(es, cl, b)| {
                couloirs.extend(cl);
                bande = Some(b);
                es
            })
        } else {
            cadres(g, &t, &lo)
            .iter()
            .enumerate()
            .map(|(i, c)| match imp {
                Implantation::Pignon => en_pignon(c, g, lr),
                Implantation::Helice | Implantation::HeliceExt => en_helice(c, g),
                // La descente se construit sur le plateau tourné d'un demi-tour : son ancre aussi.
                _ => en_rangee(c, g, lr, g.ancres[i].map(|p| if i == 1 { v2(lo.longueur - p.x, t.largeur - p.y) } else { p })),
            })
            .collect()
        };
        match essai {
            Ok(es) => {
                implantation = Some(imp);
                for (i, e) in es.into_iter().enumerate() {
                    // Descente : demi-tour autour du centre du plateau (sauf la tour à double sens,
                    // construite d'un seul tenant).
                    let p = |q: V2| if retourne || (i == 1 && !Gabarit::une_tour(imp)) { v2(lo.longueur - q.x, t.largeur - q.y) } else { q };
                    let montee = i == 0;
                    let cle = format!("RA/{}", i + 1);
                    let (bouche, bout) = (p(e.bouche), p(e.bout));
                    let q = e.q.map(p);
                    rampes.push(RampeLoc {
                        q,
                        contour: if e.contour.is_empty() { q.to_vec() } else { e.contour.iter().map(|&x| p(x)).collect() },
                        bas: if montee { bouche } else { bout },
                        haut: if montee { bout } else { bouche },
                        axe: if e.axe.is_empty() { vec![bouche, bout] } else { e.axe.iter().map(|&x| p(x)).collect() },
                        longueur: e.longueur.unwrap_or(lr),
                        montee,
                        double_sens: false,
                        forme: e.forme,
                        trou: e.trou.iter().map(|&x| p(x)).collect(),
                        cle: cle.clone(),
                    });
                    for (entree, tr) in [(true, &e.entree), (false, &e.sortie)] {
                        girations.push(Giration {
                            cle: format!("GI/{}/{}", i + 1, if entree { "E" } else { "S" }),
                            libelle: libelle(entree, montee),
                            rampe: cle.clone(),
                            montee,
                            entree,
                            axe: giration::axe(tr).into_iter().map(p).collect(),
                            contour: giration::contour(tr).into_iter().map(p).collect(),
                            conflits: Vec::new(),
                        });
                    }
                    zones.push(e.zone.map(p));
                }
            }
            Err(m) => refus.push(m),
        }
    }
    zones.extend(couloirs.iter().map(|c| c.0));
    // Allées coupées par la tour : un tronçon de part et d'autre de la bande.
    if let Some(b) = &bande {
        let mut coupe = Vec::new();
        for (q, cle) in allees.drain(..) {
            let (lo_, hi_) = giration::bornes(&q);
            if b.coupees.iter().any(|&(v0, v1)| (lo_.y - v0).abs() < 1e-6 && (hi_.y - v1).abs() < 1e-6) {
                for (k, (a, z)) in [(lo_.x, b.u0), (b.u1, hi_.x)].into_iter().enumerate() {
                    if z - a > 1e-6 {
                        coupe.push((rect(a, lo_.y, z, hi_.y), format!("{cle}/{}", k + 1)));
                    }
                }
            } else {
                coupe.push((q, cle));
            }
        }
        allees = coupe;
    }
    allees.extend(couloirs.iter().cloned());

    // Places de rive : fond contre la façade d'extrémité, entre deux files de poteaux ; avec les
    // tours hélicoïdales, avant contre l'allée transversale.
    // Tour au premier bout (hélices, tour à double sens) ; au second (hélices). Distances comptées
    // depuis chaque bout ; la bande du second bout commence à la fin des rangées.
    let (tour1, tour2) = (g.helice() || g.double(), g.helice());
    let debut2 = lo.longueur - fin;
    let fond_rive = if tour1 { debut - g.allee_x1() - d } else { g.facade };
    let fond_rive2 = if tour2 { debut2 - g.allee - d } else { g.facade };
    if rives {
        let n_win = axes_v.len() - 1;
        for (b, (fond, sens)) in [(fond_rive, 1.0), (lo.longueur - fond_rive2, -1.0)].into_iter().enumerate() {
            for (s, pair) in axes_v.windows(2).enumerate() {
                let k = ((pair[1] - pair[0] + 1e-9) / w).floor() as usize;
                let v0 = debut_rive(pair[0], pair[1], k, w, s == 0, s + 1 == n_win);
                for j in 0..k {
                    let (va, vb) = (v0 + j as f64 * w, v0 + (j + 1) as f64 * w);
                    let av = fond + sens * d;
                    places.push(PlaceLoc {
                        q: [v2(fond, va), v2(fond, vb), v2(av, vb), v2(av, va)],
                        cle: format!("R{}/{}/{}", b + 1, lettre(s), j + 1),
                        rive: true,
                    });
                }
            }
        }
    }

    // Places sous une rampe : à aucun niveau (au dernier, trémie de la montée). Dans une épure
    // d'extrémité basse : rendues au dernier niveau ; d'extrémité haute : rendues au rez.
    let boites: Vec<(V2, V2)> = girations.iter().map(|gi| giration::bornes(&gi.contour)).collect();
    let dans = |gi: &Giration, b: &(V2, V2), q: &[V2]| {
        let (lo_, hi_) = giration::bornes(q);
        b.0.x < hi_.x && b.1.x > lo_.x && b.0.y < hi_.y && b.1.y > lo_.y && giration::touche(&gi.contour, lo_, hi_)
    };
    let (mut places_rdc, mut places_dernier) = (Vec::new(), Vec::new());
    let toutes = std::mem::take(&mut places);
    // Place dont l'avant donne sur une rampe (1,00 m devant le milieu de son avant) : sans accès.
    let devant = |q: &[V2; 4]| {
        let (m, f) = ((q[2] + q[3]) * 0.5, (q[0] + q[1]) * 0.5);
        m + (m - f).norm()
    };
    for pl in toutes {
        if couloirs.iter().any(|c| chevauche(&pl.q, &c.0)) {
            continue;
        }
        // Rangée le long d'une allée coupée, dans la bande de la tour.
        if bande.as_ref().is_some_and(|b| {
            let (lo_, hi_) = giration::bornes(&pl.q);
            hi_.x > b.u0 + 1e-6 && lo_.x < b.u1 - 1e-6 && b.coupees.iter().any(|&(v0, v1)| (hi_.y - v0).abs() < 1e-6 || (lo_.y - v1).abs() < 1e-6)
        }) {
            continue;
        }
        let (lo_, hi_) = giration::bornes(&pl.q);
        if rampes.iter().filter(|r| r.occupe()).any(|r| chevauche(&pl.q, &r.q) && giration::touche(&r.contour, lo_, hi_)) {
            continue;
        }
        let p = devant(&pl.q);
        if rampes.iter().filter(|r| r.occupe()).any(|r| giration::dans_polygone(p, &r.contour)) {
            continue;
        }
        let (mut bas, mut haut) = (false, false);
        for (gi, b) in girations.iter().zip(&boites) {
            if dans(gi, b, &pl.q) {
                if gi.bas() {
                    bas = true;
                } else {
                    haut = true;
                }
            }
        }
        match (bas, haut) {
            (false, false) => places.push(pl),
            (true, false) => places_dernier.push(pl),
            (false, true) => places_rdc.push(pl),
            (true, true) => {}
        }
    }

    // Files transversales : façades d'extrémité, tête des places de rive (coupe la portée entre la
    // façade et le début des rangées), début et fin des rangées (poteaux au nu de l'allée
    // transversale), puis des travées réparties également : `travee` places au plus, des tailles
    // qui diffèrent d'une place au plus, chaque file sur une séparation de places.
    let tete = fond_rive + d - g.retrait - g.pu / 2.0;
    let tete2 = fond_rive2 + d - g.retrait - g.pu / 2.0;
    // Hélice : une file de plus derrière les places de pignon (ou au bord de l'allée transversale)
    // pour couper la bande d'extrémité.
    let arriere = if rives { fond_rive - g.pu / 2.0 } else { debut - g.allee_x1() - g.pu / 2.0 };
    let arriere2 = if rives { fond_rive2 - g.pu / 2.0 } else { debut2 - g.allee - g.pu / 2.0 };
    // Tours hors de la dalle : la dalle commence à la file derrière l'allée transversale.
    let mut axes_u = if g.exterieur() { Vec::new() } else { vec![g.facade + g.pu / 2.0] };
    if tour1 {
        axes_u.push(arriere);
    }
    if rives {
        axes_u.push(tete);
    }
    axes_u.push(debut + g.pu / 2.0);
    let nb = n.div_ceil(g.travee.max(1) as usize);
    for i in 1..nb {
        axes_u.push(debut + (i as f64 * n as f64 / nb as f64).round() * w);
    }
    axes_u.push(fin - g.pu / 2.0);
    if rives {
        axes_u.push(lo.longueur - tete2);
    }
    if tour2 {
        axes_u.push(lo.longueur - arriere2);
    }
    if !g.exterieur() {
        axes_u.push(lo.longueur - g.facade - g.pu / 2.0);
    }

    let mut poteaux = Vec::new();
    for (i, &u) in axes_u.iter().enumerate() {
        for (k, &v) in axes_v.iter().enumerate() {
            let c = v2(u, v);
            let q = rect(c.x - g.pu / 2.0, c.y - g.pv / 2.0, c.x + g.pu / 2.0, c.y + g.pv / 2.0);
            // Rien dans l'emprise d'une rampe ni à ses abords.
            if rampes.iter().filter(|r| r.occupe()).any(|r| chevauche(&q, &r.q)) || zones.iter().any(|z| chevauche(&q, z)) {
                continue;
            }
            poteaux.push(PoteauLoc {
                c,
                cle: format!("P/{}{}", lettre(k), i + 1),
            });
        }
    }
    // Contrôle des épures : poteaux restants, autre rampe, façades (nu intérieur).
    let (h_u, h_v) = (g.pu / 2.0, g.pv / 2.0);
    let (umax, vmax) = (lo.longueur - g.facade, t.largeur - g.facade);
    for (gi, b) in girations.iter_mut().zip(&boites) {
        let mut conflits: Vec<String> = Vec::new();
        for po in &poteaux {
            let q = rect(po.c.x - h_u, po.c.y - h_v, po.c.x + h_u, po.c.y + h_v);
            if dans(gi, b, &q) {
                conflits.push(po.cle.clone());
            }
        }
        // La tour à double sens : ses deux voies se croisent à la porte, ce n'est pas une gêne.
        let meme_tour = |r: &RampeLoc| {
            let centre = |q: &[V2; 4]| (q[0] + q[2]) * 0.5;
            rampes.iter().find(|x| x.cle == gi.rampe).is_some_and(|x| x.forme == Forme::Helice && r.forme == Forme::Helice && (centre(&x.q) - centre(&r.q)).len() < 1e-6)
        };
        for r in rampes.iter().filter(|r| r.occupe() && r.cle != gi.rampe && !meme_tour(r)) {
            if dans(gi, b, &r.q) {
                conflits.push(r.cle.clone());
            }
        }
        // Hors de la dalle, sauf dans une tour (tour en façade).
        let e = 1e-6;
        let dans_tour = |p: V2| rampes.iter().any(|r| r.forme == Forme::Helice && giration::dans_polygone(p, &r.contour));
        if gi.contour.iter().any(|&p| (p.x < g.facade - e || p.x > umax + e || p.y < g.facade - e || p.y > vmax + e) && !dans_tour(p)) {
            conflits.push("façade".into());
        }
        gi.conflits = conflits;
    }
    Some(Plan {
        travers: t,
        long: lo,
        places,
        places_rdc,
        places_dernier,
        allees,
        rampes,
        implantation,
        girations,
        refus,
        poteaux,
        noyaux: Vec::new(),
        recoupements: (true, Vec::new()),
        degagements: Vec::new(),
        axes_u,
        axes_v,
        retrait: if g.exterieur() { arriere - g.pu / 2.0 - g.facade } else { 0.0 },
    })
}

/// Plus grands entraxes des files transversales : le long des rangées, puis dans les zones
/// d'extrémité (places de pignon et allée transversale).
pub fn travees(plan: &Plan) -> (f64, f64) {
    let (d0, d1) = (plan.long.debut, plan.long.fin);
    let dans = |u: f64| u > d0 - 1e-6 && u < d1 + 1e-6;
    let (mut r, mut b) = (0.0f64, 0.0f64);
    for p in plan.axes_u.windows(2) {
        if dans(p[0]) && dans(p[1]) {
            r = r.max(p[1] - p[0]);
        } else {
            b = b.max(p[1] - p[0]);
        }
    }
    (r, b)
}

/// Poutres ou solives de poteau à poteau, en repère local, largeur `b` rognée au contour de la
/// dalle : sur chaque file transversale entre deux files longitudinales voisines (en travers), ou
/// sur chaque file longitudinale entre deux files transversales voisines (le long des allées).
/// Clé : `PO/{file}/{de}-{à}`.
pub fn ossature(plan: &Plan, sens: Sens, b: f64) -> Vec<([V2; 4], String)> {
    let (larg, long) = (plan.largeur(), plan.longueur());
    let mut out = Vec::new();
    match sens {
        Sens::Travers => {
            for (i, &u) in plan.axes_u.iter().enumerate() {
                let (u0, u1) = ((u - b / 2.0).max(0.0), (u + b / 2.0).min(long));
                for (k, p) in plan.axes_v.windows(2).enumerate() {
                    out.push((rect(u0, p[0], u1, p[1]), format!("PO/{}/{}-{}", i + 1, lettre(k), lettre(k + 1))));
                }
            }
        }
        Sens::Long => {
            for (k, &v) in plan.axes_v.iter().enumerate() {
                let (v0, v1) = ((v - b / 2.0).max(0.0), (v + b / 2.0).min(larg));
                for (i, p) in plan.axes_u.windows(2).enumerate() {
                    out.push((rect(p[0], v0, p[1], v1), format!("PO/{}/{}-{}", lettre(k), i + 1, i + 2)));
                }
            }
        }
    }
    // Rien dans l'emprise d'une rampe (à 2 cm près, pour les poutres de façade un peu plus larges
    // que les poteaux).
    out.retain(|(q, _)| {
        let (lo, hi) = giration::bornes(q);
        !plan.rampes.iter().filter(|r| r.occupe()).any(|r| chevauche(q, &r.q) && giration::touche(&r.contour, lo + v2(0.02, 0.02), hi - v2(0.02, 0.02)))
    });
    out
}

/// Emprise d'un plateau dans le repère du plan : origine (coin de dalle), direction des allées u,
/// direction en travers v, largeur (selon v) et longueur (selon u).
#[derive(Clone, Copy, Debug)]
pub struct Emprise {
    pub o: V2,
    pub u: V2,
    pub v: V2,
    pub largeur: f64,
    pub longueur: f64,
}

impl Emprise {
    pub fn monde(&self, p: V2) -> V2 {
        self.o + self.u * p.x + self.v * p.y
    }
    /// Distance d'un point du site à la dalle ; 0 dedans.
    pub fn distance(&self, p: V2) -> f64 {
        let d = p - self.o;
        let hors = |x: f64, l: f64| (-x).max(x - l).max(0.0);
        hors(d.dot(self.u), self.longueur).hypot(hors(d.dot(self.v), self.largeur))
    }
}

/// Plus grands rectangles libres de la région `rings` (pair-impair) tournée de `deg` degrés, sur une trame au
/// pas `pas` (m) : centre dans le repère tourné, étendue en x et en y.
pub fn rectangles(rings: &[Vec<V2>], deg: f64, pas: f64, mut vu: impl FnMut(V2, f64, f64)) {
    let (c, s) = (deg.to_radians().cos(), deg.to_radians().sin());
    let rr = rotate_rings(rings, c, -s);
    let (mut lo, mut hi) = (v2(f64::MAX, f64::MAX), v2(f64::MIN, f64::MIN));
    for p in rr.iter().flatten() {
        lo = v2(lo.x.min(p.x), lo.y.min(p.y));
        hi = v2(hi.x.max(p.x), hi.y.max(p.y));
    }
    if hi.x <= lo.x || hi.y <= lo.y {
        return;
    }
    let nx = ((hi.x - lo.x) / pas).ceil() as usize;
    let ny = ((hi.y - lo.y) / pas).ceil() as usize;
    let mut iv: Vec<(f64, f64)> = Vec::new();
    let mut haut = vec![0u32; nx];
    let mut pile: Vec<(usize, u32)> = Vec::with_capacity(nx);
    let mut ligne = vec![false; nx];
    for j in 0..ny {
        let (ya, yb) = (lo.y + j as f64 * pas, lo.y + (j + 1) as f64 * pas);
        strip_intervals(&rr, ya, yb, &mut iv);
        ligne.iter_mut().for_each(|x| *x = false);
        for &(a, b) in &iv {
            let i0 = (((a - lo.x) / pas) - 1e-9).ceil().max(0.0) as usize;
            let i1 = ((((b - lo.x) / pas) + 1e-9).floor() as usize).min(nx);
            for x in ligne.iter_mut().take(i1).skip(i0) {
                *x = true;
            }
        }
        for i in 0..nx {
            haut[i] = if ligne[i] { haut[i] + 1 } else { 0 };
        }
        // Rectangles maximaux dont le bas est la rangée j (histogramme et pile).
        pile.clear();
        for i in 0..=nx {
            let h = if i < nx { haut[i] } else { 0 };
            let mut debut = i;
            while let Some(&(s0, h0)) = pile.last() {
                if h0 <= h {
                    break;
                }
                pile.pop();
                let centre = v2(lo.x + (s0 as f64 + (i - s0) as f64 / 2.0) * pas, lo.y + (j as f64 + 1.0 - h0 as f64 / 2.0) * pas);
                vu(centre, (i - s0) as f64 * pas, h0 as f64 * pas);
                debut = s0;
            }
            if h > 0 && pile.last().map_or(true, |&(_, h0)| h0 < h) {
                pile.push((debut, h));
            }
        }
    }
}

/// Emprise de centre `centre` (repère tourné de `deg` degrés), allées selon x ou selon y de ce repère.
pub fn emprise_tournee(centre: V2, deg: f64, le_long_de_x: bool, largeur: f64, longueur: f64) -> Emprise {
    let (c, s) = (deg.to_radians().cos(), deg.to_radians().sin());
    // Repère : u le long des allées, v à sa gauche ; rotation inverse vers le plan.
    let (ul, vl) = if le_long_de_x { (v2(1.0, 0.0), v2(0.0, 1.0)) } else { (v2(0.0, 1.0), v2(-1.0, 0.0)) };
    let (u, v) = (ul.rot(c, s), vl.rot(c, s));
    Emprise { o: centre.rot(c, s) - u * (longueur / 2.0) - v * (largeur / 2.0), u, v, largeur, longueur }
}

/// Cherche, parmi les orientations `angles` (degrés), le plateau qui contient le plus de places
/// dans la région `rings` (pair-impair). Trame de recherche au pas `pas` (m). Le rectangle retenu
/// est réduit à ses dimensions utiles et centré dans le plus grand rectangle libre trouvé.
/// `sens_impose` : les allées suivent exactement l'angle donné.
pub fn chercher(
    g: &Gabarit,
    rings: &[Vec<V2>],
    angles: &[f64],
    pas: f64,
    sens_impose: bool,
) -> Option<(Emprise, usize)> {
    // (rampes placées, places, surface utile, emprise)
    let mut best: Option<(bool, usize, f64, Emprise)> = None;
    let mut memo = std::collections::HashMap::new();
    let densite = 2.0 / (g.w * g.module());
    for &deg in angles {
        rectangles(rings, deg, pas, |centre, wx, hy| {
            let borne = (wx * hy * densite) as usize + 1;
            if best.is_some_and(|b| b.0 && borne < b.1) {
                return;
            }
            for (larg, l, le_long_de_x) in [(hy, wx, true), (wx, hy, false)].into_iter().take(if sens_impose { 1 } else { 2 }) {
                let Some((ok, n, t, lg, _)) = evalue(g, larg, l, &mut memo) else { continue };
                let aire = t.largeur * lg.longueur;
                if best.map_or(true, |b| (ok, n) > (b.0, b.1) || (ok == b.0 && n == b.1 && aire < b.2 - 1e-6)) {
                    best = Some((ok, n, aire, emprise_tournee(centre, deg, le_long_de_x, t.largeur, lg.longueur)));
                }
            }
        });
    }
    best.map(|(_, n, _, e)| (e, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gab() -> Gabarit {
        Gabarit {
            w: 2.5,
            d: 5.0,
            allee: 6.0,
            facade: 0.2,
            pu: 0.3,
            pv: 0.6,
            travee: 3,
            rives: true,
            densite: Densite::Longue,
            retrait: 0.65,
            rampe: None,
            rampe_largeur: 3.25,
            voie_helice: 4.0,
            implantation: Implantation::Auto,
            ancres: [None; 2],
            hauteur: 2.9,
            enterre: false,
        }
    }

    #[test]
    fn calcul_a_la_main() {
        // Plateau 32,40 × 60 m, places 2,50 × 5,00, allées 6,00, façades 0,20 :
        // - en travers, 32,00 m utiles = 2 modules de 16,00 m ;
        // - en long, rangées de 60 − 2 × (0,20 + 5,00 + 6,00) = 37,60 m → 15 places de 2,50 m ;
        // - 4 rangées × 15 = 60 places ;
        // - rives : files de poteaux à 0,50 / 16,20 / 31,90 m → 2 travées de 15,70 m → 6 + 6 places,
        //   soit 12 par façade d'extrémité et 24 en tout ;
        // - total 84 places, plateau utile 32,40 × 59,90 m.
        let g = gab();
        let (n, t, lo) = compte(&g, 32.4, 60.0).unwrap();
        assert_eq!((t.modules, t.demi), (2, false));
        assert_eq!(lo.par_rangee, 15);
        assert!((t.largeur - 32.4).abs() < 1e-9 && (lo.longueur - 59.9).abs() < 1e-9);
        assert_eq!(n, 84);
        let p = construire(&g, 32.4, 60.0).unwrap();
        assert_eq!(p.places.len(), 84);
        assert_eq!(p.places.iter().filter(|q| q.rive).count(), 24);
        assert_eq!(p.axes_v.len(), 3);
        // Files transversales : 2 façades + 2 têtes de rive + début + 4 intermédiaires (pas de
        // 7,50 m) + fin.
        assert_eq!(p.axes_u.len(), 2 + 2 + 2 + 4);
        assert_eq!(p.poteaux.len(), 10 * 3);
    }

    #[test]
    fn demi_module_et_sans_rives() {
        let mut g = gab();
        g.rives = false;
        // 0,20 + 16,00 + (5,00 + 6,00 + 0,60) + 0,20 = 28,00 m : un module et un demi-module.
        let (n, t, lo) = compte(&g, 28.0, 40.0).unwrap();
        assert_eq!((t.modules, t.demi), (1, true));
        // Sans rives : rangées de 40 − 2 × (0,20 + 0,30 + 6,00) = 27,00 m → 10 places, 3 rangées.
        assert_eq!(lo.par_rangee, 10);
        assert_eq!(n, 30);
        assert_eq!(construire(&g, 28.0, 40.0).unwrap().places.len(), 30);
        // Trop étroit pour une rangée et son allée.
        assert!(compte(&g, 11.0, 40.0).is_none());
    }

    #[test]
    fn compte_egale_construction() {
        let g = gab();
        for larg in [16.4, 17.0, 23.0, 28.0, 32.4, 40.0, 49.0, 64.8] {
            for l in [30.0, 41.3, 60.0, 77.7] {
                if let Some((n, _, _)) = compte(&g, larg, l) {
                    assert_eq!(construire(&g, larg, l).unwrap().places.len(), n, "{larg} × {l}");
                }
            }
        }
    }

    #[test]
    fn poteaux_conformes() {
        // Aucun poteau dans une allée. Tout poteau qui touche une place y laisse au moins 2,00 m de
        // largeur et se trouve soit dans le premier 1,10 m du fond (NF P 91-100, fig. 2), soit en
        // tête de place, le nu à 0,65 m au moins de l'allée (tab. 3) et le poteau entier dans les
        // 1,25 m côté allée (Neufert p. 274).
        // Aussi en demi-niveaux (poteaux du joint à cheval sur les deux fonds de place) et avec les
        // tours hélicoïdales (places de pignon contre l'allée transversale).
        for densite in [Densite::Longue, Densite::Moyenne, Densite::Courte] {
            let plat = Gabarit { densite, ..gab() };
            let demi = Gabarit { rampe: Some(18.36), implantation: Implantation::DemiNiveaux, ..plat };
            let helice = Gabarit { implantation: Implantation::Helice, ..demi };
            for (g, larg, l) in [(plat, 32.4, 60.0), (plat, 28.0, 41.3), (plat, 49.0, 77.7), (plat, 12.0, 30.0), (demi, 33.0, 60.0), (helice, 48.4, 80.0)] {
                let p = construire(&g, larg, l).unwrap();
                for po in &p.poteaux {
                    let (a, b) = (po.c - v2(g.pu / 2.0, g.pv / 2.0), po.c + v2(g.pu / 2.0, g.pv / 2.0));
                    let inter = |q: &[V2; 4]| {
                        let (qa, qb) = (
                            v2(q.iter().map(|p| p.x).fold(f64::MAX, f64::min), q.iter().map(|p| p.y).fold(f64::MAX, f64::min)),
                            v2(q.iter().map(|p| p.x).fold(f64::MIN, f64::max), q.iter().map(|p| p.y).fold(f64::MIN, f64::max)),
                        );
                        let (ix, iy) = ((b.x.min(qb.x) - a.x.max(qa.x)), (b.y.min(qb.y) - a.y.max(qa.y)));
                        (ix > 1e-6 && iy > 1e-6).then_some((ix, iy))
                    };
                    for (q, cle) in &p.allees {
                        assert!(inter(q).is_none(), "{densite:?} {larg}×{l} : poteau {} dans {cle}", po.cle);
                    }
                    for pl in &p.places {
                        if inter(&pl.q).is_none() {
                            continue;
                        }
                        let (ix, iy) = inter(&pl.q).unwrap();
                        // Axe de la place : du fond (q[0]) vers l'avant (q[3]).
                        let fond_u = (pl.q[0].x - pl.q[1].x).abs() < 1e-9;
                        let (f, av, ca, cb, reste) = if fond_u {
                            (pl.q[0].x, pl.q[3].x, a.x, b.x, g.w - iy)
                        } else {
                            (pl.q[0].y, pl.q[3].y, a.y, b.y, g.w - ix)
                        };
                        let s = (av - f).signum();
                        let (x, y) = ((ca - f) * s, (cb - f) * s);
                        // Faces du poteau comptées depuis le fond, ramenées à la place.
                        let (t0, t1) = (x.min(y).max(0.0), x.max(y).min(g.d));
                        let au_fond = t1 <= 1.10 + 1e-9;
                        let en_tete = g.d - t1 >= 0.65 - 1e-9 && g.d - t0 <= 1.25 + 1e-9;
                        assert!(
                            reste >= 2.0 - 1e-9 && (au_fond || en_tete),
                            "{densite:?} {larg}×{l} : {} dans {} (faces à {t0:.2} et {t1:.2} du fond)",
                            po.cle,
                            pl.cle
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn rampes_le_long_des_allees() {
        // 32,40 × 60 m (2 modules, 15 places par rangée, rangées de 11,20 à 48,70), rampe de
        // 2,90 / 0,18 + (10 + 15) × 0,18 / 2 = 18,36 m, voie de 3,25 m, giration au rayon 6,50.
        // Montée dans la rangée M1A, voie v 1,95 → 5,20 (axe 3,575) contre l'allée M1. Entrée :
        // depuis l'allée M2 (trajectoire à 25,20, 2,00 m sous son bord haut), quart de tour dans
        // l'allée transversale (trajectoire à u 7,20), descente jusqu'à 3,575 + 6,50, quart de tour
        // vers +u : bouche à 7,20 + 6,50 = 13,70. Rampe 13,70 → 32,06. Sortie en S jusqu'à 6,70
        // (1,50 dans l'allée) : écart 3,125, angle acos(1 − 3,125 / 13) = 40,5°, longueur
        // 13 sin 40,5° = 8,46, fin à 40,52 ≤ 48,70.
        // Places de M1A (11,20 + 2,50 j) : j = 1 à 8 sous la rampe ; j = 0 dans l'épure d'entrée
        // (rendue au dernier niveau) ; j = 9, 10, 11 dans le S de sortie (rendues au rez).
        // Descente symétrique dans M2B : 8 sous la rampe, 1 rendue au rez, 3 au dernier.
        // Niveau courant : 84 − 2 × (8 + 1 + 3) = 60 ; rez et dernier : 64.
        let lr = crate::ouvrage::normes::longueur_rampe(2.9, 0.18, 10.0, 15.0);
        assert!((lr - 18.3611).abs() < 1e-3, "{lr}");
        let g = Gabarit { rampe: Some(lr), ..gab() };
        let p = construire(&g, 32.4, 60.0).unwrap();
        assert_eq!(p.implantation, Some(Implantation::Rangee));
        assert_eq!(p.rampes.len(), 2);
        let r = &p.rampes[0];
        let (lo, hi) = giration::bornes(&r.q);
        assert!((lo - v2(13.7, 1.95)).len() < 1e-9 && (hi - v2(13.7 + lr, 5.2)).len() < 1e-9, "{lo:?} {hi:?}");
        let r2 = &p.rampes[1];
        let (lo, hi) = giration::bornes(&r2.q);
        assert!((lo - v2(59.9 - 13.7 - lr, 27.2)).len() < 1e-9 && (hi - v2(46.2, 30.45)).len() < 1e-9, "{lo:?} {hi:?}");
        assert!((r2.haut - v2(46.2, 28.825)).len() < 1e-9 && !r2.montee);
        assert_eq!((p.places.len(), p.places_rdc.len(), p.places_dernier.len()), (60, 4, 4));
        let cles = |v: &[PlaceLoc]| {
            let mut c: Vec<String> = v.iter().map(|pl| pl.cle.clone()).collect();
            c.sort();
            c
        };
        assert_eq!(cles(&p.places_rdc), ["M1A/10", "M1A/11", "M1A/12", "M2B/15"]);
        assert_eq!(cles(&p.places_dernier), ["M1A/1", "M2B/4", "M2B/5", "M2B/6"]);
        // Fin du S de sortie de la montée, puis 3,00 m d'amorce dans l'allée.
        let s = p.girations.iter().find(|gi| gi.montee && !gi.entree).unwrap();
        let fin = *s.axe.last().unwrap();
        assert!((fin - v2(13.7 + lr + 8.4558 + 3.0, 6.7)).len() < 1e-3, "{fin:?}");
        // Aucun poteau retiré (ils sont en façade et en dos à dos), aucune épure gênée, et l'entrée
        // frôle sans les toucher les places de pignon et la rangée M2B.
        assert_eq!(p.poteaux.len(), 30);
        assert_eq!(p.girations.len(), 4);
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty()), "{:?}", p.girations.iter().map(|gi| &gi.conflits).collect::<Vec<_>>());
        assert_eq!(p.places.iter().filter(|q| q.rive).count(), 24);
        assert_eq!(compte(&g, 32.4, 60.0).unwrap().0, 60);
        // Rien dans les rampes : places, poteaux, poutres.
        let q = |c: V2| rect(c.x - g.pu / 2.0, c.y - g.pv / 2.0, c.x + g.pu / 2.0, c.y + g.pv / 2.0);
        for r in &p.rampes {
            assert!(!p.places.iter().chain(&p.places_rdc).chain(&p.places_dernier).any(|pl| chevauche(&pl.q, &r.q)));
            assert!(!p.poteaux.iter().any(|po| chevauche(&q(po.c), &r.q)));
            assert!(!ossature(&p, Sens::Long, 1.1).iter().any(|(o, _)| chevauche(o, &r.q)));
        }
        // Rangées trop courtes : 40,52 − 11,20 = 29,32 m de rangée nécessaires. En automatique, la tour à double sens
        // tient (bande de 26,675 m, 4 places par rangée), mais un seul module et sa rampe latérale en gardent plus.
        let p = construire(&Gabarit { implantation: Implantation::Rangee, ..g }, 32.4, 50.0).unwrap();
        assert!(p.rampes.is_empty() && p.refus.iter().any(|m| m.contains("29,32 m de rangée")), "{:?}", p.refus);
        let tour = construire(&Gabarit { implantation: Implantation::HeliceDouble, ..g }, 32.4, 50.0).unwrap();
        let p = construire(&g, 32.4, 50.0).unwrap();
        assert!(!tour.rampes.is_empty() && p.implantation == Some(Implantation::Laterale) && p.places.len() > tour.places.len());
        // Un module : pas d'autre allée pour aborder la rampe, ni de place en pignon, ni d'allée de
        // part et d'autre d'une tour.
        let p = construire(&g, 16.4, 60.0).unwrap();
        assert!(p.rampes.is_empty() && p.refus.len() == 9, "{:?}", p.refus);
    }

    /// Rampe latérale de 6,00 m (voies de 3,25 m réglées) : 0,20 + 5,00 + 2,00 + 13,00 − 1,50 = 18,70 m, puis poteau et
    /// façade, 25,50 m de large. En long, 9,00 m à chaque bout et la rampe.
    #[test]
    fn rampe_laterale_a_la_main() {
        let lr = 20.52;
        let g = Gabarit { rampe: Some(lr), implantation: Implantation::Laterale, ..gab() };
        let p = construire(&g, 30.0, 46.0).unwrap();
        assert!((p.largeur() - 25.5).abs() < 1e-9 && p.implantation == Some(Implantation::Laterale) && p.rampes.len() == 1);
        let q = p.rampes[0].q;
        assert!((q[0].y - 18.7).abs() < 1e-9 && (q[2].y - 24.7).abs() < 1e-9 && (q[0].x - (p.longueur() - lr) / 2.0).abs() < 1e-9);
        // Deux rangées de 13 places (32,50 m entre des bouts de 6,50 m) et deux places devant chaque allée transversale.
        assert_eq!((p.long.par_rangee, p.places.len()), (13, 30));
        assert!(p.girations.len() == 4 && p.girations.iter().all(|gi| gi.conflits.is_empty()), "{:?}", p.girations.iter().map(|g| &g.conflits).collect::<Vec<_>>());
        assert!(p.poteaux.iter().all(|c| !chevauche(&rect(c.c.x - 0.15, c.c.y - 0.3, c.c.x + 0.15, c.c.y + 0.3), &q)));
        let refus = |larg: f64, l: f64| construire(&g, larg, l).unwrap().refus.join(" ");
        assert!(refus(25.0, 46.0).contains("Rampe latérale : 25,50 m de large, la dalle en offre 25,00"), "{}", refus(25.0, 46.0));
        assert!(refus(30.0, 37.0).contains("il en faut 38,52 pour une rampe de 20,52 m"), "{}", refus(30.0, 37.0));
    }

    /// Tour au centre sur 48,40 × 100 (99,90) : rangées de 11,20 à 88,70 (31 places), trois
    /// modules ; la tour se place entre l'allée basse (5,20 à 11,20) et l'allée haute (37,20 à
    /// 43,20), centre en v à (11,20 + 37,20) / 2 = 24,20, et coupe l'allée centrale. Bande de 11,05
    /// + 2,025 + 13,10 + 6,00 = 32,175 m au milieu des rangées (49,95), bord est sur la grille des
    /// places : 11,20 + 22 × 2,50 = 66,20 ; allée transversale de 60,20 à 66,20, tour centrée en
    /// 66,20 - 6,00 - 13,10 = 47,10, allée des portes de 47,10 - 13,075 = 34,025 à 47,10 - 4,975 =
    /// 42,125 ; portes à 47,10 - 7,00 = 40,10 (montée) et 47,10 - 11,05 = 36,05 (descente).
    /// L'allée centrale va de 11,20 à 34,025 et de 66,20 à 88,70. Places : 6 × 31 = 186, moins 13
    /// par rangée de l'allée coupée dans la bande (places 10 à 22) et 13 par rangée de l'allée basse
    /// et de l'allée haute contre la tour (4 sous l'allée des portes, 6 sous la tour, 3 sous
    /// l'allée transversale) : 134, et 2 × 18 places de pignon, 170.
    #[test]
    fn helice_centre_a_la_main() {
        let g = Gabarit { implantation: Implantation::HeliceCentre, rampe: Some(18.36), ..gab() };
        let p = construire(&g, 48.4, 100.0).unwrap();
        assert_eq!(p.implantation, Some(Implantation::HeliceCentre));
        assert!((p.longueur() - 99.9).abs() < 1e-9);
        let pr = |a: V2, b: V2| assert!((a - b).len() < 1e-9, "{a:?} ≠ {b:?}");
        let (m, d) = (&p.rampes[0], &p.rampes[1]);
        assert!(m.montee && !d.montee && m.forme == Forme::Helice && d.forme == Forme::Helice);
        pr(m.bas, v2(40.1, 24.2));
        pr(d.bas, v2(36.05, 24.2));
        let (lo, hi) = giration::bornes(&d.q);
        pr(lo, v2(34.0, 11.1));
        pr(hi, v2(60.2, 37.3));
        let al = |c: &str| p.allees.iter().find(|a| a.1 == c).map(|a| giration::bornes(&a.0)).unwrap();
        pr(al("AL/M2/1").1, v2(34.025, 27.2));
        pr(al("AL/M2/2").0, v2(66.2, 21.2));
        pr(al("AL/X3").0, v2(34.025, 11.2));
        pr(al("AL/X3").1, v2(42.125, 37.2));
        pr(al("AL/X4").0, v2(60.2, 11.2));
        assert!(!p.allees.iter().any(|a| a.1 == "AL/M2"));
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty()));
        assert_eq!(p.places.len(), 170);
        assert_eq!(p.places.iter().filter(|pl| pl.cle.starts_with("M2")).count(), 2 * (31 - 13));
        // Deux modules : pas d'allée de part et d'autre de la tour ; rangées trop courtes.
        let p = construire(&g, 32.4, 100.0).unwrap();
        assert!(p.rampes.is_empty() && p.refus.iter().any(|m| m.contains("trois modules")), "{:?}", p.refus);
        let p = construire(&g, 48.4, 50.0).unwrap();
        assert!(p.rampes.is_empty() && p.refus.iter().any(|m| m.contains("37,18 m de rangées")), "{:?}", p.refus);
    }

    /// Tour en anneau sur 48,40 × 45 (44,50) : allée transversale du premier bout de 8,10 m (de
    /// 5,20 à 13,30), rangées de 13,30 à 33,30 (8 places) ; tour contre elle, centrée en 13,30 +
    /// 7,00 - 2,025 = 18,275, v = 24,20, jusqu'à 31,375 ; au-delà, pas la place d'une allée et d'une
    /// place : l'allée du second bout la borde, l'allée centrale disparaît. Le parking entoure la
    /// tour. Sur 48,40 × 80, une allée transversale de 31,375 à 38,30 (grille des places) et
    /// l'allée centrale reprend au-delà.
    #[test]
    fn helice_anneau_a_la_main() {
        let g = Gabarit { implantation: Implantation::HeliceAnneau, rampe: Some(18.36), ..gab() };
        let p = construire(&g, 48.4, 45.0).unwrap();
        assert_eq!(p.implantation, Some(Implantation::HeliceAnneau));
        assert!((p.longueur() - 44.5).abs() < 1e-9);
        let pr = |a: V2, b: V2| assert!((a - b).len() < 1e-9, "{a:?} ≠ {b:?}");
        pr(p.rampes[0].bas, v2(11.275, 24.2));
        pr(p.rampes[1].bas, v2(7.225, 24.2));
        let cles: Vec<&str> = p.allees.iter().map(|a| a.1.as_str()).collect();
        assert_eq!(cles, ["AL/M1", "AL/M3", "AL/X1", "AL/X2"]);
        pr(giration::bornes(&p.allees[2].0).0, v2(5.2, 0.2));
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty()));
        assert_eq!(p.places.len(), 50);
        let p = construire(&g, 48.4, 80.0).unwrap();
        let al = |c: &str| p.allees.iter().find(|a| a.1 == c).map(|a| giration::bornes(&a.0)).unwrap();
        pr(al("AL/X3").0, v2(31.375, 11.2));
        pr(al("AL/X3").1, v2(38.3, 37.2));
        pr(al("AL/M2/2").0, v2(38.3, 21.2));
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty()));
    }

    /// Tour en façade sur 32,40 × 80 (79,90) : rangées de 11,20 à 68,70, tour au milieu, u =
    /// 39,95. L'allée haute (21,20 à 27,20) s'élargit à 8,10 m (jusqu'à 29,30) : voies à 23,225
    /// (vers l'est, descente) et 27,275 (vers l'ouest, montée), centre de la tour à 27,275 + 7,00 =
    /// 34,275, à 1,875 m au-delà de la dalle ; tour de 21,175 à 47,375. Raccords en S depuis les
    /// voies ordinaires (à 2,00 m des bords) : 27,275 - 25,20 = 2,075 m sur 13 sin(acos(1 - 2,075 /
    /// 13)) = 7,05 m pour la montée ; 0,025 m sur 0,81 m pour la descente.
    #[test]
    fn helice_facade_a_la_main() {
        let g = Gabarit { implantation: Implantation::HeliceFacade, rampe: Some(18.36), ..gab() };
        let p = construire(&g, 32.4, 80.0).unwrap();
        assert_eq!(p.implantation, Some(Implantation::HeliceFacade));
        let pr = |a: V2, b: V2| assert!((a - b).len() < 1e-6, "{a:?} ≠ {b:?}");
        pr(p.rampes[0].bas, v2(39.95, 27.275));
        pr(p.rampes[1].bas, v2(39.95, 23.225));
        let (lo, hi) = giration::bornes(&p.rampes[1].q);
        pr(lo, v2(26.85, 21.175));
        pr(hi, v2(53.05, 47.375));
        let s = 13.0 * (1.0 - 2.075 / 13.0f64).acos().sin();
        let (lo, hi) = giration::bornes(&p.allees.iter().find(|a| a.1 == "AL/E1").unwrap().0);
        pr(lo, v2(39.95 - 13.1 - s, 21.2));
        pr(hi, v2(39.95 + 13.1 + s, 29.3));
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty()));
        assert_eq!(p.places.len(), 94);
        let p = construire(&g, 32.4, 50.0).unwrap();
        assert!(p.rampes.is_empty() && p.refus.iter().any(|m| m.contains("40,29 m de rangées")), "{:?}", p.refus);
        let p = construire(&g, 16.4, 80.0).unwrap();
        assert!(p.rampes.is_empty() && p.refus.iter().any(|m| m.contains("deux allées")), "{:?}", p.refus);
    }

    /// Tours hors de la dalle sur 48,40 × 80 (emprise de 79 m, tours comprises) : mêmes tours que
    /// les hélices intérieures (de 0,50 à 19,50 et de 59,50 à 78,50), mais la dalle s'arrête à la
    /// file derrière l'allée transversale : 0,20 + 21,80 - 6,00 = 16,00 (début de l'allée), moins
    /// la file de 0,30 et la façade de 0,20, soit 15,50 m de retrait à chaque bout. La tour n'entre
    /// dans la dalle que sur 19,50 - 15,50 = 4,00 m, par sa porte sur l'allée transversale. Plus de
    /// places de pignon : 96 - 12 = 84 places par niveau courant, et aucune dans les épures (les
    /// 4 + 4 rendues au rez et au dernier étaient des places de pignon). Files de poteaux de 15,85
    /// (15,50 + 0,20 + 0,15) à 63,15 : rien hors de la dalle.
    #[test]
    fn helice_hors_dalle_a_la_main() {
        let g = Gabarit { implantation: Implantation::HeliceExt, rampe: Some(18.36), ..gab() };
        let p = construire(&g, 48.4, 80.0).unwrap();
        let int = construire(&Gabarit { implantation: Implantation::Helice, ..g }, 48.4, 80.0).unwrap();
        assert_eq!(p.implantation, Some(Implantation::HeliceExt));
        assert!((p.longueur() - 79.0).abs() < 1e-9 && (p.retrait - 15.5).abs() < 1e-9 && int.retrait == 0.0);
        for (a, b) in p.rampes.iter().zip(&int.rampes) {
            assert_eq!(giration::bornes(&a.q), giration::bornes(&b.q));
        }
        let (lo, hi) = giration::bornes(&p.rampes[0].q);
        assert!((lo.x - 0.5).abs() < 1e-9 && (hi.x - 19.5).abs() < 1e-9);
        assert_eq!((int.places.len(), int.places.iter().filter(|x| x.rive).count()), (96, 12));
        assert_eq!((p.places.len(), p.places_rdc.len(), p.places_dernier.len()), (84, 0, 0));
        assert!(!p.places.iter().any(|x| x.rive));
        assert!((p.axes_u[0] - 15.85).abs() < 1e-9 && (p.axes_u.last().unwrap() - 63.15).abs() < 1e-9);
        assert!(p.poteaux.iter().all(|po| po.c.x > p.retrait && po.c.x < p.longueur() - p.retrait));
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty()));
        // Deux modules : mêmes tours, au milieu de la largeur (16,20), même retrait.
        let p = construire(&g, 32.4, 80.0).unwrap();
        assert_eq!(p.implantation, Some(Implantation::HeliceExt), "{:?}", p.refus);
        assert!((p.retrait - 15.5).abs() < 1e-9 && p.girations.iter().all(|gi| gi.conflits.is_empty()));
        let (lo, hi) = giration::bornes(&p.rampes[0].q);
        assert!((lo - v2(0.5, 6.7)).len() < 1e-9 && (hi - v2(19.5, 25.7)).len() < 1e-9);
    }

    /// Tour à double sens sur deux modules, 32,40 × 80 (comme à Antibes) : allée transversale du
    /// premier bout de 2 × (11,05 − 7,00) = 8,10 m, ses voies au quart sur les axes des deux voies
    /// de la tour ; bande de 0,30 + 13,10 + 7,00 − 2,025 + 8,10 = 26,475 m (début des rangées à
    /// 26,675), bande ordinaire au second (5,00 + 6,00) : 16 places par rangée, 26,675 + 40,00 +
    /// 11,20 = 77,875 m. Allée transversale de 18,575 à 26,675, voies à 20,60 et 24,65 ; centre de la
    /// tour à 20,60 − 7,00 = 13,60, bordure de 0,50 à 26,70. Allées de 5,20 à 11,20 (voies à 7,20 et
    /// 9,20) et de 21,20 à 27,20 (23,20 et 25,20) : la descente arrive par la voie à 9,20 et repart
    /// par celle à 23,20, d'où 23,20 − 9,20 = 14,00 m pour deux quarts de tour de 6,50 m ; centre de
    /// la tour entre 9,20 + 6,50 = 15,70 et 23,20 − 6,50 = 16,70, soit 16,20. Pentes : 2,90 /
    /// (2π × 7,00) = 6,6 % sur la voie intérieure, 2,90 / (2π × 11,05) = 4,2 % sur l'extérieure. Un
    /// seul module : il faut deux allées.
    #[test]
    fn helice_double_a_la_main() {
        let g = Gabarit { implantation: Implantation::HeliceDouble, rampe: Some(18.36), ..gab() };
        let p = construire(&g, 32.4, 80.0).unwrap();
        assert_eq!(p.implantation, Some(Implantation::HeliceDouble));
        let pr = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} ≠ {b}");
        pr(g.allee_x1(), 8.1);
        pr(p.long.debut, 26.675);
        pr(p.long.fin, 66.675);
        pr(p.longueur(), 77.875);
        let (m, d) = (&p.rampes[0], &p.rampes[1]);
        assert!(m.montee && !d.montee && m.forme == Forme::Helice && d.forme == Forme::Helice);
        let (lo, hi) = giration::bornes(&d.q);
        pr(lo.x, 0.5);
        pr(hi.x, 26.7);
        pr((lo.y + hi.y) / 2.0, 16.2);
        pr(m.bas.x, 20.6);
        pr(d.haut.x, 24.65);
        pr(m.longueur, 2.0 * PI * 7.0);
        pr(d.longueur, 2.0 * PI * 11.05);
        assert_eq!(p.girations.len(), 4);
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty()), "{:?}", p.girations.iter().map(|gi| &gi.conflits).collect::<Vec<_>>());
        // Rien dans la tour, ni place ni poteau.
        let c = v2(13.6, 16.2);
        assert!(!p.places.iter().chain(&p.places_rdc).chain(&p.places_dernier).any(|pl| pl.q.iter().any(|q| (*q - c).len() < 13.1 - 1e-6)));
        assert!(!p.poteaux.iter().any(|po| (po.c - c).len() < 13.1));
        // Une tour à double sens garde plus de places que deux tours, dans la dalle (64) ou hors de
        // la dalle (56), sur deux modules comme sur trois.
        let n = |imp: Implantation, w: f64| construire(&Gabarit { implantation: imp, ..g }, w, 80.0).unwrap().places.len();
        assert_eq!((p.places.len(), n(Implantation::Helice, 32.4), n(Implantation::HeliceExt, 32.4)), (72, 64, 56));
        let (un, deux) = (construire(&g, 48.4, 80.0).unwrap(), construire(&Gabarit { implantation: Implantation::Helice, ..g }, 48.4, 80.0).unwrap());
        assert!(un.places.len() > deux.places.len(), "{} {}", un.places.len(), deux.places.len());
        let p = construire(&g, 16.4, 80.0).unwrap();
        assert!(p.rampes.is_empty() && p.refus.iter().any(|m| m.contains("deux allées")), "{:?}", p.refus);
    }

    #[test]
    fn rampes_en_pignon() {
        // 2 modules : trajectoires dans les allées extrêmes à 7,20 et 25,20, soit 18,00 m pour
        // 18,36 + 2 × 6,50 = 31,36 m : impossible.
        let lr = crate::ouvrage::normes::longueur_rampe(2.9, 0.18, 10.0, 15.0);
        let g = Gabarit { rampe: Some(lr), implantation: Implantation::Pignon, ..gab() };
        let p = construire(&g, 32.4, 60.0).unwrap();
        assert!(p.rampes.is_empty() && p.refus[0].contains("31,36 m nécessaires") && p.refus[0].contains("18,00 m disponibles"), "{:?}", p.refus);
        // 3 modules (48,40 m) : 41,20 − 7,20 = 34,00 m. Montée en pignon 1, voie u 1,95 → 5,20
        // (axe 3,575) : entrée depuis l'allée M3, bouche à 41,20 − 6,50 = 34,70, rampe jusqu'à
        // 16,34, 2,64 m droits, quart de tour vers l'allée M1 (trajectoire 7,20).
        // Places de pignon 1 (fenêtres 1,20 → 16,20, 16,70 → 31,70, 32,20 → 47,20) : sous la rampe
        // les 6 du milieu et 32,20 → 34,70 (7) ; dans l'épure d'entrée 34,70 → 42,20 (3, rendues au
        // dernier niveau) ; dans l'épure de sortie 6,20 → 16,20 (4, rendues au rez).
        // Poteaux : 40 moins les 2 de la file de tête de pignon dans chaque voie (16,20 et 32,20).
        // Niveau courant : 126 − 2 × (7 + 3 + 4) = 98 ; rez et dernier : 105.
        let p = construire(&g, 48.4, 60.0).unwrap();
        assert_eq!(p.implantation, Some(Implantation::Pignon));
        let (lo, hi) = giration::bornes(&p.rampes[0].q);
        assert!((lo - v2(1.95, 34.7 - lr)).len() < 1e-9 && (hi - v2(5.2, 34.7)).len() < 1e-9, "{lo:?} {hi:?}");
        assert_eq!((p.places.len(), p.places_rdc.len(), p.places_dernier.len()), (98, 7, 7));
        assert_eq!(p.poteaux.len(), 36);
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty()), "{:?}", p.girations.iter().map(|gi| &gi.conflits).collect::<Vec<_>>());
        // Le long des allées sur la même dalle : 126 − 2 × 12 = 102 places ; l'automatique la garde.
        let auto = construire(&Gabarit { implantation: Implantation::Auto, ..g }, 48.4, 60.0).unwrap();
        assert_eq!((auto.implantation, auto.places.len()), (Some(Implantation::Rangee), 102));
    }

    #[test]
    fn demi_niveaux_a_la_main() {
        // Deux demi-plateaux d'un module : M1A 0,20 → 5,20, allée 5,20 → 11,20, M1B 11,20 → 16,20,
        // joint 13,50 − 6,00 / 2 − 2 × 5,00 = 0,50 (16,20 → 16,70), M2A 16,70 → 21,70, allée
        // 21,70 → 27,70, M2B 27,70 → 32,70 ; largeur 32,90.
        // Bout : file de façade (0,30) + 8,50 + 3,00 = 11,80 ; rangées de 12,00 à 59,00 − 12,00 :
        // (60 − 24) / 2,50 → 14 places, longueur 59,00 ; 4 × 14 = 56 places, aucune de pignon.
        // Demi-rampe du premier bout : voies intérieures à 11,20 − 1,50 = 9,70 et 21,70 + 1,50 =
        // 23,20, centres confondus en (12,00 ; 16,45), pas de partie droite ; dalle de 5,00 à 11,50
        // des centres : u 0,50 → 12,00, v 4,95 → 27,95. Axe de la voie intérieure π × 6,75 =
        // 21,21 m, soit 1,45 / 21,21 = 6,8 % pour 2,90 m d'étage.
        // Poteaux : files u 0,35 / 12,15 / 19,50 / 27,00 / 32,00 / 39,50 / 46,85 / 58,85 (travées
        // de round(14 i / 5) = 3, 6, 8, 11 places), files v 0,50 / 16,45 / 32,40 : 24, aucun retiré.
        let lr = crate::ouvrage::normes::longueur_rampe(2.9, 0.18, 10.0, 15.0);
        let g = Gabarit { rampe: Some(lr), implantation: Implantation::DemiNiveaux, ..gab() };
        assert!((g.joint() - 0.5).abs() < 1e-9);
        let p = construire(&g, 33.0, 60.0).unwrap();
        assert_eq!(p.implantation, Some(Implantation::DemiNiveaux));
        assert!((p.largeur() - 32.9).abs() < 1e-9 && (p.longueur() - 59.0).abs() < 1e-9, "{} {}", p.largeur(), p.longueur());
        assert_eq!((p.places.len(), p.places_rdc.len(), p.places_dernier.len()), (56, 0, 0));
        assert!(p.places.iter().all(|q| !q.rive));
        let r = &p.rampes[0];
        assert!(r.double_sens && (r.longueur - PI * 6.75).abs() < 1e-9);
        let (lo, hi) = giration::bornes(&r.q);
        assert!((lo - v2(0.5, 4.95)).len() < 1e-9 && (hi - v2(12.0, 27.95)).len() < 1e-9, "{lo:?} {hi:?}");
        let (lo, hi) = giration::bornes(&r.contour);
        assert!((lo - v2(0.5, 4.95)).len() < 1e-6 && (hi - v2(12.0, 27.95)).len() < 1e-6, "{lo:?} {hi:?}");
        assert!((r.bas - v2(12.0, 9.7)).len() < 1e-9 && (r.haut - v2(12.0, 23.2)).len() < 1e-9);
        // Second bout : demi-tour autour du centre du plateau.
        assert!((p.rampes[1].bas - v2(47.0, 23.2)).len() < 1e-9);
        assert_eq!(p.axes_v, vec![0.5, 16.45, 32.4]);
        assert_eq!(p.poteaux.len(), 24);
        // Quatre trajectoires (montée et descente à chaque bout), dégagées ; la descente du premier
        // bout part de la voie extérieure de l'allée haute (27,70 − 1,50) et rejoint celle de
        // l'allée basse (5,20 + 1,50).
        assert_eq!(p.girations.len(), 4);
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty()), "{:?}", p.girations.iter().map(|gi| &gi.conflits).collect::<Vec<_>>());
        let d = p.girations.iter().find(|gi| gi.cle == "GI/1/D").unwrap();
        assert!((d.axe[0] - v2(15.0, 26.2)).len() < 1e-9 && (*d.axe.last().unwrap() - v2(15.0, 6.7)).len() < 1e-9);
        // Pas d'allée transversale ; les poutres de façade d'extrémité restent.
        assert!(p.allees.iter().all(|(_, c)| !c.starts_with("AL/X")));
        assert_eq!(ossature(&p, Sens::Travers, 0.32).iter().filter(|(_, c)| c.starts_with("PO/1/")).count(), 2);
        // Emprise trop étroite : plateau sans rampe et motif.
        let p = construire(&g, 32.4, 60.0).unwrap();
        assert!(p.rampes.is_empty() && p.refus[0].contains("32,90 m de large"), "{:?}", p.refus);
        // Automatique sur 33 × 100 : demi-niveaux 4 × 30 = 120 places ; en rangée (31 places par
        // rangée) 4 × 31 + 24 − 2 × 12 = 124 ; la rangée l'emporte.
        let a = construire(&Gabarit { implantation: Implantation::Auto, ..g }, 33.0, 100.0).unwrap();
        assert_eq!((a.implantation, a.places.len()), (Some(Implantation::Rangee), 124));
    }

    #[test]
    fn helice_a_la_main() {
        // 48,40 × 80 m, 3 modules. Bande d'extrémité 0,30 + 9,50 + 9,00 − 1,50 − 1,50 + 6,00 =
        // 21,80 : rangées de 22,00 à 57,00 (14 places), longueur 79,00. Allée transversale 16,00 →
        // 22,00, voie ouest au quart (17,50) ; tour centrée en u 17,50 + 1,50 − 9,00 = 10,00, contre
        // la file de façade (10,00 − 9,50 = 0,50). Porte : la voie de l'allée (bord ouest à 16,00,
        // à 6,00 du centre) passe sur la tour sur √(9,50² − 6,00²) = 7,37 m de part et d'autre.
        // Trajectoires des allées extrêmes 43,20 − 2,00 = 41,20 et 5,20 + 2,00 = 7,20 : 34,00 m pour
        // 2 × 6,50 = 13,00 (quarts de tour jusqu'à la porte) ; tour centrée en v (41,20 + 7,20) / 2 = 24,20.
        // Pente dans l'axe (R 7,00) : 2,90 / (2π × 7) = 6,6 %.
        // Places de pignon, avant contre l'allée transversale (u 11,00 → 16,00), 18 par bout : la
        // tour en prend 8 (13,70 → 16,20, les 6 du milieu, 32,20 → 34,70) ; le quart de tour
        // d'entrée (centre (24,00 ; 34,70), bord extérieur à 15,50) touche 34,70 → 39,70 (2, rendues
        // au dernier niveau), celui de sortie 8,70 → 13,70 (2, rendues au rez). Second bout
        // symétrique. Niveau courant : 84 + 36 − 2 × (8 + 2 + 2) = 96 ; rez et dernier : 100.
        // Poteaux : 12 files transversales (façade, arrière des places de pignon 10,85, tête 15,20,
        // début, 4 intermédiaires, fin, et les symétriques des trois premières) × 4 = 48, moins
        // 2 × 4 dans les tours (files 10,85 et 15,20, en v 16,20 et 32,20).
        let lr = crate::ouvrage::normes::longueur_rampe(2.9, 0.18, 10.0, 15.0);
        let g = Gabarit { rampe: Some(lr), implantation: Implantation::Helice, ..gab() };
        let p = construire(&g, 48.4, 80.0).unwrap();
        assert_eq!(p.implantation, Some(Implantation::Helice), "{:?}", p.refus);
        assert!((p.long.debut - 22.0).abs() < 1e-9 && (p.longueur() - 79.0).abs() < 1e-9);
        let r = &p.rampes[0];
        assert_eq!(r.forme, Forme::Helice);
        assert!((r.longueur - 14.0 * PI).abs() < 1e-9 && (2.9 / r.longueur - 0.0659).abs() < 1e-4);
        let (lo, hi) = giration::bornes(&r.q);
        assert!((lo - v2(0.5, 14.7)).len() < 1e-9 && (hi - v2(19.5, 33.7)).len() < 1e-9, "{lo:?} {hi:?}");
        assert!((r.bas - v2(17.0, 24.2)).len() < 1e-9 && r.trou.len() == 96);
        assert!((p.rampes[1].bas - v2(79.0 - 17.0, 48.4 - 24.2)).len() < 1e-9);
        assert_eq!((p.places.len(), p.places_rdc.len(), p.places_dernier.len()), (96, 4, 4));
        let cles = |v: &[PlaceLoc]| {
            let mut c: Vec<String> = v.iter().map(|pl| pl.cle.clone()).collect();
            c.sort();
            c
        };
        // Second bout tourné d'un demi-tour : l'entrée de la descente (rendue au rez) touche
        // 8,70 → 13,70, sa sortie (rendue au dernier) 34,70 → 39,70.
        assert_eq!(cles(&p.places_rdc), ["R1/A/4", "R1/A/5", "R2/A/4", "R2/A/5"]);
        assert_eq!(cles(&p.places_dernier), ["R1/C/2", "R1/C/3", "R2/C/2", "R2/C/3"]);
        assert_eq!(p.axes_u.len(), 12);
        assert!((p.axes_u[1] - 10.85).abs() < 1e-9 && (p.axes_u[2] - 15.2).abs() < 1e-9);
        assert_eq!(p.poteaux.len(), 40);
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty()), "{:?}", p.girations.iter().map(|gi| &gi.conflits).collect::<Vec<_>>());
        // L'entrée descend l'allée transversale de 34,70 à 24,20, puis tourne dans la tour (R 7,00).
        let e = p.girations.iter().find(|gi| gi.montee && gi.entree).unwrap();
        assert!((*e.axe.last().unwrap() - v2(10.0, 17.2)).len() < 1e-9, "{:?}", e.axe.last());
        // Deux modules (32,40) : voies des allées à 25,20 et 7,20, 18,00 m pour deux quarts de tour
        // de 6,50 m ; tour au milieu, 16,20, de 6,70 à 25,70 ; même bande, même longueur.
        let p = construire(&g, 32.4, 80.0).unwrap();
        assert_eq!(p.implantation, Some(Implantation::Helice), "{:?}", p.refus);
        assert!((p.longueur() - 79.0).abs() < 1e-9);
        let (lo, hi) = giration::bornes(&p.rampes[0].q);
        assert!((lo - v2(0.5, 6.7)).len() < 1e-9 && (hi - v2(19.5, 25.7)).len() < 1e-9, "{lo:?} {hi:?}");
        assert!((p.rampes[1].bas - v2(79.0 - 17.0, 32.4 - 16.2)).len() < 1e-9);
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty()), "{:?}", p.girations.iter().map(|gi| &gi.conflits).collect::<Vec<_>>());
        // Un module : 2,00 m entre les voies de l'unique allée.
        let p = construire(&g, 16.4, 80.0).unwrap();
        assert!(p.rampes.is_empty() && p.refus[0].contains("13,00 m nécessaires") && p.refus[0].contains("2,00 m disponibles"), "{:?}", p.refus);
    }

    #[test]
    fn plateaux_inclines_a_la_main() {
        // Même plan que les demi-niveaux (33 × 60 : 32,90 × 59,00, 56 places, demi-tours de 0,50 à
        // 12,00 en u), mais les demi-tours sont horizontaux et les modules en pente : un
        // demi-étage sur les 14 × 2,50 = 35,00 m de rangées, 1,45 / 35 = 4,1 % ; l'axe des places
        // est horizontal. Le premier module monte vers le second bout, le second vers le premier.
        let lr = crate::ouvrage::normes::longueur_rampe(2.9, 0.18, 10.0, 15.0);
        let g = Gabarit { rampe: Some(lr), implantation: Implantation::Inclines, ..gab() };
        let p = construire(&g, 33.0, 60.0).unwrap();
        assert_eq!(p.implantation, Some(Implantation::Inclines), "{:?}", p.refus);
        assert_eq!((p.places.len(), p.places_rdc.len(), p.places_dernier.len()), (56, 0, 0));
        let formes: Vec<Forme> = p.rampes.iter().map(|r| r.forme).collect();
        assert_eq!(formes, [Forme::Virage, Forme::Virage, Forme::Plateau, Forme::Plateau]);
        let (a, b) = (&p.rampes[2], &p.rampes[3]);
        assert!((a.longueur - 35.0).abs() < 1e-9 && (2.9 / 2.0 / a.longueur - 0.0414).abs() < 1e-4);
        assert!((a.bas - v2(12.0, 8.2)).len() < 1e-9 && (a.haut - v2(47.0, 8.2)).len() < 1e-9);
        assert!((b.bas - v2(47.0, 24.7)).len() < 1e-9 && (b.haut - v2(12.0, 24.7)).len() < 1e-9);
        assert_eq!(p.girations.len(), 4);
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty() && gi.libelle.starts_with("Demi-tour")));
        assert_eq!(p.poteaux.len(), 24);
        // Rangées de 6 places (33 × 40) : 1,45 / 15 = 9,7 % ; il faut 1,45 / 0,075 = 19,33 m.
        let p = construire(&g, 33.0, 40.0).unwrap();
        assert!(p.rampes.is_empty() && p.refus[0].contains("9,67 %") && p.refus[0].contains("19,33 m"), "{:?}", p.refus);
    }

    #[test]
    fn epures_genees() {
        // Allées de 3,60 m (2 modules, 27,60 m) : la giration d'entrée de la montée quitte l'allée
        // M2 (trajectoire à 20,40, centre de la courbe en (13,70 ; 13,90)) et balaie le poteau du
        // dos à dos en tête de rangée (u 8,80 → 9,10, v 13,50 → 14,10, à 4,6–4,9 m du centre).
        let lr = crate::ouvrage::normes::longueur_rampe(2.9, 0.18, 10.0, 15.0);
        let g = Gabarit { rampe: Some(lr), allee: 3.6, implantation: Implantation::Rangee, ..gab() };
        let p = construire(&g, 27.6, 60.0).unwrap();
        assert_eq!(p.rampes.len(), 2);
        let e = p.girations.iter().find(|gi| gi.montee && gi.entree).unwrap();
        assert_eq!(e.conflits, ["P/B3"]);
        // Allées de 6,00 m : rien.
        let p = construire(&Gabarit { allee: 6.0, ..g }, 32.4, 60.0).unwrap();
        assert!(p.girations.iter().all(|gi| gi.conflits.is_empty()));
    }

    #[test]
    fn ossature_a_la_main() {
        // 32,40 × 60 m, 15 places par rangée.
        // Moyenne, poutres en travers : 10 files transversales × 3 intervalles (4 files A à D) = 30.
        let p = construire(&Gabarit { densite: Densite::Moyenne, ..gab() }, 32.4, 60.0).unwrap();
        let o = ossature(&p, Sens::Travers, 0.32);
        assert_eq!(o.len(), 30);
        assert_eq!(o[0].1, "PO/1/A-B");
        // Courte, poutres le long des allées : 6 files longitudinales × 9 intervalles = 54 ; la
        // poutre de façade (axe à 0,50, largeur 1,10) est rognée au bord de dalle.
        let p = construire(&Gabarit { densite: Densite::Courte, ..gab() }, 32.4, 60.0).unwrap();
        let o = ossature(&p, Sens::Long, 1.10);
        assert_eq!(o.len(), 54);
        assert!(o[0].0[0].y.abs() < 1e-9 && (o[0].0[2].y - 1.05).abs() < 1e-9);
        // Longue, 2 places au plus entre poteaux : files transversales à round(15 i / 8) = 2, 4, 6,
        // 8, 9, 11, 13 places du début → 13 files (2 façades, 2 têtes de pignon, début, 7, fin) ;
        // 13 × 2 intervalles = 26 solives. Entraxes : rangées 5,00 m au plus (4,85 aux bouts des
        // rangées), extrémités 6,95 m (de 4,40 à 11,35).
        let p = construire(&Gabarit { travee: 2, ..gab() }, 32.4, 60.0).unwrap();
        assert_eq!(ossature(&p, Sens::Travers, 0.21).len(), 26);
        let (r, b) = travees(&p);
        assert!((r - 5.0).abs() < 1e-9 && (b - 6.95).abs() < 1e-9, "{r} {b}");
    }

    #[test]
    fn travees_reparties() {
        // 32,40 × 62,40 m : rangées de (62,40 − 2 × 11,20) / 2,50 = 16 places. Au plus 3 places
        // par travée → 6 travées ; files à round(16 i / 6) = 3, 5, 8, 11, 13 places du début,
        // soit des travées de 3, 2, 3, 3, 2, 3 places (au lieu de 3, 3, 3, 3, 4).
        // Au plus 4 places, 15 places → 4 travées : round(15 i / 4) = 4, 8, 11 → 4, 4, 3, 4.
        for (travee, l, attendu) in [(3, 62.4, vec![3.0, 5.0, 8.0, 11.0, 13.0]), (4, 60.0, vec![4.0, 8.0, 11.0])] {
            let g = Gabarit { travee, ..gab() };
            let p = construire(&g, 32.4, l).unwrap();
            let debut = p.long.debut;
            // Files intérieures : entre la file de début (debut + pu/2) et celle de fin.
            let i0 = p.axes_u.iter().position(|&u| (u - (debut + g.pu / 2.0)).abs() < 1e-9).unwrap();
            let k: Vec<f64> = p.axes_u[i0 + 1..i0 + 1 + attendu.len()].iter().map(|u| (u - debut) / g.w).collect();
            assert_eq!(k.len(), attendu.len());
            for (a, b) in k.iter().zip(&attendu) {
                assert!((a - b).abs() < 1e-9, "travée {travee} : {k:?}, attendu {attendu:?}");
            }
            let fin = (p.axes_u[i0 + 1 + attendu.len()] + g.pu / 2.0 - debut) / g.w;
            assert!((fin - p.long.par_rangee as f64).abs() < 1e-9);
        }
    }

    #[test]
    fn densites_a_la_main() {
        // Plateau 32,40 × 60 m (2 modules), poteaux 0,30 × 0,60, retrait 0,65 : axe d'un poteau en
        // tête de rangée à 0,65 + 0,30 = 0,95 m de l'allée.
        // - longue : files 0,50 / 16,20 / 31,90, portées 15,70 ; rives 6 + 6 par façade ;
        // - moyenne : 0,50 / 12,15 / 20,25 / 31,90 (16,20 ∓ 4,05), portées 11,65 / 8,10 / 11,65 ;
        //   rives 4 + 3 + 4 = 11 par façade ;
        // - courte : 0,50 / 4,25 / 12,15 / 20,25 / 28,15 / 31,90, portées 3,75 / 7,90 / 8,10 / 7,90 /
        //   3,75 ; rives 1 + 3 + 3 + 3 + 1 = 11 par façade.
        // 60 places de modules dans les trois cas ; files transversales : 2 façades + 2 têtes de rive
        // (0,20 + 5,00 − 0,65 − 0,15 = 4,40 m) + début + 4 intermédiaires + fin = 10.
        let cas = [
            (Densite::Longue, vec![0.5, 16.2, 31.9], 84),
            (Densite::Moyenne, vec![0.5, 12.15, 20.25, 31.9], 82),
            (Densite::Courte, vec![0.5, 4.25, 12.15, 20.25, 28.15, 31.9], 82),
        ];
        for (densite, files, n) in cas {
            let g = Gabarit { densite, ..gab() };
            let p = construire(&g, 32.4, 60.0).unwrap();
            assert_eq!(p.axes_v.len(), files.len(), "{densite:?}");
            for (a, b) in p.axes_v.iter().zip(&files) {
                assert!((a - b).abs() < 1e-9, "{densite:?} : file à {a}, attendue à {b}");
            }
            assert_eq!(p.places.len(), n, "{densite:?}");
            assert_eq!(compte(&g, 32.4, 60.0).unwrap().0, n, "{densite:?}");
            assert_eq!(p.axes_u.len(), 10, "{densite:?}");
            assert!((p.axes_u[1] - 4.4).abs() < 1e-9 && (p.axes_u[8] - 55.5).abs() < 1e-9);
            assert_eq!(p.poteaux.len(), 10 * files.len(), "{densite:?}");
        }
        // Places de rive en longue : la file centrale tombe sur une séparation de places et les deux
        // restes de 0,70 m partent contre les façades latérales.
        let p = construire(&gab(), 32.4, 60.0).unwrap();
        let mut bords: Vec<f64> = p
            .places
            .iter()
            .filter(|q| q.rive && q.q[0].x < 1.0)
            .flat_map(|q| [q.q[0].y, q.q[1].y])
            .collect();
        bords.sort_by(f64::total_cmp);
        assert!((bords[0] - 1.2).abs() < 1e-9 && (bords[bords.len() - 1] - 31.2).abs() < 1e-9, "{bords:?}");
        assert!(bords.iter().any(|y| (y - 16.2).abs() < 1e-9));
    }

    #[test]
    fn recherche_sur_un_rectangle() {
        // Rectangle libre de 40 × 70 m orienté à 30° : la recherche retrouve l'orientation et le
        // nombre de places du calcul direct sur le plus grand plateau inscrit.
        let g = gab();
        let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
        let ring: Vec<V2> = [v2(0.0, 0.0), v2(70.0, 0.0), v2(70.0, 40.0), v2(0.0, 40.0)]
            .iter()
            .map(|p| p.rot(c, s) + v2(100.0, 50.0))
            .collect();
        let angles: Vec<f64> = (0..30).map(|k| k as f64 * 3.0).collect();
        let (e, n) = chercher(&g, &[ring], &angles, 0.5, false).unwrap();
        let direct = compte(&g, 40.0, 70.0).unwrap().0;
        assert_eq!(n, direct);
        let a = e.u.y.atan2(e.u.x).to_degrees().rem_euclid(180.0);
        assert!((a - 30.0).abs() < 1e-6, "angle {a}");
    }

    #[test]
    fn dimensions_les_plus_proches() {
        // Largeurs réalisables : 12,00 (demi-module) ; 16,40 ; 28,00 ; 32,40 ; 44,00 ; 48,40…
        // Longueurs : 2 × 11,20 + k × 2,50.
        let g = gab();
        let cas = [
            ((30.0, 60.0), (28.0, 59.9)),
            ((31.0, 61.3), (32.4, 62.4)),
            ((3.0, 5.0), (12.0, 24.9)),
            ((47.0, 100.0), (48.4, 99.9)),
        ];
        for ((larg, l), (el, ell)) in cas {
            let (a, b) = dimensions_proches(&g, larg, l);
            assert!((a - el).abs() < 1e-9 && (b - ell).abs() < 1e-9, "{larg} × {l} → {a} × {b}");
            // Les dimensions retenues sont exactement celles que le plateau occupe.
            let (_, t, lo) = compte(&g, a, b).expect("plateau réalisable");
            assert!((t.largeur - a).abs() < 1e-9 && (lo.longueur - b).abs() < 1e-9);
        }
    }
}

